//! Browser extensions (add-ons) of a profile: the pure rules.
//!
//! WebView2 loads an extension from an unpacked folder that stays where it
//! is: the profile remembers the path, the files are not copied, and changing
//! them makes WebView2 drop the extension. The host therefore keeps each
//! extension in a folder of its own and replaces the folder (remove, then add
//! the new one) to update it. This module reads such a folder's manifest,
//! builds the URLs of an extension's own pages, decides which of them a view
//! may show, and unpacks a `.zip` or `.crx` a user picked into a new folder.
//!
//! WebView2 has no toolbar, so an extension's popup and options pages are
//! only reachable by opening their `chrome-extension://<id>/<page>` URL in a
//! view. A view opens such URLs only for the one extension it was opened for
//! ([`check_scoped_navigation`]); every other view refuses the scheme.

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;
use url::Url;

use crate::policy::{self, Refusal};

/// The scheme of extension pages in WebView2 (as in Chromium).
pub const EXTENSION_SCHEME: &str = "chrome-extension";

/// Manifest files larger than this are refused (real ones are a few KB).
const MAX_MANIFEST_BYTES: u64 = 1 << 20;
const MAX_MESSAGES_BYTES: u64 = 4 << 20;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ExtensionError {
    /// The view's profile was opened without extensions ([`crate::Profile::extensions`]).
    #[error("extensions are off for this profile")]
    NotEnabled,
    /// The view has no page yet (it is still being created, or it failed).
    #[error("the browser view is not ready")]
    NotReady,
    #[error("the extension folder {0} is not an absolute path")]
    RelativeFolder(PathBuf),
    #[error("{0} is not a folder")]
    NotAFolder(PathBuf),
    #[error("{0} has no manifest.json")]
    NoManifest(PathBuf),
    #[error("the extension's manifest is not usable: {0}")]
    BadManifest(String),
    /// Only Manifest V2 and V3 exist.
    #[error("manifest version {0} does not exist (2 and 3 do)")]
    UnsupportedManifestVersion(u64),
    /// A top-level file or folder of the extension starts with `_` (only
    /// `_locales` and `_metadata` may). WebView2 answers E_ACCESSDENIED.
    #[error("the extension holds {0:?} at its top; names starting with \"_\" are reserved by the browser")]
    ReservedName(String),
    /// One of the runtime's own extensions (the PDF viewer, the clipboard
    /// helper): it cannot be removed and is not switched off from here.
    #[error("{0:?} is part of the browser runtime and cannot be changed here")]
    BuiltIn(String),
    /// No installed extension has this id in the view's profile.
    #[error("no extension with id {0:?} is installed in this profile")]
    NotInstalled(String),
    #[error("{0:?} is not an extension id")]
    BadId(String),
    #[error("{0:?} is not a page path inside the extension")]
    BadPage(String),
    #[error("the extension has no {0} page")]
    NoPage(&'static str),
    /// A locked local-media view never opens extension pages.
    #[error("a local-media view cannot show extension pages")]
    LockedView,
    /// WebView2 refused; the HRESULT and its message.
    #[error("WebView2 refused (0x{code:08X}): {message}")]
    Platform { code: u32, message: String },
}

/// HRESULTs WebView2 documents for AddBrowserExtension and the profile calls.
pub mod hresult {
    /// HRESULT_FROM_WIN32(ERROR_NOT_SUPPORTED): extensions are disabled.
    pub const NOT_SUPPORTED: u32 = 0x8007_0032;
    /// HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND): no or invalid manifest.
    pub const FILE_NOT_FOUND: u32 = 0x8007_0002;
    pub const ACCESS_DENIED: u32 = 0x8007_0005;
    /// HRESULT_FROM_WIN32(ERROR_INVALID_STATE): a running browser of the
    /// folder has the other extensions setting.
    pub const INVALID_STATE: u32 = 0x8007_139F;
}

/// Extensions WebView2 158 puts in every profile with extensions on:
/// "Microsoft Clipboard Extension" and "Microsoft Edge PDF Viewer". Removing
/// them fails (E_FAIL); switching the PDF viewer off would break PDFs.
pub const BUILTIN_IDS: &[&str] = &["dgiklkfkllikcanfonkcabmbdfmgleag", "mhjfbmdgcfjbbpaeojofohoefgiehjai"];

pub fn is_builtin(id: &str) -> bool {
    BUILTIN_IDS.contains(&id)
}

/// The typed error for a WebView2 HRESULT of an extension call.
pub fn error_of_hresult(code: u32, message: &str, folder: Option<&Path>) -> ExtensionError {
    match code {
        hresult::NOT_SUPPORTED => ExtensionError::NotEnabled,
        hresult::FILE_NOT_FOUND => match folder {
            Some(f) => ExtensionError::BadManifest(format!("WebView2 found no valid manifest in {}", f.display())),
            None => ExtensionError::Platform { code, message: message.to_string() },
        },
        hresult::ACCESS_DENIED if folder.is_some() => {
            ExtensionError::ReservedName(folder.and_then(reserved_entry).unwrap_or_else(|| "_".to_string()))
        }
        _ => ExtensionError::Platform { code, message: message.to_string() },
    }
}

/// What WebView2 reports for an installed extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionInfo {
    /// The id pages and `chrome.runtime.id` see (32 letters a-p).
    pub id: String,
    /// The (localized) name from the manifest.
    pub name: String,
    pub enabled: bool,
    /// Part of the runtime ([`BUILTIN_IDS`]); a host lists only the others.
    pub builtin: bool,
}

/// An extension just added from a folder: WebView2's view of it plus what
/// the folder's manifest says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledExtension {
    pub info: ExtensionInfo,
    pub folder: PathBuf,
    pub manifest: ExtensionManifest,
}

/// The parts of `manifest.json` a host shows or needs.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ExtensionManifest {
    pub manifest_version: u64,
    /// `__MSG_..__` names resolved with `_locales/<default_locale>`.
    pub name: String,
    pub version: String,
    pub description: String,
    /// The toolbar button's page (`action.default_popup`; MV2's
    /// `browser_action` / `page_action`), relative to the folder.
    pub popup: Option<String>,
    /// The settings page (`options_ui.page` or `options_page`).
    pub options: Option<String>,
    pub permissions: Vec<String>,
    /// Sites it may read and change: `host_permissions`, host patterns in
    /// MV2 `permissions`, and the `matches` of its content scripts.
    pub sites: Vec<String>,
    /// The manifest carries a public key, so its id does not depend on the
    /// folder it is loaded from.
    pub has_key: bool,
}

/// Things the host should tell the user before adding an extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ExtensionWarning {
    /// It can read and change every page of the profile.
    AllSites,
    /// It can route the profile's traffic through a proxy (`proxy`).
    Proxy,
    /// It can watch or answer requests, proxy passwords included
    /// (`webRequest`, `webRequestAuthProvider`).
    Requests,
    /// It can read and set cookies of the sites it may read.
    Cookies,
    /// It can start downloads.
    Downloads,
    /// It asks to talk to programs on the computer (does not work in
    /// WebView2, but says what the extension expects).
    NativeMessaging,
    /// It asks for the DevTools protocol of pages.
    Debugger,
    /// Manifest V2: WebView2 158 still runs it, but Chromium is removing
    /// V2, so a runtime update can turn it off.
    ManifestV2,
}

impl ExtensionManifest {
    /// Whether it may read and change every http(s) page.
    pub fn reads_all_sites(&self) -> bool {
        self.sites.iter().any(|s| is_all_sites_pattern(s))
    }

    pub fn warnings(&self) -> Vec<ExtensionWarning> {
        let has = |p: &str| self.permissions.iter().any(|x| x == p);
        let mut out = Vec::new();
        if self.reads_all_sites() {
            out.push(ExtensionWarning::AllSites);
        }
        if has("proxy") {
            out.push(ExtensionWarning::Proxy);
        }
        if has("webRequest") || has("webRequestBlocking") || has("webRequestAuthProvider") {
            out.push(ExtensionWarning::Requests);
        }
        if has("cookies") {
            out.push(ExtensionWarning::Cookies);
        }
        if has("downloads") {
            out.push(ExtensionWarning::Downloads);
        }
        if has("nativeMessaging") {
            out.push(ExtensionWarning::NativeMessaging);
        }
        if has("debugger") {
            out.push(ExtensionWarning::Debugger);
        }
        if self.manifest_version == 2 {
            out.push(ExtensionWarning::ManifestV2);
        }
        out
    }
}

fn is_all_sites_pattern(p: &str) -> bool {
    let p = p.trim();
    if p == "<all_urls>" {
        return true;
    }
    let Some((scheme, rest)) = p.split_once("://") else { return false };
    let host = rest.split('/').next().unwrap_or("");
    matches!(scheme, "*" | "http" | "https") && host == "*"
}

/// Read and check an unpacked extension folder. Refuses what WebView2 would
/// refuse or cannot run: no manifest, broken JSON (WebView2 only says
/// "Unspecified error"), no name or version, a version Chromium does not
/// accept, a manifest version other than 2 or 3, a top-level name starting
/// with `_` other than `_locales` and `_metadata` (WebView2: E_ACCESSDENIED).
pub fn read_manifest(folder: &Path) -> Result<ExtensionManifest, ExtensionError> {
    if !folder.is_absolute() {
        return Err(ExtensionError::RelativeFolder(folder.to_path_buf()));
    }
    if !folder.is_dir() {
        return Err(ExtensionError::NotAFolder(folder.to_path_buf()));
    }
    if let Some(name) = reserved_entry(folder) {
        return Err(ExtensionError::ReservedName(name));
    }
    let path = folder.join("manifest.json");
    let text = read_limited(&path, MAX_MANIFEST_BYTES).map_err(|e| match e {
        ReadError::Missing => ExtensionError::NoManifest(folder.to_path_buf()),
        ReadError::TooBig => ExtensionError::BadManifest("manifest.json is larger than 1 MiB".into()),
        ReadError::Other(m) => ExtensionError::BadManifest(m),
    })?;
    let messages = |locale: &str| -> Option<Value> {
        let dir = folder.join("_locales");
        [locale.to_string(), locale.replace('-', "_")]
            .iter()
            .find_map(|l| read_limited(&dir.join(l).join("messages.json"), MAX_MESSAGES_BYTES).ok())
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
    };
    parse_manifest(&text, messages)
}

/// A top-level entry the browser reserves: a name starting with `_` other
/// than `_locales` and `_metadata` (WebView2 158 took both; `_foo.js` was
/// refused with E_ACCESSDENIED).
fn reserved_entry(folder: &Path) -> Option<String> {
    fs::read_dir(folder).ok()?.flatten().map(|e| e.file_name().to_string_lossy().to_string()).find(|n| {
        n.starts_with('_') && n != "_locales" && n != "_metadata"
    })
}

enum ReadError {
    Missing,
    TooBig,
    Other(String),
}

fn read_limited(path: &Path, max: u64) -> Result<String, ReadError> {
    let meta = fs::metadata(path).map_err(|_| ReadError::Missing)?;
    if !meta.is_file() {
        return Err(ReadError::Missing);
    }
    if meta.len() > max {
        return Err(ReadError::TooBig);
    }
    fs::read_to_string(path).map_err(|e| ReadError::Other(e.to_string()))
}

/// Parse manifest text. `messages(locale)` returns that locale's
/// `messages.json` for `__MSG_name__` lookups.
pub fn parse_manifest(text: &str, messages: impl Fn(&str) -> Option<Value>) -> Result<ExtensionManifest, ExtensionError> {
    let bad = |m: &str| ExtensionError::BadManifest(m.to_string());
    // Chromium accepts a byte order mark.
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| ExtensionError::BadManifest(format!("manifest.json is not JSON: {e}")))?;
    let obj = v.as_object().ok_or_else(|| bad("manifest.json is not an object"))?;
    let str_of = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
    let manifest_version = obj.get("manifest_version").and_then(Value::as_u64).ok_or_else(|| bad("no manifest_version"))?;
    if !(2..=3).contains(&manifest_version) {
        return Err(ExtensionError::UnsupportedManifestVersion(manifest_version));
    }
    let version = str_of("version").ok_or_else(|| bad("no version"))?;
    if !valid_version(&version) {
        return Err(ExtensionError::BadManifest(format!("version {version:?} is not 1 to 4 numbers")));
    }
    let locale_messages = str_of("default_locale").and_then(|l| messages(&l));
    let localize = |s: String| -> String {
        let Some(key) = s.strip_prefix("__MSG_").and_then(|r| r.strip_suffix("__")) else { return s };
        locale_messages
            .as_ref()
            .and_then(Value::as_object)
            .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
            .and_then(|(_, v)| v.get("message").and_then(Value::as_str))
            .map(str::to_string)
            .unwrap_or(s)
    };
    let name = str_of("name").map(localize).filter(|n| !n.trim().is_empty()).ok_or_else(|| bad("no name"))?;
    let description = str_of("description").map(localize).unwrap_or_default();
    let page_at = |section: &str, key: &str| {
        obj.get(section).and_then(|s| s.get(key)).and_then(Value::as_str).map(str::to_string).filter(|s| !s.is_empty())
    };
    let popup = page_at("action", "default_popup")
        .or_else(|| page_at("browser_action", "default_popup"))
        .or_else(|| page_at("page_action", "default_popup"));
    let options = page_at("options_ui", "page").or_else(|| str_of("options_page").filter(|s| !s.is_empty()));
    let strings = |v: Option<&Value>| -> Vec<String> {
        v.and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default()
    };
    let all_permissions = strings(obj.get("permissions"));
    let is_host = |p: &str| p == "<all_urls>" || p.contains("://");
    let mut sites: Vec<String> = strings(obj.get("host_permissions"));
    sites.extend(all_permissions.iter().filter(|p| is_host(p)).cloned());
    if let Some(scripts) = obj.get("content_scripts").and_then(Value::as_array) {
        for s in scripts {
            sites.extend(strings(s.get("matches")));
        }
    }
    let mut seen = HashSet::new();
    sites.retain(|s| seen.insert(s.clone()));
    let permissions = all_permissions.into_iter().filter(|p| !is_host(p)).collect();
    Ok(ExtensionManifest {
        manifest_version,
        name,
        version,
        description,
        popup,
        options,
        permissions,
        sites,
        has_key: obj.get("key").and_then(Value::as_str).is_some_and(|k| !k.is_empty()),
    })
}

/// Chromium's extension version: one to four dot-separated integers of at
/// most 65535, without leading zeros or signs.
pub fn valid_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    (1..=4).contains(&parts.len())
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 5
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
                && p.parse::<u32>().is_ok_and(|n| n <= 65535)
        })
}

/// An extension id: 32 lowercase letters `a` to `p`.
pub fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The URL of a page inside an extension, from a path in its manifest
/// (`popup.html`, `/content/options.html`). Only plain relative paths:
/// letters, digits, `-`, `_`, `.`, `~` and `/` between names; no `.` or `..`
/// names, no empty names, no query or fragment, no scheme.
pub fn extension_page_url(id: &str, page: &str) -> Result<String, ExtensionError> {
    if !valid_id(id) {
        return Err(ExtensionError::BadId(id.to_string()));
    }
    let path = page.strip_prefix('/').unwrap_or(page);
    let plain = !path.is_empty()
        && path.len() <= 512
        && path.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/'))
        && path.split('/').all(|n| !n.is_empty() && n != "." && n != "..");
    if !plain {
        return Err(ExtensionError::BadPage(page.to_string()));
    }
    Ok(format!("{EXTENSION_SCHEME}://{id}/{path}"))
}

/// The extension id of a `chrome-extension://<id>/...` URL, if it is one
/// in canonical form (no user, password or port).
pub fn extension_of_url(url: &str) -> Option<String> {
    let u = Url::parse(url).ok()?;
    if u.scheme() != EXTENSION_SCHEME || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let host = u.host_str()?;
    valid_id(host).then(|| host.to_string())
}

/// The top-level navigation rule of a normal view. `scope` is the extension
/// a view was opened for ([`crate::BrowserView::open_extension_page`]): its
/// own pages open there as well as http(s). Every other extension page,
/// `edge://`, `chrome://` and the rest are refused as before.
pub fn check_scoped_navigation(scope: Option<&str>, url: &str) -> Result<(), Refusal> {
    if let Some(scope) = scope
        && extension_of_url(url).is_some_and(|id| id == scope)
    {
        return Ok(());
    }
    policy::check_navigation(url)
}

// ------------------------------------------------------------------ unpacking

/// Limits for [`unpack_archive`]. The defaults are far above any real
/// extension (uBlock Origin Lite: about 1000 files, 33 MB unpacked).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnpackLimits {
    pub max_archive_bytes: u64,
    pub max_entries: usize,
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
}

impl Default for UnpackLimits {
    fn default() -> Self {
        Self { max_archive_bytes: 256 << 20, max_entries: 20_000, max_file_bytes: 128 << 20, max_total_bytes: 512 << 20 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum UnpackError {
    #[error("the target folder {0} is not an absolute path")]
    RelativeTarget(PathBuf),
    /// Unpacking never writes into a folder that has something in it.
    #[error("the target folder {0} already exists and is not empty")]
    TargetNotEmpty(PathBuf),
    #[error("could not read or write: {0}")]
    Io(String),
    #[error("the archive is larger than the limit")]
    TooBig,
    #[error("not a .zip or .crx file")]
    NotAnArchive,
    #[error("the .crx header is not valid: {0}")]
    BadCrx(String),
    #[error("the zip is not valid: {0}")]
    BadZip(String),
    #[error("the zip uses a feature this reader does not support: {0}")]
    Unsupported(String),
    /// A name that would leave the folder or mean another file on Windows.
    #[error("the archive holds an unsafe name: {0:?}")]
    UnsafeName(String),
    #[error("the archive holds {0:?} twice")]
    Duplicate(String),
    #[error("the archive has more files than the limit")]
    TooManyEntries,
    #[error("the archive unpacks to more bytes than the limit")]
    TooLarge,
    #[error("the archive holds a link ({0:?})")]
    Link(String),
    #[error("{0:?} is damaged (size or checksum does not match)")]
    Damaged(String),
    #[error("the archive has no manifest.json at its top (or in one top folder)")]
    NoManifest,
}

/// Unpack a `.zip` or `.crx` (CRX2 or CRX3: a header, then a zip) into
/// `into`, which must be an absolute path that does not exist yet or is an
/// empty folder. Returns the extension's folder: `into`, or its only top
/// folder when the archive wraps everything in one. Skips `__MACOSX/` and
/// the store's `_metadata/` signatures (the browser refuses `_` names in an
/// unpacked folder; WebView2 158 accepted `_metadata` too, it is just of no
/// use outside the store). On any error the files written so far are removed.
pub fn unpack_archive(archive: &Path, into: &Path, limits: UnpackLimits) -> Result<PathBuf, UnpackError> {
    let len = fs::metadata(archive).map_err(|e| UnpackError::Io(e.to_string()))?.len();
    if len > limits.max_archive_bytes {
        return Err(UnpackError::TooBig);
    }
    let bytes = fs::read(archive).map_err(|e| UnpackError::Io(e.to_string()))?;
    unpack_bytes(&bytes, into, limits)
}

/// [`unpack_archive`] for bytes already in memory.
pub fn unpack_bytes(bytes: &[u8], into: &Path, limits: UnpackLimits) -> Result<PathBuf, UnpackError> {
    if bytes.len() as u64 > limits.max_archive_bytes {
        return Err(UnpackError::TooBig);
    }
    if !into.is_absolute() {
        return Err(UnpackError::RelativeTarget(into.to_path_buf()));
    }
    let zip = zip_of(bytes)?;
    let entries = read_central_directory(zip, limits)?;
    let created = match fs::read_dir(into) {
        Ok(mut rd) => {
            if rd.next().is_some() {
                return Err(UnpackError::TargetNotEmpty(into.to_path_buf()));
            }
            false
        }
        Err(_) => {
            fs::create_dir_all(into).map_err(|e| UnpackError::Io(e.to_string()))?;
            true
        }
    };
    match write_entries(zip, &entries, into, limits) {
        Ok(()) => {}
        Err(e) => {
            clean_target(into, created);
            return Err(e);
        }
    }
    match extension_root(into) {
        Some(root) => Ok(root),
        None => {
            clean_target(into, created);
            Err(UnpackError::NoManifest)
        }
    }
}

/// Remove what an unpack wrote: the folder if it made it, else its contents
/// (it was empty before).
fn clean_target(into: &Path, created: bool) {
    if created {
        let _ = fs::remove_dir_all(into);
    } else if let Ok(rd) = fs::read_dir(into) {
        for e in rd.flatten() {
            let p = e.path();
            let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
        }
    }
}

fn extension_root(into: &Path) -> Option<PathBuf> {
    if into.join("manifest.json").is_file() {
        return Some(into.to_path_buf());
    }
    let children: Vec<PathBuf> = fs::read_dir(into).ok()?.flatten().map(|e| e.path()).collect();
    match children.as_slice() {
        [only] if only.is_dir() && only.join("manifest.json").is_file() => Some(only.clone()),
        _ => None,
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// The zip part of an archive: the whole file, or what follows a CRX header.
fn zip_of(bytes: &[u8]) -> Result<&[u8], UnpackError> {
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return Ok(bytes);
    }
    if !bytes.starts_with(b"Cr24") {
        return Err(UnpackError::NotAnArchive);
    }
    let bad = |m: &str| UnpackError::BadCrx(m.to_string());
    let version = u32_at(bytes, 4).ok_or_else(|| bad("truncated"))?;
    let start = match version {
        3 => 12usize.checked_add(u32_at(bytes, 8).ok_or_else(|| bad("truncated"))? as usize),
        2 => {
            let key = u32_at(bytes, 8).ok_or_else(|| bad("truncated"))? as usize;
            let sig = u32_at(bytes, 12).ok_or_else(|| bad("truncated"))? as usize;
            16usize.checked_add(key).and_then(|n| n.checked_add(sig))
        }
        v => return Err(UnpackError::BadCrx(format!("version {v}"))),
    }
    .ok_or_else(|| bad("header size overflows"))?;
    let zip = bytes.get(start..).filter(|z| !z.is_empty()).ok_or_else(|| bad("the header is longer than the file"))?;
    if !zip.starts_with(b"PK") {
        return Err(bad("no zip after the header"));
    }
    Ok(zip)
}

struct Entry {
    name: String,
    method: u16,
    crc: u32,
    compressed: u64,
    size: u64,
    local_offset: u64,
    dir: bool,
}

fn read_central_directory(zip: &[u8], limits: UnpackLimits) -> Result<Vec<Entry>, UnpackError> {
    let bad = |m: &str| UnpackError::BadZip(m.to_string());
    // The end record is in the last 22 + 65535 bytes.
    let floor = zip.len().saturating_sub(22 + 65_535);
    let eocd = (floor..zip.len().saturating_sub(21))
        .rev()
        .find(|&i| zip[i..].starts_with(b"PK\x05\x06"))
        .ok_or_else(|| bad("no end of central directory"))?;
    let disk = u16_at(zip, eocd + 4).unwrap_or(1);
    let count = u16_at(zip, eocd + 10).ok_or_else(|| bad("truncated end record"))? as usize;
    let cd_size = u32_at(zip, eocd + 12).ok_or_else(|| bad("truncated end record"))? as usize;
    let cd_offset = u32_at(zip, eocd + 16).ok_or_else(|| bad("truncated end record"))? as usize;
    if disk != 0 {
        return Err(UnpackError::Unsupported("multi-part archive".into()));
    }
    if count == 0xFFFF || cd_offset == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF {
        return Err(UnpackError::Unsupported("zip64".into()));
    }
    if count > limits.max_entries {
        return Err(UnpackError::TooManyEntries);
    }
    let cd = zip.get(cd_offset..cd_offset.checked_add(cd_size).ok_or_else(|| bad("overflow"))?).ok_or_else(|| bad("central directory out of range"))?;
    let mut entries = Vec::with_capacity(count);
    let mut seen = HashSet::new();
    let mut at = 0usize;
    for _ in 0..count {
        if !cd.get(at..).is_some_and(|r| r.starts_with(b"PK\x01\x02")) {
            return Err(bad("broken central directory entry"));
        }
        let field = |off: usize| u16_at(cd, at + off).ok_or_else(|| bad("truncated entry"));
        let field32 = |off: usize| u32_at(cd, at + off).ok_or_else(|| bad("truncated entry"));
        let made_by_host = field(4)? >> 8;
        let flags = field(8)?;
        let method = field(10)?;
        let crc = field32(16)?;
        let compressed = field32(20)?;
        let size = field32(24)?;
        let name_len = field(28)? as usize;
        let extra_len = field(30)? as usize;
        let comment_len = field(32)? as usize;
        let external = field32(38)?;
        let local_offset = field32(42)?;
        let raw = cd.get(at + 46..at + 46 + name_len).ok_or_else(|| bad("truncated name"))?;
        at += 46 + name_len + extra_len + comment_len;
        let name = String::from_utf8(raw.to_vec()).map_err(|_| UnpackError::UnsafeName(String::from_utf8_lossy(raw).to_string()))?;
        if flags & 1 != 0 {
            return Err(UnpackError::Unsupported(format!("encrypted entry {name:?}")));
        }
        if compressed == 0xFFFF_FFFF || size == 0xFFFF_FFFF || local_offset == 0xFFFF_FFFF {
            return Err(UnpackError::Unsupported("zip64".into()));
        }
        // Unix symlink (S_IFLNK) in the high bits of the external attributes.
        if made_by_host == 3 && (external >> 16) & 0o170000 == 0o120000 {
            return Err(UnpackError::Link(name));
        }
        let unified = name.replace('\\', "/");
        let dir = unified.ends_with('/');
        let path = unified.trim_end_matches('/');
        if skipped(path) {
            continue;
        }
        if !safe_relative_path(path) {
            return Err(UnpackError::UnsafeName(name));
        }
        if !seen.insert(path.to_lowercase()) && !dir {
            return Err(UnpackError::Duplicate(name));
        }
        if !dir && method != 0 && method != 8 {
            return Err(UnpackError::Unsupported(format!("compression method {method} for {name:?}")));
        }
        if u64::from(size) > limits.max_file_bytes {
            return Err(UnpackError::TooLarge);
        }
        entries.push(Entry {
            name: path.to_string(),
            method,
            crc,
            compressed: u64::from(compressed),
            size: u64::from(size),
            local_offset: u64::from(local_offset),
            dir,
        });
    }
    let total: u64 = entries.iter().map(|e| e.size).sum();
    if total > limits.max_total_bytes {
        return Err(UnpackError::TooLarge);
    }
    Ok(entries)
}

/// Entries that are not part of an unpacked extension.
fn skipped(path: &str) -> bool {
    let first = path.split('/').next().unwrap_or("");
    path.is_empty() || first == "__MACOSX" || first == "_metadata" || path.split('/').nth(1) == Some("_metadata")
}

/// A relative path that stays inside the target on Windows: no root, drive,
/// share or stream; no `.`/`..`/empty names; no names Windows changes
/// (trailing dot or space) or treats as devices; no control characters.
pub fn safe_relative_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 240
        && !path.starts_with('/')
        && path.split('/').all(|n| {
            !n.is_empty()
                && n.len() <= 120
                && n != "."
                && n != ".."
                && !n.ends_with(['.', ' '])
                && !n.chars().any(|c| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\\'))
                && !policy::is_reserved_device(n)
        })
}

fn write_entries(zip: &[u8], entries: &[Entry], into: &Path, limits: UnpackLimits) -> Result<(), UnpackError> {
    let bad = |m: String| UnpackError::BadZip(m);
    let io = |e: std::io::Error| UnpackError::Io(e.to_string());
    let mut total = 0u64;
    for e in entries {
        let target = e.name.split('/').fold(into.to_path_buf(), |p, n| p.join(n));
        if e.dir {
            fs::create_dir_all(&target).map_err(io)?;
            continue;
        }
        let at = e.local_offset as usize;
        if !zip.get(at..).is_some_and(|r| r.starts_with(b"PK\x03\x04")) {
            return Err(bad(format!("no local header for {:?}", e.name)));
        }
        let name_len = u16_at(zip, at + 26).ok_or_else(|| bad("truncated local header".into()))? as usize;
        let extra_len = u16_at(zip, at + 28).ok_or_else(|| bad("truncated local header".into()))? as usize;
        let start = at + 30 + name_len + extra_len;
        let data = zip
            .get(start..start.saturating_add(e.compressed as usize))
            .ok_or_else(|| bad(format!("data of {:?} out of range", e.name)))?;
        let out = match e.method {
            0 => data.to_vec(),
            _ => miniz_oxide::inflate::decompress_to_vec_with_limit(data, e.size as usize)
                .map_err(|_| UnpackError::Damaged(e.name.clone()))?,
        };
        if out.len() as u64 != e.size || crc32(&out) != e.crc {
            return Err(UnpackError::Damaged(e.name.clone()));
        }
        total += e.size;
        if total > limits.max_total_bytes {
            return Err(UnpackError::TooLarge);
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        // create_new: never follows into or replaces an existing file.
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&target).map_err(io)?;
        f.write_all(&out).map_err(io)?;
    }
    Ok(())
}

/// CRC-32 (IEEE), as zip stores it.
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        t
    });
    !data.iter().fold(!0u32, |c, &b| table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8))
}

impl fmt::Display for ExtensionWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ExtensionWarning::AllSites => "It can read and change every page you open in this profile.",
            ExtensionWarning::Proxy => "It can send all traffic of this profile through a proxy.",
            ExtensionWarning::Requests => "It can watch and answer the requests of pages, proxy passwords included.",
            ExtensionWarning::Cookies => "It can read and set cookies.",
            ExtensionWarning::Downloads => "It can start downloads.",
            ExtensionWarning::NativeMessaging => "It wants to talk to programs on this computer (not available here).",
            ExtensionWarning::Debugger => "It wants debugger access to pages.",
            ExtensionWarning::ManifestV2 => "It is a Manifest V2 extension, which a browser update may turn off.",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "abcdefghijklmnopabcdefghijklmnop";

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out").join("test-tmp").join("ext").join(name);
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn mv3(extra: &str) -> String {
        format!(r#"{{"manifest_version": 3, "name": "T", "version": "1.2.3"{extra}}}"#)
    }

    fn no_messages(_: &str) -> Option<Value> {
        None
    }

    #[test]
    fn manifests_are_read() {
        let m = parse_manifest(
            &mv3(r#", "action": {"default_popup": "popup.html"}, "options_ui": {"page": "/opt/o.html"},
                "permissions": ["storage", "proxy", "webRequest"], "host_permissions": ["<all_urls>"],
                "content_scripts": [{"matches": ["https://*/*", "<all_urls>"], "js": ["c.js"]}]"#),
            no_messages,
        )
        .unwrap();
        assert_eq!(m.manifest_version, 3);
        assert_eq!((m.name.as_str(), m.version.as_str()), ("T", "1.2.3"));
        assert_eq!(m.popup.as_deref(), Some("popup.html"));
        assert_eq!(m.options.as_deref(), Some("/opt/o.html"));
        assert_eq!(m.sites, vec!["<all_urls>".to_string(), "https://*/*".to_string()]);
        assert!(m.reads_all_sites() && !m.has_key);
        assert_eq!(m.warnings(), vec![ExtensionWarning::AllSites, ExtensionWarning::Proxy, ExtensionWarning::Requests]);
        // options_page is the older spelling; BOM allowed.
        let m = parse_manifest(&format!("\u{feff}{}", mv3(r#", "options_page": "o.html", "key": "abc""#)), no_messages).unwrap();
        assert_eq!((m.options.as_deref(), m.popup, m.has_key), (Some("o.html"), None, true));
        let narrow = parse_manifest(&mv3(r#", "host_permissions": ["https://example.com/*"]"#), no_messages).unwrap();
        assert!(!narrow.reads_all_sites() && narrow.warnings().is_empty());
    }

    #[test]
    fn localized_names() {
        let text = r#"{"manifest_version": 3, "name": "__MSG_extName__", "description": "__MSG_missing__",
            "version": "9.8", "default_locale": "en"}"#;
        let msgs = |l: &str| (l == "en").then(|| serde_json::json!({"extname": {"message": "FoxyProxy"}}));
        let m = parse_manifest(text, msgs).unwrap();
        assert_eq!(m.name, "FoxyProxy");
        assert_eq!(m.description, "__MSG_missing__");
    }

    #[test]
    fn bad_manifests_are_refused() {
        let cases = [
            ("not json", "{"),
            ("not an object", "[]"),
            ("no version", r#"{"manifest_version": 3, "name": "T"}"#),
            ("no name", r#"{"manifest_version": 3, "version": "1"}"#),
            ("blank name", r#"{"manifest_version": 3, "name": " ", "version": "1"}"#),
            ("no manifest_version", r#"{"name": "T", "version": "1"}"#),
            ("bad version", r#"{"manifest_version": 3, "name": "T", "version": "1.0-beta"}"#),
        ];
        for (what, text) in cases {
            assert!(matches!(parse_manifest(text, no_messages), Err(ExtensionError::BadManifest(_))), "{what}");
        }
        for n in [0, 1, 4] {
            let text = format!(r#"{{"manifest_version": {n}, "name": "T", "version": "1"}}"#);
            assert_eq!(parse_manifest(&text, no_messages), Err(ExtensionError::UnsupportedManifestVersion(n)));
        }
        // V2 loads (WebView2 158 runs it) with a warning; its popup is found.
        let v2 = r#"{"manifest_version": 2, "name": "T", "version": "1", "browser_action": {"default_popup": "p.html"},
            "permissions": ["webRequest", "webRequestBlocking", "<all_urls>"]}"#;
        let m = parse_manifest(v2, no_messages).unwrap();
        assert_eq!(m.popup.as_deref(), Some("p.html"));
        assert_eq!(m.sites, vec!["<all_urls>".to_string()]);
        assert_eq!(m.permissions, vec!["webRequest".to_string(), "webRequestBlocking".to_string()]);
        assert_eq!(m.warnings(), vec![ExtensionWarning::AllSites, ExtensionWarning::Requests, ExtensionWarning::ManifestV2]);
    }

    #[test]
    fn versions() {
        for ok in ["1", "0", "1.2.3.4", "2026.1127.1828", "65535.0"] {
            assert!(valid_version(ok), "{ok}");
        }
        for bad in ["", "1.", ".1", "1.2.3.4.5", "01", "1.-1", "65536", "1 .2", "v1", "1.0b"] {
            assert!(!valid_version(bad), "{bad}");
        }
    }

    #[test]
    fn folders() {
        assert!(matches!(read_manifest(Path::new("relative/ext")), Err(ExtensionError::RelativeFolder(_))));
        let root = scratch("folders");
        assert!(matches!(read_manifest(&root), Err(ExtensionError::NotAFolder(_))));
        // A folder whose own name starts with "_" is fine (WebView2 158 took it).
        fs::create_dir_all(root.join("_named")).unwrap();
        fs::write(root.join("_named").join("manifest.json"), r#"{"manifest_version": 3, "name": "N", "version": "1"}"#).unwrap();
        assert!(read_manifest(&root.join("_named")).is_ok());
        fs::create_dir_all(root.join("_named").join("_metadata")).unwrap();
        assert!(read_manifest(&root.join("_named")).is_ok());
        fs::write(root.join("_named").join("_foo.js"), "1").unwrap();
        assert_eq!(read_manifest(&root.join("_named")), Err(ExtensionError::ReservedName("_foo.js".into())));
        let ext = root.join("ext");
        fs::create_dir_all(ext.join("_locales").join("en_US")).unwrap();
        assert!(matches!(read_manifest(&ext), Err(ExtensionError::NoManifest(_))));
        fs::write(ext.join("manifest.json"), r#"{"manifest_version": 3, "name": "__MSG_n__", "version": "1", "default_locale": "en-US"}"#).unwrap();
        fs::write(ext.join("_locales").join("en_US").join("messages.json"), r#"{"n": {"message": "Named"}}"#).unwrap();
        assert_eq!(read_manifest(&ext).unwrap().name, "Named");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ids_and_pages() {
        assert!(valid_id(ID));
        for bad in ["", "abc", &ID.to_uppercase(), &format!("{}q", &ID[..31]), &format!("{ID}a"), "abcdefghijklmnop-bcdefghijklmnop"] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert_eq!(extension_page_url(ID, "popup.html").unwrap(), format!("chrome-extension://{ID}/popup.html"));
        assert_eq!(extension_page_url(ID, "/content/options.html").unwrap(), format!("chrome-extension://{ID}/content/options.html"));
        for hostile in [
            "", "/", "../popup.html", "a/../../b.html", "./p.html", "a//b.html", "//evil.example/x", "https://evil.example/",
            "javascript:alert(1)", "a\\b.html", "%2e%2e/x.html", "p.html?x=1", "p.html#frag", "p .html", "p\u{0}.html",
            "ü.html", "C:/x.html",
        ] {
            assert!(matches!(extension_page_url(ID, hostile), Err(ExtensionError::BadPage(_))), "{hostile:?}");
        }
        assert!(matches!(extension_page_url("ABC", "popup.html"), Err(ExtensionError::BadId(_))));
    }

    #[test]
    fn scoped_navigation() {
        let other = "pppppppppppppppppppppppppppppppp";
        let own = format!("chrome-extension://{ID}/popup.html");
        assert!(check_scoped_navigation(Some(ID), &own).is_ok());
        assert!(check_scoped_navigation(Some(ID), &format!("chrome-extension://{ID}/dashboard.html#settings")).is_ok());
        assert!(check_scoped_navigation(Some(ID), "https://example.com/").is_ok());
        assert!(check_scoped_navigation(None, "https://example.com/").is_ok());
        // No scope, another extension, or a disguised URL: refused.
        for (scope, url) in [
            (None, own.clone()),
            (Some(ID), format!("chrome-extension://{other}/popup.html")),
            (Some(ID), format!("chrome-extension://user@{ID}/popup.html")),
            (Some(ID), format!("chrome-extension://{ID}:80/popup.html")),
            (Some(ID), format!("chrome-extension://{}/popup.html", ID.to_uppercase())),
            (Some(ID), format!("chrome-extension:{ID}/popup.html")),
            (Some(ID), format!("chrome-extension:///{ID}/popup.html")),
            (Some(ID), format!("extension://{ID}/popup.html")),
            (Some(ID), format!("blob:chrome-extension://{ID}/0f1e2d3c")),
            (Some(ID), format!("filesystem:chrome-extension://{ID}/temporary/x.html")),
            (Some(ID), "edge://extensions".to_string()),
            (Some(ID), "chrome://extensions".to_string()),
            (Some(ID), "file:///C:/Windows/win.ini".to_string()),
            (Some(ID), "data:text/html,x".to_string()),
            (Some(ID), "javascript:alert(1)".to_string()),
        ] {
            assert!(check_scoped_navigation(scope, &url).is_err(), "{scope:?} {url}");
        }
        assert_eq!(extension_of_url(&own).as_deref(), Some(ID));
        assert_eq!(extension_of_url("https://example.com/"), None);
    }

    #[test]
    fn hresults_are_typed() {
        let folder = Path::new("C:\\no-such-folder\\ext");
        assert_eq!(error_of_hresult(hresult::NOT_SUPPORTED, "", Some(folder)), ExtensionError::NotEnabled);
        assert!(matches!(error_of_hresult(hresult::FILE_NOT_FOUND, "", Some(folder)), ExtensionError::BadManifest(_)));
        assert_eq!(error_of_hresult(hresult::ACCESS_DENIED, "", Some(folder)), ExtensionError::ReservedName("_".into()));
        assert!(is_builtin("mhjfbmdgcfjbbpaeojofohoefgiehjai") && !is_builtin(ID));
        assert!(matches!(error_of_hresult(0x8000_4005, "Unspecified error", None), ExtensionError::Platform { code: 0x8000_4005, .. }));
    }

    // ------------------------------------------------------------ zip

    /// A zip writer for the tests: (name, data, deflate?, unix mode).
    fn zip(entries: &[(&str, &[u8], bool, Option<u32>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for (name, data, deflate, mode) in entries {
            let packed = if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let method: u16 = if *deflate { 8 } else { 0 };
            let offset = out.len() as u32;
            let crc = crc32(data);
            let mut local = b"PK\x03\x04".to_vec();
            for v in [20u16, 0, method, 0, 0] {
                local.extend_from_slice(&v.to_le_bytes());
            }
            for v in [crc, packed.len() as u32, data.len() as u32] {
                local.extend_from_slice(&v.to_le_bytes());
            }
            local.extend_from_slice(&(name.len() as u16).to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes());
            local.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&local);
            out.extend_from_slice(&packed);
            let made_by: u16 = if mode.is_some() { 3 << 8 | 20 } else { 20 };
            let mut c = b"PK\x01\x02".to_vec();
            for v in [made_by, 20, 0, method, 0, 0] {
                c.extend_from_slice(&v.to_le_bytes());
            }
            for v in [crc, packed.len() as u32, data.len() as u32] {
                c.extend_from_slice(&v.to_le_bytes());
            }
            for v in [name.len() as u16, 0, 0, 0, 0] {
                c.extend_from_slice(&v.to_le_bytes());
            }
            c.extend_from_slice(&(mode.unwrap_or(0) << 16).to_le_bytes());
            c.extend_from_slice(&offset.to_le_bytes());
            c.extend_from_slice(name.as_bytes());
            cd.extend_from_slice(&c);
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&cd);
        let mut end = b"PK\x05\x06".to_vec();
        for v in [0u16, 0, entries.len() as u16, entries.len() as u16] {
            end.extend_from_slice(&v.to_le_bytes());
        }
        end.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        end.extend_from_slice(&cd_offset.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&end);
        out
    }

    fn crx3(zip: &[u8]) -> Vec<u8> {
        let header = vec![7u8; 37];
        let mut out = b"Cr24".to_vec();
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(&(header.len() as u32).to_le_bytes());
        out.extend_from_slice(&header);
        out.extend_from_slice(zip);
        out
    }

    const MANIFEST: &[u8] = br#"{"manifest_version": 3, "name": "Z", "version": "1"}"#;

    #[test]
    fn zips_and_crx_unpack() {
        let root = scratch("unpack");
        let z = zip(&[
            ("manifest.json", MANIFEST, true, None),
            ("js/", b"", false, None),
            ("js/bg.js", b"console.log(1)", false, None),
            ("_locales/en/messages.json", b"{}", true, None),
            ("_metadata/verified_contents.json", b"[]", false, None),
            ("__MACOSX/._manifest.json", b"x", false, None),
        ]);
        let out = unpack_bytes(&z, &root.join("a"), UnpackLimits::default()).unwrap();
        assert_eq!(out, root.join("a"));
        assert_eq!(fs::read(out.join("manifest.json")).unwrap(), MANIFEST);
        assert_eq!(fs::read_to_string(out.join("js").join("bg.js")).unwrap(), "console.log(1)");
        assert!(out.join("_locales").join("en").join("messages.json").is_file());
        assert!(!out.join("_metadata").exists() && !out.join("__MACOSX").exists());
        assert_eq!(read_manifest(&out).unwrap().name, "Z");
        // A CRX3 is a header and the same zip; one top folder is the root.
        let wrapped = zip(&[("uBlock0.chromium/manifest.json", MANIFEST, true, None), ("uBlock0.chromium/x.js", b"1", true, None)]);
        let out = unpack_bytes(&crx3(&wrapped), &root.join("b"), UnpackLimits::default()).unwrap();
        assert_eq!(out, root.join("b").join("uBlock0.chromium"));
        // An existing empty folder is fine; one with files is not touched.
        fs::create_dir_all(root.join("c")).unwrap();
        assert!(unpack_bytes(&z, &root.join("c"), UnpackLimits::default()).is_ok());
        assert!(matches!(unpack_bytes(&z, &root.join("c"), UnpackLimits::default()), Err(UnpackError::TargetNotEmpty(_))));
        assert_eq!(fs::read(root.join("c").join("manifest.json")).unwrap(), MANIFEST);
        assert!(matches!(unpack_bytes(&z, Path::new("rel"), UnpackLimits::default()), Err(UnpackError::RelativeTarget(_))));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hostile_archives_are_refused() {
        let root = scratch("hostile");
        let ok = ("manifest.json", MANIFEST, false, None);
        let names = [
            "../evil.txt", "a/../../evil.txt", "/abs.txt", "C:/Windows/evil.txt", "C:evil.txt", "a\\..\\..\\evil.txt",
            "\\\\server\\share\\x", "x.txt:stream", "CON", "dir/nul.txt", "COM1.js", "trailing.", "trailing ", "a//b",
            "./x", "a/./b", "ctl\u{1}.txt", "star*.txt",
        ];
        for (i, name) in names.iter().enumerate() {
            let z = zip(&[ok, (name, b"x", false, None)]);
            let target = root.join(format!("n{i}"));
            assert!(matches!(unpack_bytes(&z, &target, UnpackLimits::default()), Err(UnpackError::UnsafeName(_))), "{name:?}");
            assert!(!target.exists(), "{name:?} left files");
        }
        assert!(!root.join("evil.txt").exists() && !root.parent().unwrap().join("evil.txt").exists());
        type Check = fn(&UnpackError) -> bool;
        let cases: Vec<(&str, Vec<u8>, Check)> = vec![
            ("duplicate", zip(&[ok, ("A.js", b"1", false, None), ("a.js", b"2", false, None)]), |e| matches!(e, UnpackError::Duplicate(_))),
            ("symlink", zip(&[ok, ("link", b"/etc/passwd", false, Some(0o120777))]), |e| matches!(e, UnpackError::Link(_))),
            ("no manifest", zip(&[("x.js", b"1", false, None)]), |e| matches!(e, UnpackError::NoManifest)),
            ("two tops", zip(&[("a/manifest.json", MANIFEST, false, None), ("b/manifest.json", MANIFEST, false, None)]), |e| {
                matches!(e, UnpackError::NoManifest)
            }),
            ("not an archive", b"hello world, not a zip".to_vec(), |e| matches!(e, UnpackError::NotAnArchive)),
            ("empty", Vec::new(), |e| matches!(e, UnpackError::NotAnArchive)),
            ("truncated", zip(&[ok])[..40].to_vec(), |e| matches!(e, UnpackError::BadZip(_))),
        ];
        for (what, bytes, check) in cases {
            let target = root.join(what);
            let r = unpack_bytes(&bytes, &target, UnpackLimits::default());
            assert!(r.as_ref().is_err_and(check), "{what}: {r:?}");
            assert!(!target.exists(), "{what} left files");
        }
        // A damaged byte fails the checksum; nothing stays behind.
        let mut z = zip(&[ok, ("data.bin", &[1u8; 100], false, None)]);
        let pos = z.windows(4).position(|w| w == [1, 1, 1, 1]).unwrap();
        z[pos] = 2;
        assert!(matches!(unpack_bytes(&z, &root.join("crc"), UnpackLimits::default()), Err(UnpackError::Damaged(_))));
        assert!(!root.join("crc").exists());
        // Encrypted entries.
        let mut z = zip(&[ok]);
        let cd = z.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        z[cd + 8] = 1;
        assert!(matches!(unpack_bytes(&z, &root.join("enc"), UnpackLimits::default()), Err(UnpackError::Unsupported(_))));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn size_limits_stop_bombs() {
        let root = scratch("limits");
        let zeros = vec![0u8; 4 << 20];
        let bomb = zip(&[("manifest.json", MANIFEST, false, None), ("zeros.bin", &zeros, true, None)]);
        assert!(bomb.len() < 64 << 10, "compresses well");
        let small = UnpackLimits { max_file_bytes: 1 << 20, ..Default::default() };
        assert_eq!(unpack_bytes(&bomb, &root.join("a"), small), Err(UnpackError::TooLarge));
        let total = UnpackLimits { max_total_bytes: 1 << 20, ..Default::default() };
        assert_eq!(unpack_bytes(&bomb, &root.join("b"), total), Err(UnpackError::TooLarge));
        let few = UnpackLimits { max_entries: 1, ..Default::default() };
        assert_eq!(unpack_bytes(&bomb, &root.join("c"), few), Err(UnpackError::TooManyEntries));
        let tiny = UnpackLimits { max_archive_bytes: 100, ..Default::default() };
        assert_eq!(unpack_bytes(&bomb, &root.join("d"), tiny), Err(UnpackError::TooBig));
        // A size that lies: the header says 10 bytes, the data inflates to 4 MiB.
        let mut liar = bomb.clone();
        let cd = liar.windows(4).rposition(|w| w == b"PK\x01\x02").unwrap();
        liar[cd + 24..cd + 28].copy_from_slice(&10u32.to_le_bytes());
        assert!(matches!(unpack_bytes(&liar, &root.join("e"), UnpackLimits::default()), Err(UnpackError::Damaged(_))));
        for t in ["a", "b", "c", "d", "e"] {
            assert!(!root.join(t).exists(), "{t}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn crx_headers() {
        let root = scratch("crx");
        let z = zip(&[("manifest.json", MANIFEST, false, None)]);
        let mut lying = crx3(&z);
        lying[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(unpack_bytes(&lying, &root.join("a"), UnpackLimits::default()), Err(UnpackError::BadCrx(_))));
        let mut v9 = crx3(&z);
        v9[4] = 9;
        assert!(matches!(unpack_bytes(&v9, &root.join("b"), UnpackLimits::default()), Err(UnpackError::BadCrx(_))));
        let mut v2 = b"Cr24".to_vec();
        for v in [2u32, 3, 2] {
            v2.extend_from_slice(&v.to_le_bytes());
        }
        v2.extend_from_slice(b"keysg");
        v2.extend_from_slice(&z);
        assert!(unpack_bytes(&v2, &root.join("c"), UnpackLimits::default()).is_ok());
        assert!(matches!(unpack_bytes(b"Cr24\x03\0\0\0", &root.join("d"), UnpackLimits::default()), Err(UnpackError::BadCrx(_))));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn crc_matches_the_standard() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn safe_paths() {
        assert!(safe_relative_path("js/background.js"));
        assert!(safe_relative_path("_locales/en/messages.json"));
        assert!(!safe_relative_path(""));
        assert!(!safe_relative_path(&"a/".repeat(130)));
    }
}
