//! Postiz over Windows' own HTTP client, WinHTTP: no new crate, the
//! system's certificates and proxy settings, and every limit set here.
//!
//! - HTTPS (TLS 1.2 or newer), except `http://` to this machine
//!   (`Address::parse` refuses anything else).
//! - A time limit on every request; uploads get a longer one.
//! - Redirects are not followed: a redirect is reported with the host it
//!   points to, and nothing is sent there.
//! - An answer over `MAX_ANSWER_BYTES` is refused.
//! - The key goes in the `Authorization` header and nowhere else. It is
//!   taken out of anything the service says back before that reaches an
//!   error, and the header's buffer is zeroed after the request.
//!
//! Every call blocks until the answer is in: call it off the UI thread.

use std::ffi::c_void;
use std::fs::File;
use std::io::Read as _;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_CONNECTION_ERROR, ERROR_WINHTTP_INVALID_SERVER_RESPONSE,
    ERROR_WINHTTP_NAME_NOT_RESOLVED,
    ERROR_WINHTTP_SECURE_FAILURE, ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_DISABLE_COOKIES, WINHTTP_DISABLE_REDIRECTS,
    WINHTTP_FLAG_REFRESH, WINHTTP_FLAG_SECURE, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2, WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_SECURE_PROTOCOLS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts, WinHttpWriteData,
};

use super::api::{self, CreatePost, ListedPost, Media};
use super::key::wide;
use super::{
    Address, ApiError, ApiKey, Channel, MAX_ANSWER_BYTES, MAX_UPLOAD_BYTES, Postiz, REQUEST_TIMEOUT, UPLOAD_TIMEOUT,
    is_this_machine,
};
use crate::branding::{APP_NAME, APP_VERSION};

/// How much of a file is written per call while uploading.
const CHUNK: usize = 64 * 1024;

/// Talks to one Postiz with one key.
pub struct Client {
    address: Address,
    key: ApiKey,
}

/// What follows the headers of a request.
enum Body<'a> {
    None,
    Bytes(&'a [u8]),
    /// A multipart form: its head, the file's bytes, its tail.
    File { head: Vec<u8>, file: &'a Path, len: u64, tail: Vec<u8> },
}

/// A WinHTTP handle, closed when it goes.
struct Handle(*mut c_void);

impl Handle {
    fn get(&self) -> *mut c_void {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a handle WinHTTP gave and nothing else closes.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

impl Client {
    pub fn new(address: Address, key: ApiKey) -> Client {
        Client { address, key }
    }

    /// `verb` on `endpoint` (`/posts`, with a query or an id after it);
    /// the answer's text when the service says yes (2xx), else what it
    /// said.
    fn call(&self, verb: &str, endpoint: &str, content_type: Option<&str>, body: Body, timeout: Duration) -> Result<String, ApiError> {
        let (status, answer) = self.exchange(verb, &self.address.path(endpoint), content_type, body, timeout)?;
        let text = String::from_utf8_lossy(&answer).into_owned();
        if (200..300).contains(&status) {
            Ok(text)
        } else {
            Err(ApiError::Status {
                code: status,
                message: redact(&api::error_message(&text), &self.key),
            })
        }
    }

    /// One request and its answer: the status and the body.
    fn exchange(
        &self,
        verb: &str,
        path: &str,
        content_type: Option<&str>,
        body: Body,
        timeout: Duration,
    ) -> Result<(u16, Vec<u8>), ApiError> {
        let agent = wide(&format!("{APP_NAME}/{APP_VERSION}"));
        let local = is_this_machine(&self.address.host);
        // SAFETY: `agent` is NUL-terminated and outlives the call; the
        // proxy arguments may be null.
        let mut session = Handle(unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                if local { WINHTTP_ACCESS_TYPE_NO_PROXY } else { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY },
                null(),
                null(),
                0,
            )
        });
        if session.get().is_null() && !local {
            // Before Windows 8.1 there is no automatic proxy.
            // SAFETY: as above.
            session = Handle(unsafe { WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, null(), null(), 0) });
        }
        if session.get().is_null() {
            return Err(last_error());
        }
        let ms = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: a valid session handle.
        unsafe { WinHttpSetTimeouts(session.get(), ms, ms, ms, ms) };
        if self.address.secure {
            let both: u32 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3;
            let only_1_2: u32 = WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2;
            // SAFETY: a valid handle and a u32 option value.
            let ok = unsafe { set_option(&session, WINHTTP_OPTION_SECURE_PROTOCOLS, both) };
            if !ok {
                // Windows without TLS 1.3 refuses the pair.
                // SAFETY: as above.
                unsafe { set_option(&session, WINHTTP_OPTION_SECURE_PROTOCOLS, only_1_2) };
            }
        }
        let host = wide(self.address.host.trim_start_matches('[').trim_end_matches(']'));
        // SAFETY: a valid session and a NUL-terminated host.
        let connect = Handle(unsafe { WinHttpConnect(session.get(), host.as_ptr(), self.address.port, 0) });
        if connect.get().is_null() {
            return Err(last_error());
        }
        let verb_w = wide(verb);
        let path_w = wide(path);
        let flags = WINHTTP_FLAG_REFRESH | if self.address.secure { WINHTTP_FLAG_SECURE } else { 0 };
        // SAFETY: a valid connection, NUL-terminated strings; version,
        // referrer and accept types may be null.
        let request = Handle(unsafe {
            WinHttpOpenRequest(connect.get(), verb_w.as_ptr(), path_w.as_ptr(), null(), null(), null(), flags)
        });
        if request.get().is_null() {
            return Err(last_error());
        }
        // Redirects are never followed: if WinHTTP will not turn them off,
        // nothing is sent.
        // SAFETY: a valid request handle and a u32 option value.
        if !unsafe { set_option(&request, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES) } {
            return Err(last_error());
        }

        let mut headers = wide(&header_lines(&self.key, content_type));
        let sent = send_body(&request, &headers, body);
        headers.fill(0);
        sent?;
        // SAFETY: a request that was sent.
        if unsafe { WinHttpReceiveResponse(request.get(), null_mut()) } == 0 {
            return Err(last_error());
        }
        let status = status_code(&request)?;
        if (300..400).contains(&status) {
            return Err(ApiError::Redirect(location_host(&request)));
        }
        Ok((status, read_answer(&request)?))
    }
}

impl Postiz for Client {
    fn channels(&self) -> Result<Vec<Channel>, ApiError> {
        let text = self.call("GET", api::INTEGRATIONS, None, Body::None, REQUEST_TIMEOUT)?;
        let integrations = api::read_integrations(&text).map_err(ApiError::BadAnswer)?;
        Ok(super::sorted(integrations.into_iter().map(Channel::from_api).collect()))
    }

    fn upload(&self, file: &Path) -> Result<Media, ApiError> {
        let mime = mime_of(file).ok_or_else(|| {
            ApiError::File(
                "Postiz takes JPEG, PNG, GIF, WebP, AVIF, BMP and TIFF pictures and MP4 videos.".to_string(),
            )
        })?;
        let len = std::fs::metadata(file).map_err(|e| ApiError::File(e.to_string()))?.len();
        if len > MAX_UPLOAD_BYTES {
            return Err(ApiError::File("the file is bigger than 1 GB.".to_string()));
        }
        let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let boundary = boundary();
        let (head, tail) = multipart(&boundary, &name, mime);
        let content_type = format!("multipart/form-data; boundary={boundary}");
        let text = self.call(
            "POST",
            api::UPLOAD,
            Some(&content_type),
            Body::File { head, file, len, tail },
            UPLOAD_TIMEOUT,
        )?;
        let media = api::read_media(&text).map_err(ApiError::BadAnswer)?;
        Ok(Media {
            id: media.id,
            path: media.path,
        })
    }

    fn create(&self, post: &CreatePost) -> Result<Vec<api::Created>, ApiError> {
        let body = serde_json::to_vec(post).map_err(|e| ApiError::BadAnswer(e.to_string()))?;
        let text = self.call("POST", api::POSTS, Some("application/json"), Body::Bytes(&body), REQUEST_TIMEOUT)?;
        api::read_created(&text).map_err(ApiError::BadAnswer)
    }

    fn delete(&self, id: &str) -> Result<(), ApiError> {
        let endpoint = format!("{}/{}", api::POSTS, path_segment(id));
        self.call("DELETE", &endpoint, None, Body::None, REQUEST_TIMEOUT).map(|_| ())
    }

    fn posts(&self, start: &str, end: &str) -> Result<Vec<ListedPost>, ApiError> {
        let endpoint = format!("{}?startDate={}&endDate={}", api::POSTS, path_segment(start), path_segment(end));
        let text = self.call("GET", &endpoint, None, Body::None, REQUEST_TIMEOUT)?;
        api::read_posts(&text).map_err(ApiError::BadAnswer)
    }
}

/// Sets a u32 option.
///
/// # Safety
/// `handle` is a valid WinHTTP handle that takes `option`.
unsafe fn set_option(handle: &Handle, option: u32, value: u32) -> bool {
    // SAFETY: the value lives through the call; WinHTTP copies it.
    unsafe { WinHttpSetOption(handle.get(), option, &value as *const u32 as *const c_void, 4) != 0 }
}

/// Sends the request with its headers (NUL-terminated) and body.
fn send_body(request: &Handle, headers: &[u16], body: Body) -> Result<(), ApiError> {
    const NUL_TERMINATED: u32 = u32::MAX;
    match body {
        Body::None | Body::Bytes(_) => {
            let bytes: &[u8] = match body {
                Body::Bytes(bytes) => bytes,
                _ => &[],
            };
            let len = u32::try_from(bytes.len()).map_err(|_| ApiError::File("the request is too big.".to_string()))?;
            // SAFETY: a valid request; `headers` and `bytes` outlive the
            // call.
            let ok = unsafe {
                WinHttpSendRequest(
                    request.get(),
                    headers.as_ptr(),
                    NUL_TERMINATED,
                    if bytes.is_empty() { null() } else { bytes.as_ptr() as *const c_void },
                    len,
                    len,
                    0,
                )
            };
            if ok == 0 {
                return Err(last_error());
            }
        }
        Body::File { head, file, len, tail } => {
            let total = (head.len() as u64)
                .checked_add(len)
                .and_then(|n| n.checked_add(tail.len() as u64))
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| ApiError::File("the file is too big to send.".to_string()))?;
            // SAFETY: a valid request; the body follows with WriteData.
            let ok = unsafe { WinHttpSendRequest(request.get(), headers.as_ptr(), NUL_TERMINATED, null(), 0, total, 0) };
            if ok == 0 {
                return Err(last_error());
            }
            write_all(request, &head)?;
            let mut reader = File::open(file).map_err(|e| ApiError::File(e.to_string()))?;
            let mut buffer = vec![0u8; CHUNK];
            let mut left = len;
            while left > 0 {
                let want = usize::try_from(left.min(CHUNK as u64)).unwrap_or(CHUNK);
                let got = reader.read(&mut buffer[..want]).map_err(|e| ApiError::File(e.to_string()))?;
                if got == 0 {
                    return Err(ApiError::File("the file changed while it was being sent.".to_string()));
                }
                write_all(request, &buffer[..got])?;
                left -= got as u64;
            }
            write_all(request, &tail)?;
        }
    }
    Ok(())
}

fn write_all(request: &Handle, mut bytes: &[u8]) -> Result<(), ApiError> {
    while !bytes.is_empty() {
        let mut written = 0u32;
        let len = u32::try_from(bytes.len().min(CHUNK)).unwrap_or(CHUNK as u32);
        // SAFETY: a valid request being sent; `bytes` outlives the call.
        let ok = unsafe { WinHttpWriteData(request.get(), bytes.as_ptr() as *const c_void, len, &mut written) };
        if ok == 0 || written == 0 {
            return Err(last_error());
        }
        bytes = &bytes[written as usize..];
    }
    Ok(())
}

fn status_code(request: &Handle) -> Result<u16, ApiError> {
    let mut code: u32 = 0;
    let mut size: u32 = 4;
    // SAFETY: a request with its answer in; `code` holds the number.
    let ok = unsafe {
        WinHttpQueryHeaders(
            request.get(),
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut code as *mut u32 as *mut c_void,
            &mut size,
            null_mut(),
        )
    };
    if ok == 0 {
        return Err(last_error());
    }
    u16::try_from(code).map_err(|_| ApiError::BadAnswer("the status is not a status".to_string()))
}

/// The host a redirect points to, or words for it when it has none.
fn location_host(request: &Handle) -> String {
    let mut buffer = vec![0u16; 2048];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: a request with its answer in; `buffer` holds `size` bytes.
    let ok = unsafe {
        WinHttpQueryHeaders(
            request.get(),
            WINHTTP_QUERY_LOCATION,
            null(),
            buffer.as_mut_ptr() as *mut c_void,
            &mut size,
            null_mut(),
        )
    };
    if ok == 0 {
        return "another address".to_string();
    }
    let location = String::from_utf16_lossy(&buffer[..(size as usize / 2).min(buffer.len())]);
    host_of(&location).unwrap_or_else(|| "another address".to_string())
}

/// The host of an absolute address; `None` for a relative one.
fn host_of(location: &str) -> Option<String> {
    let rest = location.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let clean: String = host.chars().filter(|c| c.is_ascii_graphic()).take(253).collect();
    (!clean.is_empty()).then_some(clean)
}

fn read_answer(request: &Handle) -> Result<Vec<u8>, ApiError> {
    let mut out = Vec::new();
    loop {
        let mut available: u32 = 0;
        // SAFETY: a request with its answer in.
        if unsafe { WinHttpQueryDataAvailable(request.get(), &mut available) } == 0 {
            return Err(last_error());
        }
        if available == 0 {
            return Ok(out);
        }
        let want = (available as usize).min(CHUNK);
        if out.len() + want > MAX_ANSWER_BYTES {
            return Err(ApiError::TooLarge);
        }
        let start = out.len();
        out.resize(start + want, 0);
        let mut read: u32 = 0;
        // SAFETY: `out` has `want` bytes free from `start`.
        let ok = unsafe { WinHttpReadData(request.get(), out[start..].as_mut_ptr() as *mut c_void, want as u32, &mut read) };
        if ok == 0 {
            return Err(last_error());
        }
        out.truncate(start + read as usize);
        if read == 0 {
            return Ok(out);
        }
    }
}

/// The last WinHTTP error, in words.
fn last_error() -> ApiError {
    // SAFETY: reads the calling thread's last error.
    let code = unsafe { GetLastError() };
    ApiError::Network(network_words(code))
}

/// What a WinHTTP error code means, for the user.
fn network_words(code: u32) -> String {
    match code {
        ERROR_WINHTTP_TIMEOUT => "the request timed out.".to_string(),
        ERROR_WINHTTP_NAME_NOT_RESOLVED => "the address's name was not found.".to_string(),
        ERROR_WINHTTP_CANNOT_CONNECT => "no connection could be made.".to_string(),
        ERROR_WINHTTP_CONNECTION_ERROR => "the connection broke off.".to_string(),
        ERROR_WINHTTP_SECURE_FAILURE => "the server's certificate was not accepted.".to_string(),
        ERROR_WINHTTP_INVALID_SERVER_RESPONSE => "the server's answer was not an HTTP answer.".to_string(),
        other => format!("Windows error {other}."),
    }
}

/// The request's own headers, one per line.
fn header_lines(key: &ApiKey, content_type: Option<&str>) -> String {
    let mut lines = format!("Authorization: {}\r\nAccept: application/json\r\n", key.expose());
    if let Some(content_type) = content_type {
        lines.push_str(&format!("Content-Type: {content_type}\r\n"));
    }
    lines
}

/// `text` with the key, if it is in it, replaced by `***`.
fn redact(text: &str, key: &ApiKey) -> String {
    let key = key.expose();
    if key.is_empty() { text.to_string() } else { text.replace(key, "***") }
}

/// The type of a file Postiz takes, by its extension.
fn mime_of(file: &Path) -> Option<&'static str> {
    let extension = file.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "mp4" => "video/mp4",
        _ => return None,
    })
}

/// A boundary no file is likely to hold.
fn boundary() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    format!("----PostizUpload{nanos:x}{n:x}")
}

/// The form around a file: its head (up to the file's bytes) and its tail.
fn multipart(boundary: &str, file_name: &str, mime: &str) -> (Vec<u8>, Vec<u8>) {
    let name: String = file_name
        .chars()
        .map(|c| if c == '"' || c == '\\' || c.is_control() { '_' } else { c })
        .collect();
    let name = if name.trim().is_empty() { "file".to_string() } else { name };
    let head = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n"
    );
    let tail = format!("\r\n--{boundary}--\r\n");
    (head.into_bytes(), tail.into_bytes())
}

/// `text` safe in a path segment or a query value: anything but letters,
/// digits and `-._~` percent-encoded.
fn path_segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b':') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests;
