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
pub use win::{WryWindow, is_minimized, wry_windows};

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

/// Serve the test pages on 127.0.0.1; returns the port.
pub fn start_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the test server");
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || serve(stream));
        }
    });
    port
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
        }
    }
    let target = first.split_whitespace().nth(1).unwrap_or("/").to_string();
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
