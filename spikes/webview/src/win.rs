//! Win32 helpers: window geometry, regions, window capture, process stats, focus state.

use std::{collections::HashMap, ffi::c_void, path::Path};

use windows::Win32::{
    Foundation::{CloseHandle, FILETIME, HGLOBAL, HWND, POINT, RECT},
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, ClientToScreen, CombineRgn,
        CreateCompatibleDC, CreateDIBSection, CreateRectRgn, CreateRoundRectRgn, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, GetDC, HBITMAP, HDC, HRGN, RGN_DIFF, ReleaseDC, SRCCOPY,
        ScreenToClient, SelectObject, SetWindowRgn,
    },
    Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow},
    System::{
        Com::{IStream, StructuredStorage::GetHGlobalFromStream},
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
        Threading::{
            GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, GetProcessTimes,
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::WindowsAndMessaging::{
        GUITHREADINFO, GetClassNameW, GetClientRect, GetForegroundWindow, GetGUIThreadInfo,
        GetWindowRect, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST,
        PW_RENDERFULLCONTENT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    },
};

pub fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

/// The child HWND wry creates for one WebView (the parent of the WebView2 controller).
pub fn webview_host(webview: &wry::WebView) -> isize {
    use wry::WebViewExtWindows as _;
    let mut h = HWND::default();
    let _ = unsafe { webview.controller().ParentWindow(&mut h) };
    h.0 as isize
}

/// A child window's rect in its parent's client coordinates, in device pixels.
pub fn child_rect(child: isize, parent: isize) -> [i32; 4] {
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd(child), &mut r).is_err() {
            return [0; 4];
        }
        let mut a = POINT { x: r.left, y: r.top };
        let mut b = POINT { x: r.right, y: r.bottom };
        let _ = ScreenToClient(hwnd(parent), &mut a);
        let _ = ScreenToClient(hwnd(parent), &mut b);
        [a.x, a.y, b.x, b.y]
    }
}

/// Client-area origin of a top-level window in screen device pixels.
pub fn client_origin(top: isize) -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe {
        let _ = ClientToScreen(hwnd(top), &mut p);
    }
    (p.x, p.y)
}

/// Clip the WebView host window: optional rounded corners, minus holes (host-local device px).
pub fn set_region(host: isize, w: i32, h: i32, radius: i32, holes: &[[i32; 4]]) -> bool {
    unsafe {
        let rgn: HRGN = if radius > 0 {
            CreateRoundRectRgn(0, 0, w + 1, h + 1, radius * 2, radius * 2)
        } else {
            CreateRectRgn(0, 0, w, h)
        };
        for [l, t, r, b] in holes {
            let hole = CreateRectRgn(*l, *t, *r, *b);
            CombineRgn(Some(rgn), Some(rgn), Some(hole), RGN_DIFF);
            let _ = DeleteObject(hole.into());
        }
        // On success the system owns the region.
        SetWindowRgn(hwnd(host), Some(rgn), true) != 0
    }
}

pub fn clear_region(host: isize) {
    unsafe {
        SetWindowRgn(hwnd(host), None, true);
    }
}

pub fn set_topmost(top: isize, on: bool) {
    unsafe {
        let _ = SetWindowPos(
            hwnd(top),
            Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// A captured BGRA image (top-down rows).
pub struct Shot {
    pub w: i32,
    pub h: i32,
    pub bgra: Vec<u8>,
}

impl Shot {
    pub fn px(&self, x: i32, y: i32) -> (u8, u8, u8) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return (0, 0, 0);
        }
        let i = ((y * self.w + x) * 4) as usize;
        (self.bgra[i + 2], self.bgra[i + 1], self.bgra[i])
    }

    pub fn save_png(&self, path: &Path) {
        self.save_crop(path, [0, 0, self.w, self.h], 1);
    }

    /// Save a sub-rectangle, scaled up by an integer factor (nearest neighbour).
    pub fn save_crop(&self, path: &Path, rect: [i32; 4], zoom: u32) {
        let [l, t, r, b] = [
            rect[0].clamp(0, self.w),
            rect[1].clamp(0, self.h),
            rect[2].clamp(0, self.w),
            rect[3].clamp(0, self.h),
        ];
        let (cw, ch) = ((r - l) as u32, (b - t) as u32);
        if cw == 0 || ch == 0 {
            return;
        }
        let (ow, oh) = (cw * zoom, ch * zoom);
        let mut rgba = Vec::with_capacity((ow * oh * 4) as usize);
        for oy in 0..oh {
            for ox in 0..ow {
                let (r_, g, b_) = self.px(l + (ox / zoom) as i32, t + (oy / zoom) as i32);
                rgba.extend_from_slice(&[r_, g, b_, 255]);
            }
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(file) = std::fs::File::create(path) else { return };
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), ow, oh);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = enc.write_header() {
            let _ = w.write_image_data(&rgba);
        }
    }
}

unsafe fn dib(w: i32, h: i32) -> (HDC, HBITMAP, *mut c_void) {
    unsafe {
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
        let bmp = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .unwrap_or_default();
        SelectObject(mem, bmp.into());
        (mem, bmp, bits)
    }
}

unsafe fn finish(mem: HDC, bmp: HBITMAP, bits: *mut c_void, w: i32, h: i32) -> Shot {
    unsafe {
        let len = (w * h * 4) as usize;
        let bgra = if bits.is_null() {
            vec![0; len]
        } else {
            std::slice::from_raw_parts(bits as *const u8, len).to_vec()
        };
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        Shot { w, h, bgra }
    }
}

/// Capture a window's client area through DWM (PW_RENDERFULLCONTENT); works while occluded.
pub fn print_window(top: isize) -> Option<Shot> {
    unsafe {
        let mut rc = RECT::default();
        GetClientRect(hwnd(top), &mut rc).ok()?;
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        if w <= 0 || h <= 0 {
            return None;
        }
        let (mem, bmp, bits) = dib(w, h);
        let ok = PrintWindow(hwnd(top), mem, PRINT_WINDOW_FLAGS(1 | PW_RENDERFULLCONTENT));
        let shot = finish(mem, bmp, bits, w, h);
        ok.as_bool().then_some(shot)
    }
}

/// Capture what is on screen over a window's client area (includes other windows above it).
pub fn screen_capture(top: isize) -> Option<Shot> {
    unsafe {
        let mut rc = RECT::default();
        GetClientRect(hwnd(top), &mut rc).ok()?;
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);
        let (x, y) = client_origin(top);
        let (mem, bmp, bits) = dib(w, h);
        let screen = GetDC(None);
        let res = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY | CAPTUREBLT);
        ReleaseDC(None, screen);
        let shot = finish(mem, bmp, bits, w, h);
        res.ok().map(|_| shot)
    }
}

/// Process creation time in epoch milliseconds.
pub fn process_created_epoch_ms() -> f64 {
    unsafe {
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        if GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).is_err() {
            return 0.0;
        }
        let t = ((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64;
        t as f64 / 10_000.0 - 11_644_473_600_000.0
    }
}

pub struct ProcStat {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub ws_mb: f64,
    pub private_mb: f64,
}

/// This process and all its descendants (WebView2 browser, renderers, GPU, utility).
pub fn process_tree() -> Vec<ProcStat> {
    let me = unsafe { GetCurrentProcessId() };
    let mut all: HashMap<u32, (u32, String)> = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return vec![] };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                all.insert(
                    e.th32ProcessID,
                    (e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n])),
                );
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    let mut set = vec![me];
    let mut i = 0;
    while i < set.len() {
        let parent = set[i];
        for (pid, (ppid, _)) in &all {
            if *ppid == parent && *pid != parent && !set.contains(pid) {
                set.push(*pid);
            }
        }
        i += 1;
    }
    set.into_iter()
        .map(|pid| {
            let (ppid, name) = all.get(&pid).cloned().unwrap_or((0, "?".into()));
            let (ws, private) = unsafe {
                match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    Ok(h) => {
                        let mut m = PROCESS_MEMORY_COUNTERS_EX {
                            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                            ..Default::default()
                        };
                        let ok = GetProcessMemoryInfo(
                            h,
                            &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
                            m.cb,
                        )
                        .is_ok();
                        let _ = CloseHandle(h);
                        if ok {
                            (m.WorkingSetSize as f64, m.PrivateUsage as f64)
                        } else {
                            (0.0, 0.0)
                        }
                    }
                    Err(_) => (0.0, 0.0),
                }
            };
            ProcStat {
                pid,
                ppid,
                name,
                ws_mb: ws / 1048576.0,
                private_mb: private / 1048576.0,
            }
        })
        .collect()
}

pub fn log_process_tree(label: &str) {
    let procs = process_tree();
    let ws: f64 = procs.iter().map(|p| p.ws_mb).sum();
    let pv: f64 = procs.iter().map(|p| p.private_mb).sum();
    let is_wv = |p: &ProcStat| p.name.eq_ignore_ascii_case("msedgewebview2.exe");
    let wv = procs.iter().filter(|p| is_wv(p)).count();
    let me = unsafe { GetCurrentProcessId() };
    let browsers = procs.iter().filter(|p| p.ppid == me && is_wv(p)).count();
    let own = procs.iter().find(|p| p.pid == me);
    crate::slog!(
        "procs label={label} count={} webview2_procs={wv} webview2_browser_procs={browsers} sum_ws_mb={ws:.1} sum_private_mb={pv:.1} app_ws_mb={:.1} app_private_mb={:.1}",
        procs.len(),
        own.map(|p| p.ws_mb).unwrap_or(0.0),
        own.map(|p| p.private_mb).unwrap_or(0.0),
    );
    for p in &procs {
        crate::slog!(
            "proc label={label} pid={} ppid={} name={} ws_mb={:.1} private_mb={:.1}",
            p.pid,
            p.ppid,
            p.name,
            p.ws_mb,
            p.private_mb
        );
    }
}

fn class_name(h: HWND) -> String {
    if h.0.is_null() {
        return "-".into();
    }
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn owner_pid(h: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// Where keyboard focus is for this thread's input queue and for the foreground window.
pub fn focus_state() -> String {
    unsafe {
        let me = GetCurrentProcessId();
        let mut gti = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let ours = if GetGUIThreadInfo(GetCurrentThreadId(), &mut gti).is_ok() {
            format!(
                "thread_focus={:?}/{}(pid {}) thread_active={:?}/{}",
                gti.hwndFocus.0,
                class_name(gti.hwndFocus),
                owner_pid(gti.hwndFocus),
                gti.hwndActive.0,
                class_name(gti.hwndActive)
            )
        } else {
            "thread_focus=?".into()
        };
        let fg = GetForegroundWindow();
        format!(
            "my_pid={me} {ours} foreground={:?}/{}(pid {})",
            fg.0,
            class_name(fg),
            owner_pid(fg)
        )
    }
}

/// Read all bytes of an HGLOBAL-backed stream.
pub fn read_stream(stream: &IStream) -> Result<Vec<u8>, String> {
    unsafe {
        let hg: HGLOBAL = GetHGlobalFromStream(stream).map_err(|e| e.to_string())?;
        let size = GlobalSize(hg);
        let p = GlobalLock(hg);
        if p.is_null() {
            return Err("GlobalLock failed".into());
        }
        let bytes = std::slice::from_raw_parts(p as *const u8, size).to_vec();
        let _ = GlobalUnlock(hg);
        Ok(bytes)
    }
}

pub fn is_minimized(top: isize) -> bool {
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(hwnd(top)).as_bool() }
}
