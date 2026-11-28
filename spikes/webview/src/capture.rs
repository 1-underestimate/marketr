//! Capture thread: grabs the spike window (PrintWindow or screen), checks probe panes, saves PNGs.
//!
//! A probe page paints a 4px magenta border at its own viewport edges on a dark-blue body; the
//! spike paints a 2px green frame right outside the web area and sets the WebView2 background
//! to yellow. Scanning one row and one column through each probe tells where GPUI drew the pane
//! (green), where the page thinks its viewport is (magenta) and whether stale host area shows
//! (yellow / white).

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};

use crate::{slog, win};

#[derive(Clone, Debug)]
pub struct Probe {
    pub name: String,
    /// Expected web area in client device pixels: left, top, right, bottom (exclusive).
    pub rect: [i32; 4],
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Print,
    Screen,
}

pub enum Req {
    Shot {
        label: String,
        mode: Mode,
        path: Option<PathBuf>,
        crops: Vec<(PathBuf, [i32; 4], u32)>,
    },
    Burst {
        label: String,
        ms: u64,
        save_dir: Option<PathBuf>,
        save_max: usize,
        /// Capture the screen (BitBlt) instead of PrintWindow; the window must be on top.
        screen: bool,
    },
}

#[derive(Clone)]
pub struct Capture {
    tx: Sender<Req>,
    pub probes: Arc<Mutex<Vec<Probe>>>,
}

impl Capture {
    pub fn start(top: isize) -> Self {
        let (tx, rx) = channel();
        let probes = Arc::new(Mutex::new(Vec::new()));
        let p = probes.clone();
        std::thread::spawn(move || run(top, rx, p));
        Self { tx, probes }
    }

    pub fn send(&self, req: Req) {
        let _ = self.tx.send(req);
    }

    pub fn shot(&self, label: &str, mode: Mode, path: Option<PathBuf>) {
        self.send(Req::Shot { label: label.into(), mode, path, crops: vec![] });
    }
}

fn run(top: isize, rx: Receiver<Req>, probes: Arc<Mutex<Vec<Probe>>>) {
    while let Ok(req) = rx.recv() {
        match req {
            Req::Shot { label, mode, path, crops } => {
                let t0 = Instant::now();
                let shot = match mode {
                    Mode::Print => win::print_window(top),
                    Mode::Screen => win::screen_capture(top),
                };
                let took = t0.elapsed().as_secs_f64() * 1000.0;
                let Some(shot) = shot else {
                    slog!("capture label={label} mode={mode:?} FAILED");
                    continue;
                };
                slog!("capture label={label} mode={mode:?} {}x{} took_ms={took:.1}", shot.w, shot.h);
                let list = probes.lock().unwrap().clone();
                for p in &list {
                    slog!("probe label={label} t=+0 {}", analyze(&shot, p));
                }
                if let Some(path) = path {
                    shot.save_png(&path);
                    slog!("saved {}", path.display());
                }
                for (path, rect, zoom) in crops {
                    shot.save_crop(&path, rect, zoom);
                    slog!("saved crop {} rect={rect:?} zoom={zoom}", path.display());
                }
            }
            Req::Burst { label, ms, save_dir, save_max, screen } => {
                let t0 = Instant::now();
                let mut n = 0usize;
                let mut ok_frames = 0usize;
                let mut bad_frames = 0usize;
                use std::collections::HashMap;
                let initial: HashMap<String, [i32; 4]> =
                    probes.lock().unwrap().iter().map(|p| (p.name.clone(), p.rect)).collect();
                let mut changed: HashMap<String, f64> = HashMap::new();
                let mut first_ok: HashMap<String, f64> = HashMap::new();
                let mut bad_after: HashMap<String, usize> = HashMap::new();
                let mut worst: HashMap<String, i32> = HashMap::new();
                while t0.elapsed() < Duration::from_millis(ms) {
                    // Rects as GPUI laid them out just before this capture.
                    let list = probes.lock().unwrap().clone();
                    let ts = t0.elapsed().as_secs_f64() * 1000.0;
                    let shot = if screen { win::screen_capture(top) } else { win::print_window(top) };
                    let Some(shot) = shot else { break };
                    let te = t0.elapsed().as_secs_f64() * 1000.0;
                    let mut all_ok = true;
                    for p in &list {
                        let (a, off) = analyze_off(&shot, p);
                        let good = a.contains("ok=true");
                        all_ok &= good;
                        if initial.get(&p.name) != Some(&p.rect) {
                            changed.entry(p.name.clone()).or_insert(ts);
                        }
                        if changed.contains_key(&p.name) {
                            let e = worst.entry(p.name.clone()).or_default();
                            *e = (*e).max(off);
                            if good {
                                first_ok.entry(p.name.clone()).or_insert(ts);
                            } else if first_ok.contains_key(&p.name) {
                                *bad_after.entry(p.name.clone()).or_default() += 1;
                            }
                        }
                        slog!("probe label={label} frame={n} t=+{ts:.1}..{te:.1} off_px={off} {a}");
                    }
                    if all_ok { ok_frames += 1 } else { bad_frames += 1 }
                    if let Some(dir) = &save_dir {
                        if n < save_max {
                            shot.save_png(&dir.join(format!("{label}-{n:02}.png")));
                        }
                    }
                    n += 1;
                }
                slog!(
                    "burst label={label} frames={n} ok_frames={ok_frames} bad_frames={bad_frames} rect_changed_ms={changed:?} first_ok_ms={first_ok:?} bad_after_first_ok={bad_after:?} worst_off_px={worst:?}"
                );
            }
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum C {
    Magenta,
    Green,
    Yellow,
    White,
    Page,
    Other,
}

fn classify((r, g, b): (u8, u8, u8)) -> C {
    let near = |v: u8, t: i32| (v as i32 - t).abs() < 22;
    if r > 200 && g < 80 && b > 200 {
        C::Magenta
    } else if r < 60 && g > 160 && b < 130 {
        C::Green
    } else if r > 220 && g > 220 && b < 80 {
        C::Yellow
    } else if r > 235 && g > 235 && b > 235 {
        C::White
    } else if near(r, 0x20) && near(g, 0x40) && near(b, 0x60) {
        C::Page
    } else {
        C::Other
    }
}

/// Runs of one class along a line, as (start, end-exclusive) offsets from `origin`.
fn runs(samples: &[C], want: C, origin: i32, first: i32) -> Vec<(i32, i32)> {
    let mut out = vec![];
    let mut start: Option<usize> = None;
    for (i, c) in samples.iter().enumerate() {
        match (start, *c == want) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                out.push((first + s as i32 - origin, first + i as i32 - origin));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((first + s as i32 - origin, first + samples.len() as i32 - origin));
    }
    out
}

fn analyze(shot: &win::Shot, p: &Probe) -> String {
    analyze_off(shot, p).0
}

/// Check one probe: page border (magenta) should sit exactly on the expected web rect.
/// Also returns the worst edge offset in px (99 when an edge's border is missing).
fn analyze_off(shot: &win::Shot, p: &Probe) -> (String, i32) {
    let [l, t, r, b] = p.rect;
    if r <= l || b <= t {
        return (format!("probe={} empty", p.name), 0);
    }
    let (my, mx) = ((t + b) / 2, (l + r) / 2);
    let (x0, x1) = ((l - 24).max(0), (r + 24).min(shot.w));
    let (y0, y1) = ((t - 24).max(0), (b + 24).min(shot.h));
    let row: Vec<C> = (x0..x1).map(|x| classify(shot.px(x, my))).collect();
    let col: Vec<C> = (y0..y1).map(|y| classify(shot.px(mx, y))).collect();
    let (w, h) = (r - l, b - t);
    // Ignore borders of neighbouring panes: keep runs that start inside this pane (+-6 px).
    let near = |v: Vec<(i32, i32)>, far: i32| v.into_iter().filter(|(s, _)| *s >= -6 && *s <= far + 6).collect::<Vec<_>>();
    let mrow = near(runs(&row, C::Magenta, l, x0), w);
    let mcol = near(runs(&col, C::Magenta, t, y0), h);
    let grow = runs(&row, C::Green, l, x0);
    let count = |v: &[C], c: C| v.iter().filter(|x| **x == c).count();
    // Aligned: first magenta run starts at 0 and the last ends at the far edge (+/-2 px).
    let edge_ok = |rs: &[(i32, i32)], far: i32| {
        rs.first().is_some_and(|f| f.0.abs() <= 2) && rs.last().is_some_and(|e| (e.1 - far).abs() <= 2)
    };
    let ok = edge_ok(&mrow, w) && edge_ok(&mcol, h);
    let off_of = |rs: &[(i32, i32)], far: i32| match (rs.first(), rs.last()) {
        (Some(f), Some(e)) if rs.len() >= 2 => f.0.abs().max((e.1 - far).abs()),
        _ => 99,
    };
    let off = off_of(&mrow, w).max(off_of(&mcol, h));
    let inside = shot.px(r - 12, my);
    let text = format!(
        "probe={} rect={:?} ok={} row_magenta={:?} col_magenta={:?} row_green={:?} row_yellow_px={} row_white_px={} row_page_px={} near_right_rgb={:?}",
        p.name,
        p.rect,
        ok,
        mrow,
        mcol,
        grow,
        count(&row, C::Yellow),
        count(&row, C::White),
        count(&row, C::Page),
        inside
    );
    (text, off)
}
