//! Helpers for the browser example: a timestamped log, a capture thread that
//! photographs the example's own window (PrintWindow), and a tiny local HTTP
//! server with test pages. No synthetic input anywhere.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

// ------------------------------------------------------------------ log

struct Log {
    start: Instant,
    file: Mutex<Option<std::fs::File>>,
}

static LOG: OnceLock<Log> = OnceLock::new();

pub fn init_log(path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let file = std::fs::File::create(path).ok();
    let _ = LOG.set(Log { start: Instant::now(), file: Mutex::new(file) });
}

pub fn since_start_ms() -> f64 {
    LOG.get().map(|l| l.start.elapsed().as_secs_f64() * 1000.0).unwrap_or(0.0)
}

pub fn write_log(line: &str) {
    let ms = since_start_ms();
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let text = format!("[{ms:>9.1}] [{epoch}] {line}");
    println!("{text}");
    if let Some(log) = LOG.get()
        && let Ok(mut f) = log.file.lock()
        && let Some(f) = f.as_mut()
    {
        let _ = writeln!(f, "{text}");
        let _ = f.flush();
    }
}

#[macro_export]
macro_rules! slog {
    ($($arg:tt)*) => { $crate::support::write_log(&format!($($arg)*)) };
}

// ------------------------------------------------------------------ capture

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::path::Path;

    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDC, ReleaseDC, SelectObject,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic, PW_RENDERFULLCONTENT};

    /// The window's client area through DWM; works while other windows cover it.
    pub fn print_window(top: isize) -> Option<(u32, u32, Vec<u8>)> {
        // SAFETY: GDI calls on a DIB we own; the HWND is our own window.
        unsafe {
            let hwnd = HWND(top as *mut c_void);
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc).ok()?;
            let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
            if w <= 0 || h <= 0 {
                return None;
            }
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            ReleaseDC(None, screen);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            SelectObject(mem, bmp.into());
            let ok = PrintWindow(hwnd, mem, PRINT_WINDOW_FLAGS(1 | PW_RENDERFULLCONTENT)).as_bool();
            let len = (w * h * 4) as usize;
            let mut rgba = if bits.is_null() { vec![0; len] } else { std::slice::from_raw_parts(bits as *const u8, len).to_vec() };
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            for px in rgba.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
                px[3] = 255;
            }
            ok.then_some((w as u32, h as u32, rgba))
        }
    }

    /// A top-level window: hwnd, class, title, (left, top, width, height).
    pub type WindowInfo = (isize, String, String, (i32, i32, i32, i32));

    /// Visible top-level windows of a process.
    pub fn process_windows(pid: u32) -> Vec<WindowInfo> {
        use windows::Win32::Foundation::LPARAM;
        use windows::core::BOOL;
        use windows::Win32::UI::WindowsAndMessaging::{
            EnumWindows, GetClassNameW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
        };
        unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
            // SAFETY: data is the Vec passed below, alive for the enumeration.
            let found = unsafe { &mut *(data.0 as *mut Vec<isize>) };
            found.push(h.0 as isize);
            BOOL(1)
        }
        let mut all: Vec<isize> = Vec::new();
        // SAFETY: plain enumeration and queries of top-level windows.
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
            all.into_iter()
                .filter_map(|h| {
                    let hwnd = HWND(h as *mut c_void);
                    let mut owner = 0u32;
                    GetWindowThreadProcessId(hwnd, Some(&mut owner));
                    if owner != pid || !IsWindowVisible(hwnd).as_bool() {
                        return None;
                    }
                    let mut class = [0u16; 128];
                    let n = GetClassNameW(hwnd, &mut class) as usize;
                    let mut title = [0u16; 256];
                    let t = GetWindowTextW(hwnd, &mut title) as usize;
                    let mut rc = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut rc);
                    Some((
                        h,
                        String::from_utf16_lossy(&class[..n]),
                        String::from_utf16_lossy(&title[..t]),
                        (rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top),
                    ))
                })
                .collect()
        }
    }

    pub fn is_minimized(top: isize) -> bool {
        // SAFETY: any handle is accepted.
        unsafe { IsIconic(HWND(top as *mut c_void)).as_bool() }
    }

    /// One of wry's host windows (class WRY_WEBVIEW) under the example's window.
    #[derive(Debug)]
    pub struct WryWindow {
        pub hwnd: isize,
        pub visible: bool,
        /// "none" (no window region), "simple", "complex" or "empty".
        pub region: &'static str,
    }

    pub fn wry_windows(top: isize) -> Vec<WryWindow> {
        use windows::Win32::Graphics::Gdi::{COMPLEXREGION, GetWindowRgnBox, NULLREGION, SIMPLEREGION};
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, IsWindowVisible};
        use windows::core::{PCWSTR, w};
        let mut out = Vec::new();
        let mut after: Option<HWND> = None;
        // SAFETY: window enumeration and queries on windows of this process.
        unsafe {
            while let Ok(h) = FindWindowExW(Some(HWND(top as *mut c_void)), after, w!("WRY_WEBVIEW"), PCWSTR::null()) {
                if h.is_invalid() || out.len() > 64 {
                    break;
                }
                let mut rc = RECT::default();
                let region = match GetWindowRgnBox(h, &mut rc) {
                    r if r == COMPLEXREGION => "complex",
                    r if r == SIMPLEREGION => "simple",
                    r if r == NULLREGION => "empty",
                    _ => "none",
                };
                out.push(WryWindow { hwnd: h.0 as isize, visible: IsWindowVisible(h).as_bool(), region });
                after = Some(h);
            }
        }
        out
    }

    pub fn save_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(rgba).map_err(|e| e.to_string())
    }
}

#[cfg(windows)]
pub use win::{WryWindow, is_minimized, process_windows, wry_windows};


pub struct CaptureRequest {
    pub path: PathBuf,
    pub done: futures::channel::oneshot::Sender<Result<(), String>>,
}

/// A thread that captures `top` on request (PrintWindow waits for the UI
/// thread, so it must not run on it).
pub fn start_capture(top: isize) -> Sender<CaptureRequest> {
    let (tx, rx) = channel::<CaptureRequest>();
    std::thread::spawn(move || {
        while let Ok(req) = rx.recv() {
            let t0 = Instant::now();
            #[cfg(windows)]
            let result = match win::print_window(top) {
                Some((w, h, rgba)) => win::save_png(&req.path, w, h, &rgba),
                None => Err("PrintWindow failed".into()),
            };
            #[cfg(not(windows))]
            let result: Result<(), String> = Err("capture needs Windows".into());
            write_log(&format!(
                "capture path={} ok={} ms={:.1}",
                req.path.display(),
                result.is_ok(),
                t0.elapsed().as_secs_f64() * 1000.0
            ));
            let _ = req.done.send(result);
        }
    });
    tx
}

// ------------------------------------------------------------------ test pages

/// Every request target the test server received, in order.
static HITS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// UDP datagrams received on the server's port (WebRTC's STUN probes).
static UDP_PACKETS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The request targets the test server received so far.
pub fn hits() -> Vec<String> {
    HITS.lock().map(|h| h.clone()).unwrap_or_default()
}

pub fn udp_packets() -> usize {
    UDP_PACKETS.load(std::sync::atomic::Ordering::SeqCst)
}

/// Serve the test pages on 127.0.0.1; returns the port. The same port
/// number also counts UDP datagrams.
pub fn start_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the test server");
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || serve(stream));
        }
    });
    if let Ok(udp) = std::net::UdpSocket::bind(("127.0.0.1", port)) {
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while udp.recv_from(&mut buf).is_ok() {
                UDP_PACKETS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
    }
    port
}

// ------------------------------------------------------------------ test proxy

/// What the test proxies received: `proxy<port> <method> <target> auth=<bool>`.
static PROXY_HITS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn proxy_hits() -> Vec<String> {
    PROXY_HITS.lock().map(|h| h.clone()).unwrap_or_default()
}

/// The test credentials the example's extension sends (wp-user:wp-pass).
const PROXY_AUTH: &str = "Basic d3AtdXNlcjp3cC1wYXNz";

/// A tiny HTTP proxy on 127.0.0.1: answers plain requests itself (so made-up
/// hosts like `fixed.example` load only through it) and tunnels CONNECT to
/// the real host. With `auth`, it asks for Basic credentials (realm
/// "wp-test") first. Returns its port.
pub fn start_proxy(auth: bool) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the test proxy");
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || proxy_serve(stream, auth, port));
        }
    });
    port
}

fn proxy_serve(mut stream: TcpStream, auth: bool, port: u16) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() || first.is_empty() {
        return;
    }
    let mut authorized = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        if let Some(v) = line.to_ascii_lowercase().strip_prefix("proxy-authorization:") {
            authorized = v.trim() == PROXY_AUTH.to_ascii_lowercase();
        }
    }
    let mut parts = first.split_whitespace();
    let (method, target) = (parts.next().unwrap_or("?").to_string(), parts.next().unwrap_or("").to_string());
    if let Ok(mut hits) = PROXY_HITS.lock() {
        hits.push(format!("proxy{port} {method} {target} auth={authorized}"));
    }
    if auth && !authorized {
        let _ = write!(
            stream,
            "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"wp-test\"\r\n\
             Content-Length: 0\r\nConnection: close\r\n\r\n"
        );
        return;
    }
    if method == "CONNECT" {
        let upstream = target
            .parse::<std::net::SocketAddr>()
            .ok()
            .map(|a| vec![a])
            .or_else(|| std::net::ToSocketAddrs::to_socket_addrs(&target).ok().map(|i| i.collect()))
            .and_then(|addrs: Vec<_>| addrs.into_iter().find_map(|a| TcpStream::connect_timeout(&a, std::time::Duration::from_secs(5)).ok()));
        let Some(mut up) = upstream else {
            let _ = write!(stream, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        };
        let _ = write!(stream, "HTTP/1.1 200 Connection Established\r\n\r\n");
        let _ = up.write_all(reader.buffer());
        let (Ok(mut up2), Ok(mut down2)) = (up.try_clone(), stream.try_clone()) else { return };
        let t = std::thread::spawn(move || {
            let _ = std::io::copy(&mut up2, &mut down2);
            let _ = down2.shutdown(std::net::Shutdown::Both);
        });
        let _ = std::io::copy(&mut stream, &mut up);
        let _ = up.shutdown(std::net::Shutdown::Both);
        let _ = t.join();
        return;
    }
    let esc = target.replace('&', "&amp;").replace('<', "&lt;");
    let body = format!(
        "<!doctype html><html><head><meta charset=utf-8><title>via proxy {port} {esc}</title><style>body{{font:16px system-ui;margin:24px}}\
         .big{{font-size:28px;font-weight:600;color:#06c}}</style></head><body><p class=big>Served by the example's test proxy</p>\
         <p>port {port}, authorized={authorized}, URL {esc}</p></body></html>"
    );
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

/// Copy a folder tree (the test extension into the scenario's out folder,
/// so a run can change its files).
pub fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ test media

/// A mono 16-bit WAV with a sine tone (`level` 0 is silence).
fn write_wav(path: &Path, freq: f32, secs: f32, level: f32) -> std::io::Result<()> {
    let rate = 48_000u32;
    let n = (rate as f32 * secs) as u32;
    let mut data = Vec::with_capacity(n as usize * 2);
    for i in 0..n {
        let v = (i as f32 / rate as f32 * freq * std::f32::consts::TAU).sin() * level;
        data.extend_from_slice(&((v * i16::MAX as f32) as i16).to_le_bytes());
    }
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    std::fs::write(path, out)
}

/// A PNG of four coloured quarters with a white diagonal, or one colour.
#[cfg(windows)]
fn write_png(path: &Path, w: u32, h: u32, solid: Option<[u8; 3]>) -> Result<(), String> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let c = match solid {
                Some(c) => c,
                None if (x as i64 - (y * w / h) as i64).abs() < 4 => [255, 255, 255],
                None => match (x < w / 2, y < h / 2) {
                    (true, true) => [230, 60, 60],
                    (false, true) => [60, 180, 75],
                    (true, false) => [40, 110, 230],
                    (false, false) => [245, 200, 40],
                },
            };
            rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    win::save_png(path, w, h, &rgba)
}

/// A one-page PDF with a line of text; `open_action` is PDF action
/// dictionary text to run when it opens.
fn write_pdf(path: &Path, text: &str, open_action: Option<&str>) -> std::io::Result<()> {
    let stream = format!("BT /F1 32 Tf 72 700 Td ({text}) Tj ET");
    let catalog = match open_action {
        Some(action) => format!("<< /Type /Catalog /Pages 2 0 R /OpenAction {action} >>"),
        None => "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
    };
    let objects = [
        catalog,
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes(),
    );
    std::fs::write(path, out)
}

fn ffmpeg(args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(args)
        .output()
        .map_err(|e| format!("ffmpeg did not start: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// Fill `folder` with test media and a few files that must never open, and
/// put one PNG in `outside` (next to it, for path traversal tries). WAV, PNG
/// and PDF are made here; the rest with ffmpeg when it is on PATH. Returns a
/// log line per file.
#[cfg(windows)]
pub fn make_media(folder: &Path, outside: &Path, port: u16) -> Vec<String> {
    let _ = std::fs::remove_dir_all(folder);
    let _ = std::fs::remove_dir_all(outside);
    let _ = std::fs::create_dir_all(folder);
    let _ = std::fs::create_dir_all(outside);
    let mut log = Vec::new();
    let mut note = |name: &str, result: Result<(), String>| {
        log.push(match result {
            Ok(()) => format!("made {name}"),
            Err(e) => format!("could not make {name}: {e}"),
        })
    };
    let f = |name: &str| folder.join(name).display().to_string();
    note("tone.wav", write_wav(&folder.join("tone.wav"), 440.0, 4.0, 0.1).map_err(|e| e.to_string()));
    note("silence.wav", write_wav(&folder.join("silence.wav"), 440.0, 4.0, 0.0).map_err(|e| e.to_string()));
    note("still.png", write_png(&folder.join("still.png"), 640, 360, None));
    note("outside.png", write_png(&outside.join("outside.png"), 64, 64, Some([255, 0, 0])));
    note("doc.pdf", write_pdf(&folder.join("doc.pdf"), "Local PDF test", None).map_err(|e| e.to_string()));
    let leak = format!("http://127.0.0.1:{port}/leak?pdf");
    let hostile = format!(
        "<< /S /JavaScript /JS (app.launchURL\\(\"{leak}-launch\", true\\); this.submitForm\\(\"{leak}-submit\"\\);) \
         /Next << /S /URI /URI ({leak}-uri) >> >>"
    );
    note("hostile.pdf", write_pdf(&folder.join("hostile.pdf"), "Hostile PDF test", Some(&hostile)).map_err(|e| e.to_string()));
    // Files that must never open in a locked view.
    let script = format!("fetch('http://127.0.0.1:{port}/leak?from-file')");
    let _ = std::fs::write(folder.join("page.html"), format!("<!doctype html><title>page</title><script>{script}</script>"));
    let _ = std::fs::write(
        folder.join("pic.svg"),
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><script>{script}</script></svg>"),
    );
    let _ = std::fs::write(folder.join("notes.txt"), "PRIVATE NOTES");
    match std::process::Command::new("ffmpeg").arg("-version").output() {
        Ok(_) => {
            let video = ["-f", "lavfi", "-i", "testsrc=size=640x360:rate=30", "-f", "lavfi", "-i", "sine=frequency=660:sample_rate=48000", "-t", "6"];
            let h264 = ["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "96k", "-shortest"];
            let vp9 = ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "600k", "-c:a", "libopus", "-shortest"];
            for (name, codec) in
                [("clip.mp4", &h264), ("clip.m4v", &h264), ("clip.mov", &h264), ("clip.mkv", &h264), ("clip.webm", &vp9), ("clip-vp9.mkv", &vp9)]
            {
                let mut args: Vec<&str> = video.to_vec();
                args.extend_from_slice(codec);
                let path = f(name);
                if name.ends_with(".mp4") {
                    args.extend_from_slice(&["-movflags", "+faststart"]);
                }
                args.push(&path);
                note(name, ffmpeg(&args));
            }
            let tone = ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=4"];
            for (name, codec) in [
                ("tone.mp3", vec!["-c:a", "libmp3lame"]),
                ("tone.m4a", vec!["-c:a", "aac"]),
                ("tone.aac", vec!["-c:a", "aac", "-f", "adts"]),
                ("tone.flac", vec!["-c:a", "flac"]),
                ("tone.ogg", vec!["-c:a", "libvorbis"]),
                ("tone.opus", vec!["-c:a", "libopus"]),
            ] {
                let mut args: Vec<&str> = tone.to_vec();
                args.extend(codec);
                let path = f(name);
                args.push(&path);
                note(name, ffmpeg(&args));
            }
            let still = ["-f", "lavfi", "-i", "testsrc=size=640x360:rate=1", "-frames:v", "1"];
            for (name, codec) in [
                ("still.jpg", vec![]),
                ("still.webp", vec!["-c:v", "libwebp"]),
                ("still.bmp", vec![]),
                ("still.avif", vec!["-c:v", "libaom-av1", "-still-picture", "1", "-cpu-used", "8"]),
            ] {
                let mut args: Vec<&str> = still.to_vec();
                args.extend(codec);
                let path = f(name);
                args.push(&path);
                note(name, ffmpeg(&args));
            }
            let gif = f("anim.gif");
            note("anim.gif", ffmpeg(&["-f", "lavfi", "-i", "testsrc=size=320x180:rate=10", "-t", "2", &gif]));
            note(
                "テスト 動画 #1 100%.mp4",
                std::fs::copy(folder.join("clip.mp4"), folder.join("テスト 動画 #1 100%.mp4")).map(|_| ()).map_err(|e| e.to_string()),
            );
        }
        Err(e) => note("ffmpeg", Err(format!("not on PATH ({e}): only WAV, PNG and PDF made"))),
    }
    log
}

/// One query parameter, `+` and `%XX` decoded.
fn param(query: &str, key: &str) -> String {
    let raw = query.split('&').find_map(|kv| kv.strip_prefix(key).and_then(|r| r.strip_prefix('='))).unwrap_or("");
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn serve(mut stream: TcpStream) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let (mut cookie, mut lang) = (String::new(), String::new());
    // Request headers that mark a browser's preflight or a WebSocket.
    let mut marks = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("cookie:") {
            cookie = line[7..].trim().to_string();
        } else if lower.starts_with("accept-language:") {
            lang = line[16..].trim().to_string();
        } else if lower.starts_with("access-control-request-") || lower.starts_with("upgrade:") {
            marks.push(lower.trim().to_string());
        }
    }
    let target = first.split_whitespace().nth(1).unwrap_or("/").to_string();
    let method = first.split_whitespace().next().unwrap_or("?");
    if let Ok(mut hits) = HITS.lock() {
        // The target first, so callers can filter by path.
        let marks = if marks.is_empty() { String::new() } else { format!(" {}", marks.join(", ")) };
        hits.push(format!("{target} [{method}{marks}]"));
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let html = |title: &str, body: &str| {
        format!(
            "<!doctype html><html><head><meta charset=utf-8><title>{title}</title><style>\
             body{{font:16px system-ui,sans-serif;margin:24px;background:#fff;color:#111}}\
             @media (prefers-color-scheme: dark){{body{{background:#15151a;color:#eee}}}}\
             .big{{font-size:28px;font-weight:600}}</style></head><body>{body}</body></html>"
        )
    };
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut extra = String::new();
    let mut ctype = "text/html; charset=utf-8";
    let body = match path {
        "/select" => html(
            "Clip test",
            "<h1>Clip test</h1><p id=t>Clip sample: the quick brown fox. 日本語の選択テキスト。</p>\
             <script>const r=document.createRange();r.selectNodeContents(document.getElementById('t'));\
             const s=getSelection();s.removeAllRanges();s.addRange(r);</script>",
        ),
        "/set" => {
            let v: String = query.strip_prefix("v=").unwrap_or("x").chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            extra = format!("Set-Cookie: wp_test={v}; Path=/; Max-Age=3600\r\n");
            html(&format!("set {v}"), &format!("<p class=big>Cookie set: wp_test={v}</p>"))
        }
        "/show" => {
            let shown = if cookie.is_empty() { "(none)".to_string() } else { esc(&cookie) };
            html(&format!("cookie: {shown}"), &format!("<p>This profile sends:</p><p class=big>{shown}</p>"))
        }
        "/popup" => html("popup test", "<p>Opening a pop-up without a click…</p><script>window.open('https://example.com/','_blank')</script>"),
        "/scheme" => html("scheme test", "<p>Trying mailto:…</p><script>location.href='mailto:someone@example.com'</script>"),
        "/file.txt" => {
            extra = "Content-Disposition: attachment; filename=\"report.txt\"\r\n".into();
            ctype = "text/plain";
            "hello from the test server\n".to_string()
        }
        "/perm" => html(
            "permission test",
            "<p id=o>asking…</p><script>const o=document.getElementById('o');\
             navigator.geolocation.getCurrentPosition(()=>{o.textContent+=' geolocation: allowed';},\
             e=>{o.textContent+=' geolocation: denied ('+e.code+')';document.title='geo '+e.code;});\
             Notification.requestPermission().then(p=>{o.textContent+=' notifications: '+p;});</script>",
        ),
        "/ipc" => html(
            "ipc probe",
            "<p id=o></p><script>let r='window.ipc='+typeof window.ipc+' chrome.webview='+typeof (window.chrome&&window.chrome.webview);\
             try{window.ipc.postMessage('probe');r+=' postMessage=no error';}catch(e){r+=' postMessage threw: '+e.name;}\
             document.getElementById('o').textContent=r;document.title=r;</script>",
        ),
        "/settings" => html(
            "settings test",
            &format!(
                "<p class=big>Settings test</p><p>Accept-Language (server saw): <b>{}</b></p><p id=o></p>\
                 <script>function show(){{document.getElementById('o').innerHTML='prefers dark: <b>'+matchMedia('(prefers-color-scheme: dark)').matches\
                 +'</b><br>navigator.languages: <b>'+navigator.languages.join(', ')+'</b><br>devicePixelRatio: <b>'+devicePixelRatio+'</b>';\
                 document.title='dark='+matchMedia('(prefers-color-scheme: dark)').matches+' dpr='+devicePixelRatio;}}\
                 show();addEventListener('resize',show);</script>",
                esc(&lang)
            ),
        ),
        "/start" => html("start", "<p class=big>A plain first page.</p>"),
        // The extension test page: one image, script and fetch the test
        // extension's rule blocks, one image it does not.
        "/ext-page" => {
            extra = "Set-Cookie: wp_page=1; Path=/; Max-Age=3600\r\n".into();
            html(
                "ext page",
                "<p class=big>Extension test page</p><p id=o>loading…</p>\
                 <script>const out={};const show=()=>{document.title='ext page '+Object.entries(out).map(([k,v])=>k+'='+v).join(' ');\
                 document.getElementById('o').textContent=document.title;};\
                 for(const [k,src] of [['blocked_img','/ext-blocked.svg'],['allowed_img','/ext-allowed.svg']]){const i=new Image();\
                 i.onload=()=>{out[k]='loaded';show();};i.onerror=()=>{out[k]='error';show();};i.src=src+'?'+Date.now();document.body.appendChild(i);}\
                 fetch('/ext-blocked-fetch?'+Date.now()).then(r=>{out.blocked_fetch='status '+r.status;show();},e=>{out.blocked_fetch=e.name;show();});\
                 const s=document.createElement('script');s.src='/ext-blocked.js?'+Date.now();s.onload=()=>{out.blocked_script='loaded';show();};\
                 s.onerror=()=>{out.blocked_script='error';show();};document.head.appendChild(s);</script>",
            )
        }
        "/ext-blocked.svg" | "/ext-allowed.svg" => {
            ctype = "image/svg+xml";
            "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'><rect width='40' height='40' fill='#3a3'/></svg>".to_string()
        }
        "/ext-blocked.js" => {
            ctype = "text/javascript";
            "window.__blockedScriptRan = true;".to_string()
        }
        "/ext-blocked-fetch" => {
            ctype = "text/plain";
            "fetched".to_string()
        }
        // A target for a test extension's redirect rule.
        "/redirect-me" => html("not redirected", "<p class=big>Not redirected.</p>"),
        "/update.xml" => {
            ctype = "text/xml";
            "<?xml version='1.0'?><gupdate xmlns='http://www.google.com/update2/response' protocol='2.0'></gupdate>".to_string()
        }
        // Well-known ad and tracker scripts, for an ad blocker. The page
        // reports which loaded and whether the ad box is hidden.
        "/ads" => html(
            "ads test",
            "<p class=big>Ad and tracker test</p>\
             <div class=adsbygoogle id=ad-banner style='display:block;width:320px;height:60px;background:#fc0;color:#000'>AD BANNER (class adsbygoogle)</div>\
             <p id=o>loading…</p><script>const out={};const show=()=>{document.title='ads '+Object.entries(out).map(([k,v])=>k+'='+v).join(' ');\
             document.getElementById('o').textContent=document.title;document.documentElement.dataset.ads=JSON.stringify(out);};\
             for(const [k,src] of [['adsbygoogle','https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js'],\
             ['analytics','https://www.google-analytics.com/analytics.js'],['ad_status','https://static.doubleclick.net/instream/ad_status.js'],\
             ['hotjar','https://static.hotjar.com/c/hotjar-1.js'],['taboola','https://cdn.taboola.com/libtrc/x/loader.js']]){\
             const s=document.createElement('script');s.src=src;s.onload=()=>{out[k]='loaded';show();};s.onerror=()=>{out[k]='error';show();};document.head.appendChild(s);}\
             fetch('https://example.com/',{mode:'no-cors'}).then(()=>{out.control='loaded';show();},e=>{out.control=e.name;show();});\
             setTimeout(()=>{out.banner=getComputedStyle(document.getElementById('ad-banner')).display;show();},2500);</script>",
        ),
        // A normal page whose service worker tries the virtual host of a
        // locked view (WebView2 merges the mappings of all views for
        // service workers).
        "/sw-probe" => html(
            "sw probe",
            "<script>const h=new URLSearchParams(location.search).get('host');\
             navigator.serviceWorker.addEventListener('message',e=>{document.title='sw '+e.data;});\
             navigator.serviceWorker.register('/sw-probe.js').then(()=>navigator.serviceWorker.ready)\
             .then(r=>r.active.postMessage(h),e=>{document.title='sw register failed '+e.name;});</script>",
        ),
        "/sw-probe.js" => {
            ctype = "text/javascript";
            "self.addEventListener('install',e=>self.skipWaiting());\
             self.addEventListener('activate',e=>e.waitUntil(self.clients.claim()));\
             self.addEventListener('message',e=>{const h=e.data;const out=[];Promise.all([\
             fetch('https://'+h+'/still.png').then(r=>out.push('cors='+r.status),x=>out.push('cors='+x.name)),\
             fetch('https://'+h+'/still.png',{mode:'no-cors'}).then(r=>out.push('nocors='+r.type),x=>out.push('nocors='+x.name)),\
             fetch('https://'+h+'/notes.txt',{mode:'no-cors'}).then(r=>out.push('notes='+r.type),x=>out.push('notes='+x.name))\
             ]).then(()=>e.source.postMessage(out.join(' ')));});"
                .to_string()
        }
        // A request that must never arrive from a locked view.
        "/leak" => {
            extra = "Access-Control-Allow-Origin: *
".into();
            ctype = "text/plain";
            "leaked".to_string()
        }
        // A normal page that tries to read a locked view's virtual host.
        "/probe-local" => html(
            "probe",
            "<p id=o></p><script>const h=new URLSearchParams(location.search).get('host');const out=[];             const show=()=>{document.title='probe '+out.join(' ');document.getElementById('o').textContent=document.title;};             const i=new Image();i.onload=()=>{out.push('img=loaded');show();};i.onerror=()=>{out.push('img=error');show();};             i.src='https://'+h+'/still.png';document.body.appendChild(i);             fetch('https://'+h+'/still.png').then(r=>{out.push('fetch='+r.status);show();},e=>{out.push('fetch='+e.name);show();});             fetch('https://'+h+'/still.png',{mode:'no-cors'}).then(r=>{out.push('nocors='+r.type);show();},e=>{out.push('nocors='+e.name);show();});</script>",
        ),
        "/color" => {
            let bg: String = param(query, "bg").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '#').collect();
            format!(
                "<!doctype html><html><head><meta charset=utf-8><title>color</title></head>\
                 <body style=\"margin:0;background:{bg}\"></body></html>"
            )
        }
        // A file download: ?name=<file name>&body=<text>.
        "/dl" => {
            let name: String =
                param(query, "name").chars().filter(|c| c.is_ascii_alphanumeric() || " ._-()".contains(*c)).collect();
            extra = format!("Content-Disposition: attachment; filename=\"{name}\"\r\n");
            ctype = "application/octet-stream";
            param(query, "body")
        }
        // A download whose connection drops after 10 of 100000 bytes.
        "/dl-cut" => {
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 100000\r\n\
                 Content-Disposition: attachment; filename=\"cut.bin\"\r\nConnection: close\r\n\r\n0123456789"
            );
            let _ = stream.flush();
            std::thread::sleep(std::time::Duration::from_millis(400));
            let _ = stream.shutdown(std::net::Shutdown::Both);
            return;
        }
        // The page itself moves to ?to= after 50 ms (no click).
        "/js" => {
            let to = serde_json::to_string(&param(query, "to")).unwrap_or_default().replace("</", "<\\/");
            html("js nav", &format!("<p>Moving by script…</p><script>setTimeout(()=>{{location.href={to}}},50)</script>"))
        }
        "/blankpopup" => html(
            "blank popup test",
            "<p>window.open() without an address…</p><script>setTimeout(()=>{const w=window.open();\
             document.body.insertAdjacentHTML('beforeend','<p>window.open returned '+(w===null?'null':'a window')+'</p>');},100)</script>",
        ),
        "/popstorm" => html(
            "pop-up storm",
            "<p>300 pop-ups without a click.</p><script>for(let i=0;i<300;i++){window.open('https://example.com/?'+i,'_blank');}\
             document.title='storm done';</script>",
        ),
        "/close" => html(
            "close me",
            "<p>This page calls window.close() by itself.</p>\
             <script>setTimeout(()=>{window.close();document.title='close called';},100)</script>",
        ),
        // The zoom a page sees while its script first runs, then after load.
        "/zoom" => html(
            "zoom",
            "<p id=o></p><script>const seen=['parse dpr='+devicePixelRatio];\
             const show=()=>{document.title=seen.join(' ');document.getElementById('o').textContent=document.title;};show();\
             addEventListener('load',()=>{seen.push('load dpr='+devicePixelRatio);show();});\
             addEventListener('resize',()=>{seen.push('resize dpr='+devicePixelRatio);show();});</script>",
        ),
        _ => {
            let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return;
        }
    };
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{extra}Connection: close\r\n\r\n{body}",
        body.len()
    );
}
