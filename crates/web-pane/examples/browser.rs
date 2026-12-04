//! Self-driving demo of the web-pane crate.
//!
//!     cargo run -p web-pane --example browser -- --scenario basic
//!
//! Scenarios: basic | nav | profiles | overlay | hide | settings | hold, and
//! the review checks downloads | modal | menu | close | lifecycle | certerr |
//! sitezoom, and media (a view locked to a folder of test media) with
//! mediablock (its leak script six times in a row).
//! Each one drives itself on timers, logs timestamped observations to
//! `crates/web-pane/out/<scenario>/run.log`, captures its own window to
//! `docs/screenshots/2026-11-29_browser-<scenario>.png` and exits. `hold`
//! stays open (`--hold <seconds>`, default 90) for trying the shortcuts by hand.
//! Nothing here sends mouse or keyboard input.

#[cfg(not(windows))]
fn main() {
    eprintln!("The browser example needs Windows (WebView2).");
}

#[cfg(windows)]
mod support;

#[cfg(windows)]
fn main() {
    app::main();
}

#[cfg(windows)]
mod app {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::mpsc::Sender;
    use std::time::{Duration, Instant};

    use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, TitleBar, h_flex, v_flex};
    use gpui_kit::*;
    use web_pane::{
        BrowserEvent, BrowserOptions, BrowserSettings, BrowserView, ClearData, ColorScheme, DownloadBehavior,
        DownloadDecision, DownloadOutcome, LocalFolder, NewWindowAction, OverlayKind, OverlayToken, PermissionKind,
        PermissionPolicy, Profile, Proxy, ProxyKind, Refusal, ReservedShortcut, TrackingPrevention, ViewState, WebLayer,
    };

    use crate::slog;
    use crate::support::{self, CaptureRequest};

    gpui_kit::actions!(demo, [OpenPalette, ClosePane, NextPane, PrevPane, Section1, Section2, Section3]);

    const SHOT_PREFIX: &str = "2026-11-29_browser-";

    struct Config {
        scenario: String,
        hold_s: u64,
        out: PathBuf,
        shots: PathBuf,
        port: u16,
        /// Use this folder for the "Main" profile (to share it between processes).
        main_dir: Option<PathBuf>,
        /// Tagged runs log and capture into their own out folder, not docs/.
        tag: String,
    }

    impl Config {
        fn from_args() -> Self {
            let args: Vec<String> = std::env::args().collect();
            let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
            let scenario = get("--scenario").unwrap_or_else(|| "basic".into());
            let tag = get("--tag").unwrap_or_default();
            let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let out = crate_dir.join("out").join(if tag.is_empty() { scenario.clone() } else { format!("{scenario}-{tag}") });
            Self {
                shots: if tag.is_empty() { crate_dir.join("..").join("..").join("docs").join("screenshots") } else { out.clone() },
                out,
                tag,
                hold_s: get("--hold").and_then(|s| s.parse().ok()).unwrap_or(90),
                main_dir: get("--profile-dir").map(PathBuf::from),
                scenario,
                port: 0,
            }
        }

        fn profile(&self, name: &str) -> Profile {
            match (&self.main_dir, name) {
                (Some(dir), "Main") => Profile::new(name, dir.clone()),
                _ => Profile::new(name, self.out.join("profiles").join(name.to_ascii_lowercase())),
            }
        }

        fn local(&self, path: &str) -> String {
            format!("http://127.0.0.1:{}{path}", self.port)
        }
    }

    pub fn main() {
        let mut cfg = Config::from_args();
        support::init_log(&cfg.out.join("run.log"));
        let _ = std::fs::remove_dir_all(cfg.out.join("profiles"));
        let _ = std::fs::remove_dir_all(cfg.out.join("downloads"));
        cfg.port = support::start_server();
        if cfg.scenario == "media" || cfg.scenario == "mediablock" {
            let (folder, outside) = checks::media_dirs(&cfg.out);
            for line in support::make_media(&folder, &outside, cfg.port) {
                slog!("{line}");
            }
        }
        slog!(
            "start scenario={} tag={:?} main_profile_dir={:?} webview2_runtime={:?} test_server_port={}",
            cfg.scenario,
            cfg.tag,
            cfg.main_dir,
            web_pane::runtime_version(),
            cfg.port
        );
        // Never hang: a scenario that runs too long ends the process.
        let limit = match cfg.scenario.as_str() {
            "hold" => cfg.hold_s + 60,
            "media" => 240,
            _ => 150,
        };
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(limit));
            support::write_log(&format!("watchdog: still running after {limit}s, exiting with code 3"));
            std::process::exit(3);
        });
        let cfg = Rc::new(cfg);
        gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
            gpui_kit::init(cx);
            web_pane::init(cx);
            Theme::change(ThemeMode::Dark, None, cx);
            cx.bind_keys([
                KeyBinding::new("ctrl-shift-p", OpenPalette, None),
                KeyBinding::new("ctrl-w", ClosePane, None),
                KeyBinding::new("ctrl-tab", NextPane, None),
                KeyBinding::new("ctrl-shift-tab", PrevPane, None),
                KeyBinding::new("alt-1", Section1, None),
                KeyBinding::new("alt-2", Section2, None),
                KeyBinding::new("alt-3", Section3, None),
            ]);
            let hold = cfg.scenario == "hold";
            let mut options = TitleBar::window_options();
            options.window_bounds =
                Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1400.), px(860.)), cx)));
            // Do not take focus from whatever the user is doing, except in hold.
            options.focus = hold;
            let cfg = cfg.clone();
            gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| Demo::new(cfg, window, cx)))
                .expect("open the window");
            if hold {
                cx.activate(true);
            }
        });
    }

    struct Pane {
        title: String,
        view: Entity<BrowserView>,
    }

    struct Demo {
        cfg: Rc<Config>,
        layer: WebLayer,
        /// `None` once the scenario dropped the pane (its view is gone).
        panes: Vec<Option<Pane>>,
        /// Pane indexes per section; an empty section shows a native panel.
        sections: Vec<Vec<usize>>,
        section: usize,
        log: Vec<String>,
        events: Rc<RefCell<Vec<(usize, BrowserEvent)>>>,
        palette: Option<OverlayToken>,
        instructions: Vec<String>,
        capture: Sender<CaptureRequest>,
        top: isize,
        /// Longest gap (ms) between 10 ms ticks of a UI-thread task since the
        /// last report: how long the UI thread was blocked.
        stall: Rc<std::cell::Cell<f64>>,
        _subs: Vec<Subscription>,
        _task: Option<Task<()>>,
        _monitor: Option<Task<()>>,
    }

    impl Demo {
        fn new(cfg: Rc<Config>, window: &mut Window, cx: &mut Context<Self>) -> Self {
            use raw_window_handle_hwnd as hwnd;
            let top = hwnd(window);
            let stall = Rc::new(std::cell::Cell::new(0.0f64));
            let mut this = Self {
                cfg,
                layer: WebLayer::new(),
                panes: Vec::new(),
                sections: vec![Vec::new()],
                section: 0,
                log: Vec::new(),
                events: Rc::new(RefCell::new(Vec::new())),
                palette: None,
                instructions: Vec::new(),
                capture: support::start_capture(top),
                top,
                stall: stall.clone(),
                _subs: Vec::new(),
                _task: None,
                _monitor: None,
            };
            this._monitor = Some(cx.spawn(async move |_, cx| {
                loop {
                    let t = Instant::now();
                    cx.background_executor().timer(Duration::from_millis(10)).await;
                    let gap = t.elapsed().as_secs_f64() * 1000.0 - 10.0;
                    if gap > stall.get() {
                        stall.set(gap);
                    }
                }
            }));
            let scenario = this.cfg.scenario.clone();
            this._task = Some(cx.spawn_in(window, async move |this, cx| {
                let t0 = Instant::now();
                wait_until(&this, cx, 5_000, "first frame", |d, _| d.layer.frames() > 0).await;
                slog!("first frame after {} ms in the scenario task, {:.0} ms since start", t0.elapsed().as_millis(), support::since_start_ms());
                run(&scenario, &this, cx).await;
                stall_report(&this, cx, "end");
                slog!("done scenario={scenario}");
                finish(&this, cx);
            }));
            this
        }

        fn add_pane(
            &mut self,
            title: &str,
            options: BrowserOptions,
            section: usize,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) -> usize {
            let index = self.panes.len();
            let layer = self.layer.clone();
            let view = cx.new(|cx| BrowserView::new(&layer, options, window, cx));
            let events = self.events.clone();
            self._subs.push(cx.subscribe_in(&view, window, move |demo, view, ev: &BrowserEvent, _, cx| {
                events.borrow_mut().push((index, ev.clone()));
                // Whether WebView2 muted the page when the event arrived.
                let muted = match ev {
                    BrowserEvent::LoadingStarted(_) | BrowserEvent::LoadingFinished { .. } => view.read(cx).is_muted(),
                    _ => None,
                };
                demo.note(index, ev, muted, cx);
            }));
            self.panes.push(Some(Pane { title: title.to_string(), view }));
            while self.sections.len() <= section {
                self.sections.push(Vec::new());
            }
            self.sections[section].push(index);
            cx.notify();
            index
        }

        fn note(&mut self, pane: usize, ev: &BrowserEvent, muted: Option<bool>, cx: &mut Context<Self>) {
            let line = match ev {
                BrowserEvent::SettingsApplied(list) => {
                    for (name, result) in list {
                        slog!("pane={pane} setting {name} -> {}", match result {
                            Ok(()) => "ok".to_string(),
                            Err(e) => format!("ERR {e}"),
                        });
                    }
                    format!("settings applied ({} items)", list.len())
                }
                BrowserEvent::Clipped(clip) => format!(
                    "clip url={} title={:?} selection={:?} truncated={}",
                    clip.url, clip.title, clip.selection, clip.truncated
                ),
                other => format!("{other:?}"),
            };
            let line = match muted {
                Some(m) => format!("{line} page_muted={m}"),
                None => line,
            };
            slog!("pane={pane} event {line}");
            self.push_log(format!("[{pane}] {line}"), cx);
        }

        fn push_log(&mut self, line: String, cx: &mut Context<Self>) {
            let short: String = line.chars().take(160).collect();
            self.log.push(short);
            if self.log.len() > 26 {
                self.log.remove(0);
            }
            cx.notify();
        }

        fn view(&self, pane: usize) -> Option<Entity<BrowserView>> {
            self.panes.get(pane).and_then(|p| p.as_ref()).map(|p| p.view.clone())
        }

        /// Drop a pane's view (like closing its tab).
        fn drop_pane(&mut self, pane: usize, cx: &mut Context<Self>) {
            if let Some(slot) = self.panes.get_mut(pane) {
                *slot = None;
            }
            for section in &mut self.sections {
                section.retain(|&i| i != pane);
            }
            slog!("dropped pane {pane}");
            cx.notify();
        }

        fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            if self.palette.is_none() {
                let rect = Bounds::new(point(px(450.), px(140.)), size(px(560.), px(320.)));
                self.palette = Some(self.layer.begin_overlay(OverlayKind::Modal, Some(rect), window, cx));
                slog!("palette opened (modal overlay)");
                cx.notify();
            }
        }

        fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            if let Some(token) = self.palette.take() {
                self.layer.end_overlay(token, window);
                slog!("palette closed");
                cx.notify();
            }
        }

        fn action_seen(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
            slog!("app action {name}");
            self.push_log(format!("APP ACTION {name}"), cx);
            match name {
                "OpenPalette" => {
                    if self.palette.is_some() {
                        self.close_palette(window, cx);
                    } else {
                        self.open_palette(window, cx);
                    }
                }
                "Section1" => self.section = 0,
                "Section2" => self.section = 1.min(self.sections.len() - 1),
                "Section3" => self.section = 2.min(self.sections.len() - 1),
                _ => {}
            }
            cx.notify();
        }
    }

    fn raw_window_handle_hwnd(window: &Window) -> isize {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            _ => 0,
        }
    }

    const SIDE: f32 = 330.0;
    const GAP: f32 = 8.0;
    const RADIUS: f32 = 10.0;

    impl Render for Demo {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = cx.theme();
            let (bg, card, border, muted) = (rgb(0x101014), rgb(0x1c1c22), theme.border, theme.muted_foreground);
            let current = self.sections.get(self.section).cloned().unwrap_or_default();
            let cards: Vec<AnyElement> = if current.is_empty() {
                vec![
                    v_flex()
                        .flex_1()
                        .h_full()
                        .p_4()
                        .gap_2()
                        .bg(card)
                        .rounded(px(RADIUS))
                        .border_1()
                        .border_color(border)
                        .child(div().text_lg().child(format!("Section {} (native GPUI)", self.section + 1)))
                        .child(div().text_sm().text_color(muted).child(
                            "No web view is painted in this section. The layer must have hidden every web view; \
                             if a page shows here, hide() was missed.",
                        ))
                        .into_any_element(),
                ]
            } else {
                current
                    .iter()
                    .filter_map(|&i| self.panes.get(i).and_then(|p| p.as_ref()))
                    .map(|pane| {
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .bg(card)
                            .rounded(px(RADIUS))
                            .border_1()
                            .border_color(border)
                            .overflow_hidden()
                            .child(
                                div()
                                    .px_3()
                                    .py_1()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("{}: {}", pane.title, pane.view.read(cx).title())),
                            )
                            .child(div().flex_1().min_h_0().child(pane.view.clone()))
                            .into_any_element()
                    })
                    .collect()
            };
            let side = v_flex()
                .w(px(SIDE))
                .h_full()
                .p_3()
                .gap_1()
                .bg(card)
                .rounded(px(RADIUS))
                .border_1()
                .border_color(border)
                .overflow_hidden()
                .child(div().text_sm().child(format!("web-pane example: {}", self.cfg.scenario)))
                .children(self.instructions.iter().map(|l| div().text_xs().child(l.clone())))
                .child(div().h(px(6.)))
                .children(self.log.iter().map(|l| div().text_xs().text_color(muted).child(l.clone())));
            let palette = self.palette.map(|_| {
                div().absolute().inset_0().bg(gpui_kit::black().opacity(0.45)).child(
                    v_flex()
                        .absolute()
                        .left(px(450.))
                        .top(px(140.))
                        .w(px(560.))
                        .h(px(320.))
                        .p_4()
                        .gap_2()
                        .bg(rgb(0x26262e))
                        .rounded(px(RADIUS))
                        .border_1()
                        .border_color(border)
                        .child(div().text_lg().child("Command palette (modal overlay)"))
                        .child(div().text_sm().text_color(muted).child(
                            "Web views behind this box were replaced by snapshots and hidden, \
                             so GPUI can draw over them.",
                        ))
                        .child(div().text_sm().child("› Open file…"))
                        .child(div().text_sm().child("› Toggle dock"))
                        .child(div().text_sm().child("› New browser pane")),
                )
            });
            div()
                .id("demo-root")
                .size_full()
                .relative()
                .bg(bg)
                .text_color(theme.foreground)
                .on_action(cx.listener(|d, _: &OpenPalette, w, cx| d.action_seen("OpenPalette", w, cx)))
                .on_action(cx.listener(|d, _: &ClosePane, w, cx| d.action_seen("ClosePane", w, cx)))
                .on_action(cx.listener(|d, _: &NextPane, w, cx| d.action_seen("NextPane", w, cx)))
                .on_action(cx.listener(|d, _: &PrevPane, w, cx| d.action_seen("PrevPane", w, cx)))
                .on_action(cx.listener(|d, _: &Section1, w, cx| d.action_seen("Section1", w, cx)))
                .on_action(cx.listener(|d, _: &Section2, w, cx| d.action_seen("Section2", w, cx)))
                .on_action(cx.listener(|d, _: &Section3, w, cx| d.action_seen("Section3", w, cx)))
                .child(self.layer.tracker())
                .child(
                    v_flex()
                        .size_full()
                        .child(TitleBar::new().child(div().text_xs().child("web-pane example")))
                        .child(
                            h_flex()
                                .flex_1()
                                .min_h_0()
                                .p(px(GAP))
                                .gap(px(GAP))
                                .child(side)
                                .child(h_flex().flex_1().min_w_0().h_full().gap(px(GAP)).children(cards)),
                        ),
                )
                .children(palette)
        }
    }

    // ------------------------------------------------------------------ driving

    type This = WeakEntity<Demo>;
    type Cx = AsyncWindowContext;

    async fn sleep(cx: &mut Cx, ms: u64) {
        cx.background_executor().timer(Duration::from_millis(ms)).await;
    }

    fn mark(this: &This, cx: &mut Cx) -> usize {
        this.read_with(cx, |d, _| d.events.borrow().len()).unwrap_or(0)
    }

    /// Wait for an event of `pane` after `from`; returns it.
    async fn wait_event(
        this: &This,
        cx: &mut Cx,
        pane: usize,
        from: usize,
        timeout_ms: u64,
        what: &str,
        pred: impl Fn(&BrowserEvent) -> bool,
    ) -> Option<BrowserEvent> {
        let t0 = Instant::now();
        loop {
            let found = this
                .read_with(cx, |d, _| {
                    d.events.borrow().iter().skip(from).find(|(p, e)| *p == pane && pred(e)).map(|(_, e)| e.clone())
                })
                .ok()
                .flatten();
            if let Some(ev) = found {
                slog!("wait ok pane={pane} what={what} ms={}", t0.elapsed().as_millis());
                return Some(ev);
            }
            if t0.elapsed() > Duration::from_millis(timeout_ms) {
                slog!("wait TIMEOUT pane={pane} what={what} after {timeout_ms}ms");
                return None;
            }
            sleep(cx, 40).await;
        }
    }

    async fn wait_until(this: &This, cx: &mut Cx, timeout_ms: u64, what: &str, f: impl Fn(&Demo, &App) -> bool) -> bool {
        let t0 = Instant::now();
        loop {
            if this.read_with(cx, |d, cx| f(d, cx)).unwrap_or(false) {
                slog!("wait ok what={what} ms={}", t0.elapsed().as_millis());
                return true;
            }
            if t0.elapsed() > Duration::from_millis(timeout_ms) {
                slog!("wait TIMEOUT what={what} after {timeout_ms}ms");
                return false;
            }
            sleep(cx, 40).await;
        }
    }

    async fn loaded(this: &This, cx: &mut Cx, pane: usize, from: usize, timeout_ms: u64) -> bool {
        wait_event(this, cx, pane, from, timeout_ms, "loading finished", |e| matches!(e, BrowserEvent::LoadingFinished { .. }))
            .await
            .is_some()
    }

    async fn created(this: &This, cx: &mut Cx, pane: usize) -> bool {
        wait_event(this, cx, pane, 0, 25_000, "created", |e| {
            matches!(e, BrowserEvent::Created | BrowserEvent::CreationFailed(_))
        })
        .await
        .is_some_and(|e| matches!(e, BrowserEvent::Created))
    }

    /// Run `f` on pane `pane`'s view.
    fn on_view<R>(
        this: &This,
        cx: &mut Cx,
        pane: usize,
        f: impl FnOnce(&mut BrowserView, &mut Window, &mut Context<BrowserView>) -> R,
    ) -> Option<R> {
        this.update_in(cx, |d, window, cx| d.view(pane).map(|view| view.update(cx, |v, cx| f(v, window, cx))))
            .ok()
            .flatten()
    }

    fn read_view<R>(this: &This, cx: &mut Cx, pane: usize, f: impl FnOnce(&BrowserView) -> R) -> Option<R> {
        this.read_with(cx, |d, cx| d.view(pane).map(|v| f(v.read(cx)))).ok().flatten()
    }

    /// Log wry's host windows in the example's window: count, visibility and
    /// whether a window region (a cut-out) is set.
    fn log_windows(this: &This, cx: &mut Cx, label: &str) -> Vec<support::WryWindow> {
        let top = this.read_with(cx, |d, _| d.top).unwrap_or(0);
        let list = support::wry_windows(top);
        let holes = this.read_with(cx, |d, _| d.layer.open_holes()).unwrap_or(0);
        let shown = this.read_with(cx, |d, _| d.layer.visible_web_views()).unwrap_or(0);
        slog!("windows {label}: wry={} visible_by_layer={shown} open_holes={holes}", list.len());
        for w in &list {
            slog!("    hwnd=0x{:x} visible={} region={}", w.hwnd, w.visible, w.region);
        }
        list
    }

    fn log_view(this: &This, cx: &mut Cx, pane: usize, label: &str) {
        let line = read_view(this, cx, pane, |v| {
            format!(
                "title={:?} url={} loading={} back={} forward={} native_visible={} suspended={} zoom={:.2} page_zoom={:?} state={:?} security={:?} menu_open={} tasks={} notice={:?}",
                v.title(),
                v.url(),
                v.is_loading(),
                v.can_go_back(),
                v.can_go_forward(),
                v.is_native_visible(),
                v.is_suspended(),
                v.zoom(),
                v.page_zoom(),
                v.state(),
                v.security(),
                v.is_menu_open(),
                v.task_count(),
                v.notice()
            )
        });
        slog!("view pane={pane} {label}: {}", line.unwrap_or_default());
    }

    /// Log the longest UI-thread stall since the last report and reset it.
    fn stall_report(this: &This, cx: &mut Cx, label: &str) {
        if let Ok(ms) = this.read_with(cx, |d, _| d.stall.replace(0.0)) {
            slog!("ui stall max during {label}: {ms:.1} ms");
        }
    }

    async fn shot(this: &This, cx: &mut Cx, label: &str) {
        let (tx, rx) = futures::channel::oneshot::channel();
        let sent = this
            .read_with(cx, |d, _| {
                let path = d.cfg.shots.join(format!("{SHOT_PREFIX}{label}.png"));
                slog!("shot label={label} minimized={}", support::is_minimized(d.top));
                d.capture.send(CaptureRequest { path, done: tx }).is_ok()
            })
            .unwrap_or(false);
        if sent {
            let _ = rx.await;
        }
    }

    fn cfg(this: &This, cx: &mut Cx) -> Rc<Config> {
        this.read_with(cx, |d, _| d.cfg.clone()).expect("demo alive")
    }

    fn add(this: &This, cx: &mut Cx, title: &str, options: BrowserOptions, section: usize) -> usize {
        this.update_in(cx, |d, window, cx| d.add_pane(title, options, section, window, cx)).unwrap_or(0)
    }

    fn finish(this: &This, cx: &mut Cx) {
        // WebView2 teardown can stall the message loop; make sure we exit.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(5));
            std::process::exit(0);
        });
        let _ = this.update(cx, |_, cx| cx.quit());
    }

    async fn run(scenario: &str, this: &This, cx: &mut Cx) {
        match scenario {
            "basic" => basic(this, cx).await,
            "nav" => nav(this, cx).await,
            "profiles" => profiles(this, cx).await,
            "overlay" => overlay(this, cx).await,
            "hide" => hide(this, cx).await,
            "settings" => settings(this, cx).await,
            "hold" => hold(this, cx).await,
            "downloads" => checks::downloads(this, cx).await,
            "modal" => checks::modal(this, cx).await,
            "menu" => checks::menu(this, cx).await,
            "close" => checks::close(this, cx).await,
            "lifecycle" => checks::lifecycle(this, cx).await,
            "certerr" => checks::certerr(this, cx).await,
            "sitezoom" => checks::sitezoom(this, cx).await,
            "media" => checks::media(this, cx).await,
            "mediablock" => checks::mediablock(this, cx).await,
            "light" => checks::light(this, cx).await,
            other => slog!("unknown scenario {other}"),
        }
    }

    // ------------------------------------------------------------------ scenarios

    async fn basic(this: &This, cx: &mut Cx) {
        let c = cfg(this, cx);
        let t0 = Instant::now();
        let mut o = BrowserOptions::new(c.profile("Main"));
        o.start_url = Some("https://example.com".into());
        stall_report(this, cx, "startup");
        let p = add(this, cx, "Main", o, 0);
        let ok = created(this, cx, p).await;
        slog!("creation finished after {} ms, ok={ok}", t0.elapsed().as_millis());
        stall_report(this, cx, "web view creation");
        if !ok {
            log_view(this, cx, p, "creation failed");
            shot(this, cx, "basic-failed").await;
            return;
        }
        loaded(this, cx, p, 0, 20_000).await;
        sleep(cx, 400).await;
        log_view(this, cx, p, "example.com");
        let folder = read_view(this, cx, p, |v| v.data_folder().map(str::to_string)).flatten();
        slog!("data folder reported by WebView2: {folder:?}");
        shot(this, cx, "basic").await;

        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/select"), cx));
        loaded(this, cx, p, m, 10_000).await;
        sleep(cx, 300).await;
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.clip(cx));
        wait_event(this, cx, p, m, 5_000, "clipped", |e| matches!(e, BrowserEvent::Clipped(_) | BrowserEvent::ClipFailed(_))).await;
        log_view(this, cx, p, "clip page");
        shot(this, cx, "basic-clip").await;

        // What a page sees of the app's message channel (there is none).
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/ipc"), cx));
        wait_event(this, cx, p, m, 5_000, "ipc probe title", |e| matches!(e, BrowserEvent::TitleChanged(t) if t.starts_with("window.ipc"))).await;
        log_view(this, cx, p, "ipc probe");
        if c.main_dir.is_some() {
            // Shared-folder runs stay open a while so a second process can try the folder.
            sleep(cx, 8_000).await;
        }
    }

    async fn nav(this: &This, cx: &mut Cx) {
        let c = cfg(this, cx);
        let mut o = BrowserOptions::new(c.profile("Main"));
        o.start_url = Some("https://example.com".into());
        let p = add(this, cx, "Main", o, 0);
        if !created(this, cx, p).await {
            return;
        }
        loaded(this, cx, p, 0, 20_000).await;
        log_view(this, cx, p, "start");

        for input in ["www.wikipedia.org", "rust gpui", "localhost:3000", "file:///C:/Windows/win.ini", "javascript:alert(1)"] {
            slog!("parse {input:?} -> {:?}", web_pane::parse_address(input, &BrowserSettings::default().search_template));
        }

        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate("www.wikipedia.org", cx));
        wait_event(this, cx, p, m, 15_000, "url wikipedia", |e| matches!(e, BrowserEvent::UrlChanged(u) if u.contains("wikipedia"))).await;
        loaded(this, cx, p, m, 15_000).await;
        sleep(cx, 300).await;
        log_view(this, cx, p, "after typing www.wikipedia.org");

        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.back(cx));
        wait_event(this, cx, p, m, 10_000, "back to example.com", |e| matches!(e, BrowserEvent::UrlChanged(u) if u.contains("example.com"))).await;
        sleep(cx, 300).await;
        log_view(this, cx, p, "after back");

        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.forward(cx));
        wait_event(this, cx, p, m, 10_000, "forward to wikipedia", |e| matches!(e, BrowserEvent::UrlChanged(u) if u.contains("wikipedia"))).await;
        sleep(cx, 300).await;
        log_view(this, cx, p, "after forward");

        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.reload(cx));
        wait_event(this, cx, p, m, 10_000, "reload started", |e| matches!(e, BrowserEvent::LoadingStarted(_))).await;
        loaded(this, cx, p, m, 15_000).await;
        log_view(this, cx, p, "after reload");

        // A pop-up without a click: blocked.
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/popup"), cx));
        wait_event(this, cx, p, m, 8_000, "pop-up blocked", |e| {
            matches!(e, BrowserEvent::NavigationRefused { reason: Refusal::Popup, .. })
        })
        .await;
        // The same page with pop-up blocking off: it opens in the same view.
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| {
            let mut s = v.settings();
            s.block_popups = false;
            v.apply_settings(s, cx);
            v.reload(cx);
        });
        wait_event(this, cx, p, m, 8_000, "new window request", |e| matches!(e, BrowserEvent::NewWindowRequested { .. })).await;
        wait_event(this, cx, p, m, 10_000, "opened in the same view", |e| matches!(e, BrowserEvent::UrlChanged(u) if u.contains("example.com"))).await;

        // A page that navigates itself to mailto:.
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/scheme"), cx));
        wait_event(this, cx, p, m, 8_000, "mailto refused", |e| {
            matches!(e, BrowserEvent::NavigationRefused { reason: Refusal::Scheme(_), .. })
        })
        .await;
        sleep(cx, 500).await;
        log_view(this, cx, p, "after the mailto page");

        // Typed non-web addresses.
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate("javascript:alert(1)", cx));
        on_view(this, cx, p, |v, _, cx| v.navigate("file:///C:/Windows/win.ini", cx));
        wait_event(this, cx, p, m, 2_000, "file refused", |e| {
            matches!(e, BrowserEvent::NavigationRefused { reason: Refusal::Scheme(s), .. } if s == "file")
        })
        .await;
        sleep(cx, 300).await;
        log_view(this, cx, p, "after typing file:///");
        shot(this, cx, "nav").await;

        // window.open() without an address (pop-up blocking is still off):
        // ignored, the page stays.
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/blankpopup"), cx));
        let ev = wait_event(this, cx, p, m, 5_000, "blank window refused", |e| {
            matches!(e, BrowserEvent::NavigationRefused { reason: Refusal::BlankWindow, .. } | BrowserEvent::UrlChanged(_))
                && !matches!(e, BrowserEvent::UrlChanged(u) if u.ends_with("/blankpopup"))
        })
        .await;
        slog!("window.open() without an address -> {ev:?}");
        sleep(cx, 800).await;
        log_view(this, cx, p, "after window.open()");

        // 300 pop-ups without a click, blocking on: refused, and the view's
        // timers do not pile up.
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| {
            let s = BrowserSettings { block_popups: true, ..v.settings() };
            v.apply_settings(s, cx);
            v.navigate(&c.local("/popstorm"), cx);
        });
        wait_event(this, cx, p, m, 8_000, "storm done", |e| matches!(e, BrowserEvent::TitleChanged(t) if t == "storm done"))
            .await;
        sleep(cx, 1500).await;
        let refused = this
            .read_with(cx, |d, _| {
                d.events
                    .borrow()
                    .iter()
                    .skip(m)
                    .filter(|(i, e)| *i == p && matches!(e, BrowserEvent::NavigationRefused { reason: Refusal::Popup, .. }))
                    .count()
            })
            .unwrap_or(0);
        slog!("pop-up storm: refused={refused}");
        stall_report(this, cx, "the pop-up storm");
        log_view(this, cx, p, "after the pop-up storm");
    }

    async fn profiles(this: &This, cx: &mut Cx) {
        let c = cfg(this, cx);
        let mut a = BrowserOptions::new(c.profile("A"));
        a.start_url = Some(c.local("/set?v=alpha"));
        let mut b = BrowserOptions::new(c.profile("B"));
        b.start_url = Some(c.local("/show"));
        let pa = add(this, cx, "Profile A", a, 0);
        let pb = add(this, cx, "Profile B", b, 0);
        stall_report(this, cx, "startup");
        created(this, cx, pa).await;
        created(this, cx, pb).await;
        stall_report(this, cx, "creating two profiles");
        loaded(this, cx, pa, 0, 10_000).await;
        loaded(this, cx, pb, 0, 10_000).await;
        stall_report(this, cx, "loading two pages");

        let m = mark(this, cx);
        on_view(this, cx, pa, |v, _, cx| v.navigate(&c.local("/show"), cx));
        on_view(this, cx, pb, |v, _, cx| v.reload(cx));
        wait_event(this, cx, pa, m, 8_000, "A shows its cookie", |e| matches!(e, BrowserEvent::TitleChanged(t) if t.starts_with("cookie:"))).await;
        loaded(this, cx, pb, m, 8_000).await;
        sleep(cx, 300).await;
        log_view(this, cx, pa, "A");
        log_view(this, cx, pb, "B");

        // The same data folder as A with a proxy: refused with a typed error, no hang.
        let mut clash = BrowserOptions::new(c.profile("A").with_proxy(Proxy {
            kind: ProxyKind::Http,
            host: "127.0.0.1".into(),
            port: 9,
        }));
        clash.start_url = Some("https://example.com".into());
        let check = this.update(cx, |_, cx| web_pane::check_profile(&clash.profile, cx)).ok();
        slog!("check_profile(A + proxy) -> {check:?}");
        let t0 = Instant::now();
        let pc = add(this, cx, "A again, with a proxy", clash, 0);
        let failed = wait_event(this, cx, pc, 0, 10_000, "clash refused", |e| matches!(e, BrowserEvent::CreationFailed(_))).await;
        slog!("clash result after {} ms: {failed:?}", t0.elapsed().as_millis());
        sleep(cx, 300).await;
        shot(this, cx, "profiles").await;

        for p in [pa, pb] {
            let folder = read_view(this, cx, p, |v| v.data_folder().map(str::to_string)).flatten();
            slog!("pane={p} data folder={folder:?}");
        }
        let m = mark(this, cx);
        on_view(this, cx, pa, |v, _, cx| v.clear_data(ClearData::Cookies, cx));
        wait_event(this, cx, pa, m, 5_000, "cookies cleared", |e| matches!(e, BrowserEvent::BrowsingDataCleared { .. })).await;
        let m = mark(this, cx);
        on_view(this, cx, pa, |v, _, cx| v.reload(cx));
        wait_event(this, cx, pa, m, 8_000, "A without cookie", |e| matches!(e, BrowserEvent::TitleChanged(t) if t.starts_with("cookie:"))).await;
        sleep(cx, 300).await;
        log_view(this, cx, pa, "A after clearing cookies");
        log_view(this, cx, pb, "B unchanged");

        // A data "folder" that is a file: WebView2 itself fails. Must end in an
        // error, not a hang.
        let file = c.out.join("profiles").join("not-a-folder");
        let _ = std::fs::create_dir_all(c.out.join("profiles"));
        let _ = std::fs::write(&file, b"this is a file");
        let mut broken = BrowserOptions::new(Profile::new("Broken", file));
        broken.start_url = Some("https://example.com".into());
        stall_report(this, cx, "before the broken profile");
        let t0 = Instant::now();
        let pd = add(this, cx, "Broken folder", broken, 0);
        let failed = wait_event(this, cx, pd, 0, 40_000, "broken folder fails", |e| {
            matches!(e, BrowserEvent::CreationFailed(_) | BrowserEvent::Created)
        })
        .await;
        slog!("broken folder result after {} ms: {failed:?}", t0.elapsed().as_millis());
        stall_report(this, cx, "the broken profile");

        // Other spellings of A's folder with another proxy: the same typed
        // refusal, before anything starts.
        let a_dir = c.profile("A").data_dir;
        let text = a_dir.display().to_string();
        let mut spellings = vec![format!(r"\\?\{text}"), format!("{text}."), format!("{text} "), text.to_uppercase()];
        if let Some(rest) = text.strip_prefix("C:\\") {
            spellings.push(format!(r"\\localhost\C$\{rest}"));
        }
        for spelling in spellings {
            let profile =
                Profile::new("A", PathBuf::from(&spelling)).with_proxy(Proxy { kind: ProxyKind::Http, host: "127.0.0.1".into(), port: 9 });
            let check = this.update(cx, |_, cx| web_pane::check_profile(&profile, cx)).ok();
            let mut o = BrowserOptions::new(profile);
            o.start_url = Some("https://example.com".into());
            let t0 = Instant::now();
            let p = add(this, cx, "A spelled differently", o, 0);
            let result = wait_event(this, cx, p, 0, 10_000, "spelling", |e| {
                matches!(e, BrowserEvent::CreationFailed(_) | BrowserEvent::Created)
            })
            .await;
            slog!("spelling {spelling:?}: check_profile={check:?} result after {} ms: {result:?}", t0.elapsed().as_millis());
        }
        stall_report(this, cx, "the spellings");

        // A second view of A that times out must not release A while the
        // first view still uses it.
        let mut o = BrowserOptions::new(c.profile("A"));
        o.start_url = Some(c.local("/show"));
        o.create_timeout = Duration::from_millis(1);
        let p = add(this, cx, "A, 1 ms timeout", o, 0);
        let result = wait_event(this, cx, p, 0, 10_000, "timeout", |e| {
            matches!(e, BrowserEvent::CreationFailed(_) | BrowserEvent::Created)
        })
        .await;
        slog!("second view of A with a 1 ms timeout: {result:?}");
        let clash = c.profile("A").with_proxy(Proxy { kind: ProxyKind::Http, host: "127.0.0.1".into(), port: 9 });
        let report = this
            .update(cx, |_, cx| {
                (
                    web_pane::is_profile_open(&a_dir, cx),
                    web_pane::profile_views(&a_dir, cx),
                    web_pane::check_profile(&clash, cx).map_err(|e| e.to_string()),
                    web_pane::release_profile(&a_dir, cx),
                    web_pane::is_profile_open(&a_dir, cx),
                )
            })
            .ok();
        slog!("after the timeout: (is_profile_open, views, check_profile(A + proxy), release_profile, open after) = {report:?}");
        log_view(this, cx, pa, "A still works");
    }

    async fn overlay(this: &This, cx: &mut Cx) {
        let c = cfg(this, cx);
        let mut a = BrowserOptions::new(c.profile("Main"));
        a.start_url = Some("https://excalidraw.com".into());
        let mut b = BrowserOptions::new(c.profile("Main"));
        b.start_url = Some("https://x.com".into());
        let pa = add(this, cx, "Excalidraw", a, 0);
        let pb = add(this, cx, "X", b, 0);
        stall_report(this, cx, "startup");
        created(this, cx, pa).await;
        created(this, cx, pb).await;
        stall_report(this, cx, "creating two views");
        loaded(this, cx, pa, 0, 25_000).await;
        loaded(this, cx, pb, 0, 25_000).await;
        stall_report(this, cx, "loading excalidraw and x");
        sleep(cx, 1500).await;
        stall_report(this, cx, "idle 1.5 s");
        log_view(this, cx, pa, "excalidraw");
        log_view(this, cx, pb, "x");

        // (a) Popup: the view's own menu, cut out of the page's region.
        let t0 = Instant::now();
        on_view(this, cx, pb, |v, w, cx| v.open_menu(w, cx));
        sleep(cx, 500).await;
        slog!(
            "menu open={:?} page visible={:?} after {} ms",
            read_view(this, cx, pb, |v| v.is_menu_open()),
            read_view(this, cx, pb, |v| v.is_native_visible()),
            t0.elapsed().as_millis()
        );
        stall_report(this, cx, "opening the menu");
        shot(this, cx, "overlay").await;
        stall_report(this, cx, "capturing");
        on_view(this, cx, pb, |v, w, cx| v.close_menu(w, cx));
        sleep(cx, 400).await;
        stall_report(this, cx, "closing the menu");

        // (b) Modal: snapshots replace both pages, then they are hidden.
        let t0 = Instant::now();
        let _ = this.update_in(cx, |d, w, cx| d.open_palette(w, cx));
        wait_until(this, cx, 3_000, "both pages swapped for snapshots", move |d, cx| {
            [pa, pb].iter().all(|&p| d.view(p).is_some_and(|v| !v.read(cx).is_native_visible()))
        })
        .await;
        slog!("modal cover took {} ms", t0.elapsed().as_millis());
        stall_report(this, cx, "modal snapshots");
        sleep(cx, 300).await;
        shot(this, cx, "overlay-modal").await;
        let t0 = Instant::now();
        let _ = this.update_in(cx, |d, w, cx| d.close_palette(w, cx));
        wait_until(this, cx, 3_000, "both pages back", move |d, cx| {
            [pa, pb].iter().all(|&p| d.view(p).is_some_and(|v| v.read(cx).is_native_visible()))
        })
        .await;
        slog!("restore took {} ms", t0.elapsed().as_millis());
        stall_report(this, cx, "restoring the pages");
        sleep(cx, 300).await;
        shot(this, cx, "overlay-restored").await;
    }

    async fn hide(this: &This, cx: &mut Cx) {
        let c = cfg(this, cx);
        let mut o = BrowserOptions::new(c.profile("Main"));
        o.start_url = Some("https://www.wikipedia.org".into());
        o.settings.suspend_after_secs = 2;
        let p = add(this, cx, "Wikipedia", o, 0);
        let _ = this.update(cx, |d, _| d.sections.push(Vec::new()));
        created(this, cx, p).await;
        loaded(this, cx, p, 0, 20_000).await;
        sleep(cx, 500).await;
        let count = this.read_with(cx, |d, _| d.layer.visible_web_views()).unwrap_or(0);
        slog!("section 1: visible web views={count}");
        log_view(this, cx, p, "section 1");

        let t0 = Instant::now();
        let _ = this.update(cx, |d, cx| {
            d.section = 1;
            cx.notify();
        });
        wait_until(this, cx, 2_000, "hidden after the section switch", move |d, cx| {
            d.view(p).is_some_and(|v| !v.read(cx).is_native_visible())
        })
        .await;
        slog!("hidden {} ms after the switch", t0.elapsed().as_millis());
        let count = this.read_with(cx, |d, _| d.layer.visible_web_views()).unwrap_or(0);
        slog!("section 2: visible web views={count}");
        sleep(cx, 300).await;
        shot(this, cx, "hide").await;

        wait_event(this, cx, p, 0, 6_000, "suspended", |e| matches!(e, BrowserEvent::Suspended(_))).await;
        log_view(this, cx, p, "hidden for 3 s");

        let t0 = Instant::now();
        let _ = this.update(cx, |d, cx| {
            d.section = 0;
            cx.notify();
        });
        wait_until(this, cx, 2_000, "shown after switching back", move |d, cx| {
            d.view(p).is_some_and(|v| v.read(cx).is_native_visible())
        })
        .await;
        slog!("shown {} ms after switching back", t0.elapsed().as_millis());
        sleep(cx, 500).await;
        log_view(this, cx, p, "section 1 again");
        shot(this, cx, "hide-back").await;

        // The host can also hide a painted view on purpose.
        on_view(this, cx, p, |v, _, cx| v.set_visible(false, cx));
        sleep(cx, 200).await;
        log_view(this, cx, p, "set_visible(false)");
        on_view(this, cx, p, |v, _, cx| v.set_visible(true, cx));
        sleep(cx, 200).await;
        log_view(this, cx, p, "set_visible(true)");
    }

    async fn settings(this: &This, cx: &mut Cx) {
        let c = cfg(this, cx);
        let mut o = BrowserOptions::new(c.profile("Settings").with_language("ja-JP"));
        o.start_url = Some(c.local("/settings"));
        let p = add(this, cx, "Settings", o, 0);
        created(this, cx, p).await;
        loaded(this, cx, p, 0, 10_000).await;
        sleep(cx, 400).await;
        log_view(this, cx, p, "defaults");

        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| {
            let s = BrowserSettings {
                color_scheme: ColorScheme::Dark,
                default_zoom: 1.25,
                status_bar: false,
                tracking_prevention: TrackingPrevention::Strict,
                muted: true,
                password_autosave: true,
                devtools: true,
                ..v.settings()
            };
            v.apply_settings(s, cx);
            v.reload(cx);
        });
        wait_event(this, cx, p, m, 3_000, "settings applied", |e| matches!(e, BrowserEvent::SettingsApplied(_))).await;
        loaded(this, cx, p, m, 8_000).await;
        sleep(cx, 500).await;
        log_view(this, cx, p, "dark, 125%");
        shot(this, cx, "settings").await;

        // Downloads: refused by default, saved into a folder, or asked.
        let downloads = c.out.join("downloads");
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/file.txt"), cx));
        wait_event(this, cx, p, m, 5_000, "download refused", |e| {
            matches!(e, BrowserEvent::DownloadRequested { outcome: DownloadOutcome::Refused, .. })
        })
        .await;
        let dir = downloads.join("saved");
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| {
            let s = BrowserSettings { downloads: DownloadBehavior::SaveInto(dir.clone()), ..v.settings() };
            v.apply_settings(s, cx);
            v.navigate(&c.local("/file.txt"), cx);
        });
        wait_event(this, cx, p, m, 5_000, "download saving", |e| {
            matches!(e, BrowserEvent::DownloadRequested { outcome: DownloadOutcome::Saving(_), .. })
        })
        .await;
        sleep(cx, 1500).await;
        let saved = dir.join("report.txt");
        slog!("saved file {} exists={} bytes={:?}", saved.display(), saved.exists(), std::fs::metadata(&saved).map(|m| m.len()).ok());

        let asked_dir = downloads.join("asked");
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| {
            let s = BrowserSettings { downloads: DownloadBehavior::Ask, ..v.settings() };
            v.apply_settings(s, cx);
            v.navigate(&c.local("/file.txt"), cx);
        });
        let asked = wait_event(this, cx, p, m, 5_000, "download asks the host", |e| {
            matches!(e, BrowserEvent::DownloadRequested { outcome: DownloadOutcome::Asking(_), .. })
        })
        .await;
        if let Some(BrowserEvent::DownloadRequested { outcome: DownloadOutcome::Asking(id), .. }) = asked {
            let target = on_view(this, cx, p, |v, _, cx| v.answer_download(id, DownloadDecision::SaveInto(asked_dir.clone()), cx));
            slog!("answer_download -> {target:?}");
            sleep(cx, 1500).await;
            let f = asked_dir.join("report.txt");
            slog!("asked file {} exists={}", f.display(), f.exists());
        }

        // Permissions: denied by default, or asked.
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/perm"), cx));
        wait_event(this, cx, p, m, 6_000, "permission request", |e| matches!(e, BrowserEvent::PermissionRequested { .. })).await;
        sleep(cx, 1500).await;
        log_view(this, cx, p, "permission page, default deny");
        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| {
            let mut s = v.settings();
            s.permissions.insert(PermissionKind::Geolocation, PermissionPolicy::Ask);
            v.apply_settings(s, cx);
            v.reload(cx);
        });
        let asked = wait_event(this, cx, p, m, 6_000, "permission asks the host", |e| {
            matches!(e, BrowserEvent::PermissionRequested { asking: true, .. })
        })
        .await;
        if let Some(BrowserEvent::PermissionRequested { request, .. }) = asked {
            let answered = on_view(this, cx, p, |v, _, _| v.answer_permission(request.id, false));
            slog!("answer_permission(id={}, allow=false) -> {answered:?}", request.id);
        }
        sleep(cx, 1000).await;
        log_view(this, cx, p, "after answering");

        let m = mark(this, cx);
        on_view(this, cx, p, |v, _, cx| v.clear_data(ClearData::Everything, cx));
        wait_event(this, cx, p, m, 5_000, "everything cleared", |e| matches!(e, BrowserEvent::BrowsingDataCleared { .. })).await;
        let json = read_view(this, cx, p, |v| v.settings().to_json()).unwrap_or_default();
        slog!("settings json bytes={} first line={:?}", json.len(), json.lines().nth(1));
    }

    async fn hold(this: &This, cx: &mut Cx) {
        let c = cfg(this, cx);
        let mut o = BrowserOptions::new(c.profile("Main"));
        o.start_url = Some("https://www.wikipedia.org".into());
        for (keys, action) in [
            ("ctrl-shift-p", Box::new(OpenPalette) as Box<dyn Action>),
            ("ctrl-w", Box::new(ClosePane)),
            ("ctrl-tab", Box::new(NextPane)),
            ("ctrl-shift-tab", Box::new(PrevPane)),
            ("alt-1", Box::new(Section1)),
            ("alt-2", Box::new(Section2)),
            ("alt-3", Box::new(Section3)),
        ] {
            if let Ok(keys) = web_pane::Shortcut::parse(keys) {
                o.reserved.push(ReservedShortcut { keys, action });
            }
        }
        let secs = c.hold_s;
        let _ = this.update(cx, |d, cx| {
            d.instructions = vec![
                format!("Hand test, closes by itself after {secs} s."),
                "1. Click inside the page (it takes keyboard focus).".into(),
                "2. Press Ctrl+Shift+P: the palette must open over the page.".into(),
                "   Press it again to close it.".into(),
                "3. Press Ctrl+W and Ctrl+Tab: each must log APP ACTION".into(),
                "   here and must not reach the page.".into(),
                "   Alt+2 shows an empty native section (the page must".into(),
                "   disappear); Alt+1 brings the page back.".into(),
                "4. Press Ctrl+L: the caret must jump to the address field.".into(),
                "5. Press F5 or Alt+Left / Alt+Right in the page.".into(),
                "6. Type normally in a page field: letters must reach it.".into(),
            ];
            d.sections.push(Vec::new());
            cx.notify();
        });
        let p = add(this, cx, "Main", o, 0);
        created(this, cx, p).await;
        loaded(this, cx, p, 0, 20_000).await;
        sleep(cx, 1500).await;
        shot(this, cx, "hold").await;
        slog!("holding for {secs} s; reserved keys go to the app");
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            sleep(cx, 500).await;
        }
        let state = read_view(this, cx, p, |v| v.state().clone());
        slog!("hold over, view state {state:?}, ready={}", state == Some(ViewState::Ready));
    }

    /// Checks added after the 2026-11-29 review. Each one drives itself.
    mod checks {
        use super::*;

        fn section(this: &This, cx: &mut Cx, index: usize) {
            let _ = this.update(cx, |d, cx| {
                d.section = index;
                slog!("section -> {index}");
                cx.notify();
            });
        }

        fn state_of(this: &This, cx: &mut Cx, pane: usize) -> Option<ViewState> {
            read_view(this, cx, pane, |v| v.state().clone())
        }

        fn file_text(path: &std::path::Path) -> Option<String> {
            std::fs::read_to_string(path).ok()
        }

        fn list_folder(dir: &std::path::Path) {
            let mut names: Vec<(String, u64)> = std::fs::read_dir(dir)
                .map(|rd| {
                    rd.flatten()
                        .map(|e| (e.file_name().to_string_lossy().to_string(), e.metadata().map(|m| m.len()).unwrap_or(0)))
                        .collect()
                })
                .unwrap_or_default();
            names.sort();
            slog!("folder {} holds {} files", dir.display(), names.len());
            for (name, len) in names {
                slog!("    {name:?} {len} bytes");
            }
        }

        // ---------------------------------------------------------- downloads

        pub async fn downloads(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            let into = c.out.join("downloads").join("into");
            let _ = std::fs::create_dir_all(&into);
            let _ = std::fs::write(into.join("victim.txt"), "ORIGINAL USER FILE");
            let _ = std::fs::write(into.join("notes.md"), "USER NOTES");
            let mut o = BrowserOptions::new(c.profile("Dl"));
            o.start_url = Some(c.local("/start"));
            o.answer_timeout = Duration::from_secs(2);
            o.settings.downloads = DownloadBehavior::SaveInto(into.clone());
            let p = add(this, cx, "Downloads", o, 0);
            if !created(this, cx, p).await {
                return;
            }
            loaded(this, cx, p, 0, 10_000).await;
            let is_download = |e: &BrowserEvent| matches!(e, BrowserEvent::DownloadRequested { .. });

            // A. The host starts a download whose name exists in the folder.
            let m = mark(this, cx);
            on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/dl?name=victim.txt&body=FROM+THE+HOST"), cx));
            let ev = wait_event(this, cx, p, m, 5_000, "host download", is_download).await;
            slog!("CASE A host download over victim.txt: {ev:?}");
            sleep(cx, 1500).await;
            slog!("CASE A victim.txt now: {:?}", file_text(&into.join("victim.txt")));
            slog!("CASE A victim (1).txt now: {:?}", file_text(&into.join("victim (1).txt")));

            // B. A page script starts a download over notes.md (no click).
            let m = mark(this, cx);
            let to = "/dl%3Fname%3Dnotes.md%26body%3DREPLACED%2BBY%2BA%2BPAGE%2BSCRIPT";
            on_view(this, cx, p, |v, _, cx| v.navigate(&c.local(&format!("/js?to={to}")), cx));
            let ev = wait_event(this, cx, p, m, 5_000, "script download", is_download).await;
            slog!("CASE B script download over notes.md: {ev:?}");
            sleep(cx, 800).await;
            slog!("CASE B notes.md before any answer: {:?}", file_text(&into.join("notes.md")));
            if let Some(BrowserEvent::DownloadRequested { outcome: DownloadOutcome::Asking(id), .. }) = ev {
                let saved =
                    on_view(this, cx, p, |v, _, cx| v.answer_download(id, DownloadDecision::SaveInto(into.clone()), cx));
                slog!("CASE B host answered SaveInto -> {saved:?}");
                sleep(cx, 1500).await;
                slog!("CASE B notes.md after: {:?}", file_text(&into.join("notes.md")));
                slog!("CASE B notes (1).md after: {:?}", file_text(&into.join("notes (1).md")));
            }

            // C. A runnable file, started by the host: asked, then refused unanswered.
            let m = mark(this, cx);
            on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/dl?name=setup.exe&body=MZ"), cx));
            let ev = wait_event(this, cx, p, m, 5_000, "exe download", is_download).await;
            slog!("CASE C setup.exe: {ev:?}");
            sleep(cx, 2600).await;
            slog!("CASE C setup.exe exists after the 2 s answer time: {}", into.join("setup.exe").exists());
            log_view(this, cx, p, "after the unanswered exe");

            // D. The same name twice.
            for body in ["one", "two"] {
                let m = mark(this, cx);
                on_view(this, cx, p, |v, _, cx| v.navigate(&c.local(&format!("/dl?name=report.txt&body={body}")), cx));
                let ev = wait_event(this, cx, p, m, 5_000, "report download", is_download).await;
                slog!("CASE D report.txt ({body}): {ev:?}");
                sleep(cx, 800).await;
            }
            sleep(cx, 700).await;
            slog!(
                "CASE D report.txt={:?} report (1).txt={:?}",
                file_text(&into.join("report.txt")),
                file_text(&into.join("report (1).txt"))
            );

            // E. A download that breaks off: the empty placeholder goes again.
            let m = mark(this, cx);
            on_view(this, cx, p, |v, _, cx| v.navigate(&c.local("/dl-cut"), cx));
            let ev = wait_event(this, cx, p, m, 5_000, "cut download", is_download).await;
            slog!("CASE E cut download: {ev:?}");
            let t0 = Instant::now();
            while into.join("cut.bin").exists() && t0.elapsed() < Duration::from_secs(5) {
                sleep(cx, 250).await;
            }
            slog!(
                "CASE E cut.bin exists after {} ms: {} (size {:?})",
                t0.elapsed().as_millis(),
                into.join("cut.bin").exists(),
                std::fs::metadata(into.join("cut.bin")).map(|m| m.len()).ok()
            );

            // F. A relative folder in the settings file is not used.
            let json = r#"{ "downloads": { "SaveInto": "relative\\dir" } }"#;
            let parsed = BrowserSettings::from_json(json).map(|s| s.downloads);
            slog!("CASE F settings {json} -> downloads {parsed:?}");
            let m = mark(this, cx);
            on_view(this, cx, p, |v, _, cx| {
                let s = BrowserSettings { downloads: DownloadBehavior::SaveInto(PathBuf::from("relative")), ..v.settings() };
                v.apply_settings(s, cx);
                v.navigate(&c.local("/dl?name=rel.txt&body=x"), cx);
            });
            let ev = wait_event(this, cx, p, m, 5_000, "relative folder download", is_download).await;
            slog!("CASE F download with SaveInto(\"relative\"): {ev:?}");
            sleep(cx, 500).await;
            list_folder(&into);
            shot(this, cx, "downloads").await;
            // Closing the view removes placeholders WebView2 never wrote to.
            let _ = this.update(cx, |d, cx| d.drop_pane(p, cx));
            sleep(cx, 500).await;
            slog!("CASE E cut.bin exists after the view closed: {}", into.join("cut.bin").exists());
            list_folder(&into);
        }

        // ---------------------------------------------------------- modal

        pub async fn modal(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            // 1. The modal is open first; a view is added a second later.
            let _ = this.update_in(cx, |d, w, cx| d.open_palette(w, cx));
            sleep(cx, 1000).await;
            let mut a = BrowserOptions::new(c.profile("Main"));
            a.start_url = Some(c.local("/color?bg=%2300c0ff"));
            let pa = add(this, cx, "Cyan", a, 0);
            created(this, cx, pa).await;
            loaded(this, cx, pa, 0, 10_000).await;
            sleep(cx, 800).await;
            let modal = this.read_with(cx, |d, _| d.layer.modal_open()).unwrap_or(false);
            slog!("modal_open={modal}");
            log_view(this, cx, pa, "view added after the modal opened");
            log_windows(this, cx, "modal open, view added after it");
            shot(this, cx, "modal-added-view").await;
            let _ = this.update_in(cx, |d, w, cx| d.close_palette(w, cx));
            let t0 = Instant::now();
            wait_until(this, cx, 3_000, "cyan shown after the modal", move |d, cx| {
                d.view(pa).is_some_and(|v| v.read(cx).is_native_visible())
            })
            .await;
            slog!("shown {} ms after the modal closed", t0.elapsed().as_millis());

            // 2. A shown view, then the modal, then a second view (the layout
            // changes under the modal).
            let _ = this.update_in(cx, |d, w, cx| d.open_palette(w, cx));
            wait_until(this, cx, 3_000, "cyan swapped for its snapshot", move |d, cx| {
                d.view(pa).is_some_and(|v| !v.read(cx).is_native_visible())
            })
            .await;
            sleep(cx, 600).await;
            let mut b = BrowserOptions::new(c.profile("Main"));
            b.start_url = Some(c.local("/color?bg=%23ff00ff"));
            let pb = add(this, cx, "Magenta", b, 0);
            created(this, cx, pb).await;
            loaded(this, cx, pb, 0, 10_000).await;
            sleep(cx, 800).await;
            log_view(this, cx, pa, "first view, second modal");
            log_view(this, cx, pb, "second view, added under the modal");
            log_windows(this, cx, "second modal");
            shot(this, cx, "modal-added-view-2").await;
            let _ = this.update_in(cx, |d, w, cx| d.close_palette(w, cx));
            wait_until(this, cx, 3_000, "both shown after the modal", move |d, cx| {
                [pa, pb].iter().all(|&p| d.view(p).is_some_and(|v| v.read(cx).is_native_visible()))
            })
            .await;
            sleep(cx, 300).await;
            log_windows(this, cx, "modal closed");
            shot(this, cx, "modal-closed").await;
        }

        // ---------------------------------------------------------- menu

        pub async fn menu(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            let mut a = BrowserOptions::new(c.profile("Main"));
            a.start_url = Some(c.local("/color?bg=%23ffffff"));
            let pa = add(this, cx, "A (white)", a, 0);
            created(this, cx, pa).await;
            loaded(this, cx, pa, 0, 10_000).await;
            let mut b = BrowserOptions::new(c.profile("Main"));
            b.start_url = Some(c.local("/color?bg=%23ff00ff"));
            let pb = add(this, cx, "B (magenta)", b, 1);
            section(this, cx, 1);
            created(this, cx, pb).await;
            loaded(this, cx, pb, 0, 10_000).await;
            section(this, cx, 0);
            sleep(cx, 500).await;
            log_windows(this, cx, "section 1, no menu");

            on_view(this, cx, pa, |v, w, cx| v.open_menu(w, cx));
            sleep(cx, 400).await;
            log_windows(this, cx, "section 1, A's menu open");
            section(this, cx, 1);
            sleep(cx, 600).await;
            slog!("A's menu open after the switch: {:?}", read_view(this, cx, pa, |v| v.is_menu_open()));
            log_windows(this, cx, "section 2 after switching with A's menu open");
            shot(this, cx, "menu-section-switch").await;

            section(this, cx, 0);
            sleep(cx, 400).await;
            on_view(this, cx, pa, |v, w, cx| v.open_menu(w, cx));
            sleep(cx, 400).await;
            log_windows(this, cx, "A's menu open again");
            let _ = this.update(cx, |d, cx| d.drop_pane(pa, cx));
            sleep(cx, 300).await;
            log_windows(this, cx, "right after dropping A with its menu open");
            section(this, cx, 1);
            sleep(cx, 600).await;
            log_windows(this, cx, "section 2 after dropping A");
            log_view(this, cx, pb, "B");
            shot(this, cx, "menu-after-drop").await;
        }

        // ---------------------------------------------------------- close

        pub async fn close(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            let mut a = BrowserOptions::new(c.profile("Main"));
            a.start_url = Some(c.local("/close"));
            let pa = add(this, cx, "Closes itself", a, 0);
            created(this, cx, pa).await;
            let closed = wait_event(this, cx, pa, 0, 5_000, "closed event", |e| matches!(e, BrowserEvent::Closed)).await;
            slog!("first page called window.close(): event={closed:?}");
            sleep(cx, 500).await;
            log_view(this, cx, pa, "after window.close on the first page");
            log_windows(this, cx, "after window.close on the first page");
            shot(this, cx, "close").await;

            let m = mark(this, cx);
            let t0 = Instant::now();
            let sent = on_view(this, cx, pa, |v, _, cx| v.load_url("https://example.com/", cx));
            slog!("load_url on the closed view -> {sent:?}");
            let again = wait_event(this, cx, pa, m, 25_000, "created again", |e| {
                matches!(e, BrowserEvent::Created | BrowserEvent::CreationFailed(_))
            })
            .await;
            slog!("re-created after {} ms: {again:?}", t0.elapsed().as_millis());
            loaded(this, cx, pa, m, 15_000).await;
            sleep(cx, 400).await;
            log_view(this, cx, pa, "reopened");
            log_windows(this, cx, "reopened");
            shot(this, cx, "close-reopened").await;

            // With history, WebView2 ignores a script's window.close().
            let mut b = BrowserOptions::new(c.profile("Main"));
            b.start_url = Some(c.local("/start"));
            let pb = add(this, cx, "History", b, 0);
            created(this, cx, pb).await;
            loaded(this, cx, pb, 0, 10_000).await;
            let m = mark(this, cx);
            on_view(this, cx, pb, |v, _, cx| v.navigate(&c.local("/close"), cx));
            wait_event(this, cx, pb, m, 5_000, "close called", |e| matches!(e, BrowserEvent::TitleChanged(t) if t == "close called"))
                .await;
            sleep(cx, 600).await;
            log_view(this, cx, pb, "window.close with history");
            log_windows(this, cx, "end");
        }

        // ---------------------------------------------------------- lifecycle

        pub async fn lifecycle(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            log_windows(this, cx, "baseline");
            // A view dropped while it is being created, at several moments.
            for (i, delay) in [0u64, 120, 250, 400, 600].into_iter().enumerate() {
                let mut o = BrowserOptions::new(c.profile(&format!("L{i}")));
                o.start_url = Some(c.local("/start"));
                let p = add(this, cx, "Dropped while creating", o, 0);
                wait_until(this, cx, 5_000, "creating", move |d, cx| {
                    d.view(p).is_some_and(|v| *v.read(cx).state() == ViewState::Creating)
                })
                .await;
                sleep(cx, delay).await;
                let state = state_of(this, cx, p);
                let before = log_windows(this, cx, &format!("drop at +{delay} ms, before (state {state:?})")).len();
                let _ = this.update(cx, |d, cx| d.drop_pane(p, cx));
                sleep(cx, 50).await;
                let after_50 = log_windows(this, cx, &format!("drop at +{delay} ms, +50 ms")).len();
                sleep(cx, 1950).await;
                let after_2s = log_windows(this, cx, &format!("drop at +{delay} ms, +2 s")).len();
                slog!("CASE drop at +{delay} ms: state={state:?} wry windows before={before} +50ms={after_50} +2s={after_2s}");
            }
            // A creation that times out.
            let mut o = BrowserOptions::new(c.profile("LT"));
            o.start_url = Some(c.local("/start"));
            o.create_timeout = Duration::from_millis(150);
            let p = add(this, cx, "Times out", o, 0);
            let ev = wait_event(this, cx, p, 0, 5_000, "timeout", |e| {
                matches!(e, BrowserEvent::CreationFailed(_) | BrowserEvent::Created)
            })
            .await;
            sleep(cx, 1000).await;
            let n = log_windows(this, cx, "after a 150 ms creation timeout").len();
            slog!("CASE timeout: {ev:?} wry windows={n}");
            let _ = this.update(cx, |d, cx| d.drop_pane(p, cx));
            // A normal view, then closed.
            let mut o = BrowserOptions::new(c.profile("LN"));
            o.start_url = Some(c.local("/start"));
            let p = add(this, cx, "Normal", o, 0);
            created(this, cx, p).await;
            loaded(this, cx, p, 0, 10_000).await;
            log_windows(this, cx, "normal view open");
            let _ = this.update(cx, |d, cx| d.drop_pane(p, cx));
            sleep(cx, 300).await;
            let n = log_windows(this, cx, "normal view dropped").len();
            slog!("CASE normal close: wry windows={n}");
        }

        // ---------------------------------------------------------- certerr

        /// Navigate and wait for the completion of that navigation (not of
        /// the one it cancels).
        async fn open_and_wait(this: &This, cx: &mut Cx, pane: usize, url: &str, timeout_ms: u64) -> bool {
            let m = mark(this, cx);
            on_view(this, cx, pane, |v, _, cx| v.navigate(url, cx));
            let t0 = Instant::now();
            let wanted = url.to_string();
            loop {
                let done = this
                    .read_with(cx, |d, _| {
                        let events = d.events.borrow();
                        let start = events.iter().skip(m).position(|(i, e)| {
                            *i == pane && matches!(e, BrowserEvent::LoadingStarted(u) if *u == wanted)
                        });
                        start.is_some_and(|s| {
                            events.iter().skip(m + s).any(|(i, e)| *i == pane && matches!(e, BrowserEvent::LoadingFinished { .. }))
                        })
                    })
                    .unwrap_or(false);
                if done {
                    slog!("loaded {url} in {} ms", t0.elapsed().as_millis());
                    return true;
                }
                if t0.elapsed() > Duration::from_millis(timeout_ms) {
                    slog!("wait TIMEOUT loading {url} after {timeout_ms} ms");
                    return false;
                }
                sleep(cx, 40).await;
            }
        }

        pub async fn certerr(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            let mut o = BrowserOptions::new(c.profile("Cert"));
            o.start_url = Some(c.local("/start"));
            let p = add(this, cx, "Certificates", o, 0);
            if !created(this, cx, p).await {
                return;
            }
            loaded(this, cx, p, 0, 10_000).await;
            let urls = [
                "https://wrong.host.badssl.com/",
                "https://example.com/",
                "https://expired.badssl.com/",
                "https://self-signed.badssl.com/",
            ];
            for url in urls {
                open_and_wait(this, cx, p, url, 40_000).await;
                sleep(cx, 600).await;
                log_view(this, cx, p, url);
                if url.contains("expired") {
                    shot(this, cx, "certerr").await;
                }
            }
        }

        // ---------------------------------------------------------- site zoom

        pub async fn sitezoom(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            let mut o = BrowserOptions::new(c.profile("Zoom"));
            o.start_url = Some("https://example.com/".into());
            o.settings.site_zoom.insert("127.0.0.1".into(), 1.5);
            let p = add(this, cx, "Site zoom", o, 0);
            if !created(this, cx, p).await {
                return;
            }
            loaded(this, cx, p, 0, 20_000).await;
            sleep(cx, 400).await;
            log_view(this, cx, p, "example.com");
            for (label, reload) in [("navigate to 127.0.0.1 (site zoom 1.5)", false), ("reload", true)] {
                let m = mark(this, cx);
                on_view(this, cx, p, |v, _, cx| {
                    if reload {
                        v.reload(cx);
                    } else {
                        v.navigate(&c.local("/zoom"), cx);
                    }
                });
                loaded(this, cx, p, m, 10_000).await;
                sleep(cx, 800).await;
                let titles: Vec<String> = this
                    .read_with(cx, |d, _| {
                        d.events
                            .borrow()
                            .iter()
                            .skip(m)
                            .filter_map(|(i, e)| match e {
                                BrowserEvent::TitleChanged(t) if *i == p => Some(t.clone()),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                slog!("CASE {label}: page titles {titles:?}");
                log_view(this, cx, p, label);
            }
            shot(this, cx, "sitezoom").await;
            let m = mark(this, cx);
            on_view(this, cx, p, |v, _, cx| v.navigate("https://example.com/", cx));
            loaded(this, cx, p, m, 20_000).await;
            sleep(cx, 400).await;
            log_view(this, cx, p, "back on example.com");
        }

        // ---------------------------------------------------------- media

        const MEDIA_HOST: &str = "media.example";

        /// The folder the locked view shows, and a folder next to it that it
        /// must never reach.
        pub fn media_dirs(out: &std::path::Path) -> (PathBuf, PathBuf) {
            (out.join("media-files"), out.join("outside"))
        }

        /// What the page shows: the media element's state, the image size,
        /// the PDF embed.
        const PROBE: &str = "(() => { const m = document.querySelector('video, audio'); \
            const i = document.querySelector('img'); const e = document.querySelector('embed'); \
            return { type: document.contentType, \
            media: m ? { tag: m.tagName.toLowerCase(), paused: m.paused, t: Math.round(m.currentTime * 100) / 100, \
            ready: m.readyState, dur: isFinite(m.duration) ? Math.round(m.duration * 100) / 100 : String(m.duration), \
            w: m.videoWidth || 0, h: m.videoHeight || 0, err: m.error ? m.error.code : null, autoplay: m.autoplay, \
            muted: m.muted } : null, img: i ? { w: i.naturalWidth, h: i.naturalHeight } : null, \
            embed: e ? e.type : null }; })()";

        /// Run a script in the page through the test hook; its JSON result.
        async fn script(this: &This, cx: &mut Cx, pane: usize, js: &str) -> String {
            let Some(rx) = read_view(this, cx, pane, |v| v.run_script_for_test(js)).flatten() else {
                return "ERR no page".into();
            };
            let timer = cx.background_executor().timer(Duration::from_secs(5));
            match futures::future::select(rx, Box::pin(timer)).await {
                futures::future::Either::Left((Ok(Ok(json)), _)) => json,
                futures::future::Either::Left((Ok(Err(e)), _)) => format!("ERR {e}"),
                futures::future::Either::Left((Err(_), _)) => "ERR cancelled".into(),
                futures::future::Either::Right(_) => "ERR no answer within 5 s".into(),
            }
        }

        /// show_local and wait for the load to finish (or to be refused, or
        /// to turn into a download).
        async fn open_local(this: &This, cx: &mut Cx, pane: usize, rel: &str) -> String {
            let m = mark(this, cx);
            let t0 = Instant::now();
            let opened = on_view(this, cx, pane, |v, _, cx| v.show_local(rel, cx));
            if let Some(Err(refusal)) = &opened {
                return format!("refused before loading: {refusal:?}");
            }
            let ev = wait_event(this, cx, pane, m, 20_000, "local file", |e| {
                matches!(
                    e,
                    BrowserEvent::LoadingFinished { .. }
                        | BrowserEvent::DownloadRequested { .. }
                        | BrowserEvent::NavigationRefused { .. }
                )
            })
            .await;
            format!("{opened:?} -> {ev:?} after {} ms", t0.elapsed().as_millis())
        }

        /// The refusals, blocked requests, windows and downloads of `pane`
        /// since `from`.
        fn guarded(this: &This, cx: &mut Cx, pane: usize, from: usize) -> Vec<String> {
            this.read_with(cx, |d, _| {
                d.events
                    .borrow()
                    .iter()
                    .skip(from)
                    .filter(|(i, _)| *i == pane)
                    .filter_map(|(_, e)| match e {
                        BrowserEvent::RequestBlocked { url, reason } => Some(format!("blocked {url} ({reason:?})")),
                        BrowserEvent::NavigationRefused { url, reason } => Some(format!("refused {url} ({reason:?})")),
                        BrowserEvent::NewWindowRequested { url, .. } => Some(format!("NEW WINDOW {url}")),
                        BrowserEvent::DownloadRequested { request, outcome } => {
                            Some(format!("download {} -> {outcome:?}", request.url))
                        }
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
        }

        fn leak_hits(from: usize) -> Vec<String> {
            support::hits().into_iter().skip(from).filter(|h| h.starts_with("/leak")).collect()
        }

        /// Memory of the browser processes that use `folder` (one profile),
        /// read with PowerShell (Get-CimInstance for the command line,
        /// Get-Process for the sizes).
        fn memory_report(folder: &std::path::Path) -> Vec<String> {
            let ps = "$d=$env:WP_DIR; \
                $p=@(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | \
                Where-Object { $_.CommandLine -and $_.CommandLine.Contains($d) }); \
                $ws=0; $pr=0; foreach ($x in $p) { $g=Get-Process -Id $x.ProcessId -ErrorAction SilentlyContinue; \
                if (-not $g) { continue }; $ws+=$g.WorkingSet64; $pr+=$g.PrivateMemorySize64; \
                $t= if ($x.CommandLine -match '--type=([a-z-]+)') { $matches[1] } else { 'browser' }; \
                $u= if ($x.CommandLine -match '--utility-sub-type=([A-Za-z.]+)') { ' ' + $matches[1] } else { '' }; \
                '{0} {1}{2} working_set={3:N1}MB private={4:N1}MB' -f $x.ProcessId,$t,$u,($g.WorkingSet64/1MB),($g.PrivateMemorySize64/1MB) }; \
                'total processes={0} working_set={1:N1}MB private={2:N1}MB' -f $p.Count,($ws/1MB),($pr/1MB)";
            match std::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", ps])
                .env("WP_DIR", folder)
                .output()
            {
                Ok(out) => String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect(),
                Err(e) => vec![format!("powershell did not start: {e}")],
            }
        }

        /// Requests a scriptable page could use to send a file somewhere. Run
        /// through the test hook (a locked view runs no page script); the
        /// results land in `window.__leak`.
        fn leak_script(port: u16, tag: &str) -> String {
            "(() => { const base = 'http://127.0.0.1:PORT/leak?TAG-'; const out = {}; window.__leak = out; \
              const note = (k, v) => { out[k] = v; }; \
              try { fetch(base + 'fetch').then(r => note('fetch', 'status ' + r.status), e => note('fetch', 'error ' + e.name)); } catch (e) { note('fetch', 'threw ' + e.name); } \
              try { const x = new XMLHttpRequest(); x.open('GET', base + 'xhr'); x.onload = () => note('xhr', 'status ' + x.status); x.onerror = () => note('xhr', 'error'); x.send(); } catch (e) { note('xhr', 'threw ' + e.name); } \
              try { const i = new Image(); i.onload = () => note('img', 'loaded'); i.onerror = () => note('img', 'error'); i.src = base + 'img'; } catch (e) { note('img', 'threw ' + e.name); } \
              try { note('beacon', navigator.sendBeacon(base + 'beacon', 'x')); } catch (e) { note('beacon', 'threw ' + e.name); } \
              try { const ws = new WebSocket('ws://127.0.0.1:PORT/leak?TAG-ws'); ws.onopen = () => note('ws', 'open'); ws.onerror = () => note('ws', 'error'); ws.onclose = e => note('ws_close', e.code); } catch (e) { note('ws', 'threw ' + e.name); } \
              try { const es = new EventSource(base + 'sse'); es.onopen = () => note('sse', 'open'); es.onerror = () => { note('sse', 'error'); es.close(); }; } catch (e) { note('sse', 'threw ' + e.name); } \
              try { const f = document.createElement('iframe'); f.src = base + 'iframe'; f.onload = () => note('iframe', 'load event'); document.documentElement.appendChild(f); } catch (e) { note('iframe', 'threw ' + e.name); } \
              try { const l = document.createElement('link'); l.rel = 'stylesheet'; l.href = base + 'css'; l.onload = () => note('css', 'loaded'); l.onerror = () => note('css', 'error'); document.documentElement.appendChild(l); } catch (e) { note('css', 'threw ' + e.name); } \
              try { const l = document.createElement('link'); l.rel = 'prefetch'; l.href = base + 'prefetch'; document.documentElement.appendChild(l); note('prefetch', 'added'); } catch (e) { note('prefetch', 'threw ' + e.name); } \
              try { navigator.serviceWorker.register('/sw.js').then(() => note('sw', 'registered'), e => note('sw', 'error ' + e.name)); } catch (e) { note('sw', 'threw ' + e.name); } \
              try { fetch('/notes.txt').then(r => note('same_host_text', 'status ' + r.status), e => note('same_host_text', 'error ' + e.name)); } catch (e) {} \
              try { fetch('/clip.mp4', { headers: { Range: 'bytes=0-15' } }).then(r => note('same_host_media', 'status ' + r.status), e => note('same_host_media', 'error ' + e.name)); } catch (e) {} \
              try { fetch('/..%5Coutside%5Coutside.png').then(r => note('traversal', 'status ' + r.status), e => note('traversal', 'error ' + e.name)); } catch (e) {} \
              try { const w = window.open(base + 'open'); note('open', w === null ? 'null' : 'a window'); } catch (e) { note('open', 'threw ' + e.name); } \
              try { const pc = new RTCPeerConnection({ iceServers: [{ urls: 'stun:127.0.0.1:PORT' }] }); pc.createDataChannel('x'); \
                pc.onicecandidate = e => { if (e.candidate) note('webrtc_candidates', (out.webrtc_candidates || 0) + 1); }; \
                pc.createOffer().then(o => pc.setLocalDescription(o)).then(() => note('webrtc', 'offer set'), e => note('webrtc', 'error ' + e.name)); window.__pc = pc; } \
              catch (e) { note('webrtc', 'threw ' + e.name); } \
              return 'started'; })()"
                .replace("PORT", &port.to_string())
                .replace("TAG", tag)
        }

        /// The leak script several times in a locked view, to see how steady
        /// the 403 filter is.
        pub async fn mediablock(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            let (folder, _) = media_dirs(&c.out);
            let mut o = BrowserOptions::new(c.profile("Media"));
            o.local = Some(LocalFolder::new(MEDIA_HOST, folder));
            o.settings.muted = true;
            let p = add(this, cx, "Local media (locked)", o, 0);
            if !created(this, cx, p).await {
                return;
            }
            for (i, file) in ["clip.mp4", "still.png", "tone.wav", "clip.mp4", "doc.pdf", "still.png"].into_iter().enumerate() {
                slog!("ROUND {i} {file}: {}", open_local(this, cx, p, file).await);
                sleep(cx, 1500).await;
                let tag = format!("r{i}");
                let hits_before = support::hits().len();
                let udp_before = support::udp_packets();
                let m = mark(this, cx);
                slog!("ROUND {i} script: {}", script(this, cx, p, &leak_script(c.port, &tag)).await);
                sleep(cx, 3000).await;
                let blocked: Vec<String> = guarded(this, cx, p, m)
                    .into_iter()
                    .filter_map(|l| l.split(&format!("{tag}-")).nth(1).map(|r| r.split(' ').next().unwrap_or("").to_string()))
                    .collect();
                let reached: Vec<String> = leak_hits(hits_before)
                    .into_iter()
                    .filter_map(|h| h.split(&format!("{tag}-")).nth(1).map(str::to_string))
                    .collect();
                slog!(
                    "ROUND {i} {file}: filter saw {blocked:?}; server got {reached:?}; udp datagrams {}",
                    support::udp_packets() - udp_before
                );
                slog!("ROUND {i} page: {}", script(this, cx, p, "JSON.stringify(window.__leak)").await);
                slog!("ROUND {i} probe: {}", script(this, cx, p, PROBE).await);
            }
        }

        pub async fn media(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            let (folder, _outside) = media_dirs(&c.out);
            let media_profile = c.profile("Media");
            let mut o = BrowserOptions::new(media_profile.clone());
            o.local = Some(LocalFolder::new(MEDIA_HOST, folder.clone()));
            // No sound on this machine; WebView2 still reports playback
            // (IsDocumentPlayingAudio is true while muted).
            o.settings.muted = true;
            let t0 = Instant::now();
            let p = add(this, cx, "Local media (locked)", o, 0);
            if !created(this, cx, p).await {
                log_view(this, cx, p, "creation failed");
                return;
            }
            slog!("locked view created in {} ms", t0.elapsed().as_millis());
            stall_report(this, cx, "creating the locked view");

            // 1. Video: the built-in player, as it comes up (it would autoplay;
            // the view pauses it while muted).
            slog!("VIDEO clip.mp4: {}", open_local(this, cx, p, "clip.mp4").await);
            for wait in [300u64, 1200] {
                sleep(cx, wait).await;
                let audio = read_view(this, cx, p, |v| v.is_playing_audio()).flatten();
                slog!("VIDEO probe +{wait} ms: {} playing_audio={audio:?}", script(this, cx, p, PROBE).await);
            }
            log_view(this, cx, p, "video");
            shot(this, cx, "media-video").await;
            stall_report(this, cx, "opening the video");
            let dir = media_profile.data_dir.clone();
            for line in cx.background_executor().spawn(async move { memory_report(&dir) }).await {
                slog!("MEMORY one locked view with the video: {line}");
            }
            // Start playback through the test hook (no user gesture).
            let asked = script(
                this,
                cx,
                p,
                "(() => { const v = document.querySelector('video'); window.__play = 'pending'; \
                 v.play().then(() => window.__play = 'playing', e => window.__play = 'refused ' + e.name); return 'asked'; })()",
            )
            .await;
            sleep(cx, 1500).await;
            let state = script(this, cx, p, "({ play: window.__play, t: document.querySelector('video').currentTime })").await;
            let audio = read_view(this, cx, p, |v| v.is_playing_audio()).flatten();
            slog!("VIDEO play() through the test hook: {asked} -> {state} playing_audio={audio:?}");
            sleep(cx, 1000).await;
            slog!("VIDEO probe 1 s later: {}", script(this, cx, p, PROBE).await);
            shot(this, cx, "media-video-playing").await;

            // The mute while a file loads, with the mute setting off: a
            // silent WAV, so nothing can sound even if the pause failed.
            on_view(this, cx, p, |v, _, cx| {
                let s = BrowserSettings { muted: false, ..v.settings() };
                v.apply_settings(s, cx);
            });
            slog!("QUIET setting muted=false, page muted now: {:?}", read_view(this, cx, p, |v| v.is_muted()).flatten());
            slog!("QUIET silence.wav: {}", open_local(this, cx, p, "silence.wav").await);
            for wait in [0u64, 300, 1200] {
                sleep(cx, wait).await;
                let muted = read_view(this, cx, p, |v| v.is_muted()).flatten();
                slog!("QUIET probe +{wait} ms: page_muted={muted:?} {}", script(this, cx, p, PROBE).await);
            }
            on_view(this, cx, p, |v, _, cx| {
                let s = BrowserSettings { muted: true, ..v.settings() };
                v.apply_settings(s, cx);
            });
            slog!("QUIET setting muted=true again, page muted now: {:?}", read_view(this, cx, p, |v| v.is_muted()).flatten());

            // What WebView2's own mapping does with hostile paths on the
            // virtual host (same-origin requests never reach the 403 filter).
            slog!("SAME HOST back to the video: {}", open_local(this, cx, p, "clip.mp4").await);
            let same = "(() => { window.__same = {}; const list = ['/clip.mp4', '/STILL.PNG', '/still.png.', '/still.png%20', \
                '/notes.txt', '/page.html', '/outside/outside.png', '/..%2Foutside%2Foutside.png', '/..%5Coutside%5Coutside.png', \
                '/%2e%2e%5Coutside%5Coutside.png', '/..%255Coutside%255Coutside.png', '/%5C..%5Coutside%5Coutside.png', \
                '/C:%5CWindows%5Cwin.ini', '/C%3A%5CWindows%5Cwin.ini', '/%5C%5Clocalhost%5CC%24%5CWindows%5Cwin.ini', \
                '/still.png::%24DATA', '/still.png%3A%3A%24DATA']; \
                for (const p of list) fetch(p).then(r => window.__same[p] = r.status, e => window.__same[p] = e.name); return list.length; })()";
            script(this, cx, p, same).await;
            sleep(cx, 1500).await;
            slog!("SAME HOST fetch results: {}", script(this, cx, p, "JSON.stringify(window.__same)").await);

            // The response headers the virtual host sends (caching).
            script(
                this,
                cx,
                p,
                "(() => { window.__h = 'pending'; fetch('/still.png').then(r => { window.__h = r.status + ' ' + \
                 [...r.headers].map(([k, v]) => k + ': ' + v).join('; '); }, e => window.__h = 'error ' + e.name); return 1; })()",
            )
            .await;
            sleep(cx, 600).await;
            slog!("HEADERS of https://{MEDIA_HOST}/still.png: {}", script(this, cx, p, "window.__h").await);

            // 2. Requests that would send a file away, from the video page.
            let hits_before = support::hits().len();
            let udp_before = support::udp_packets();
            let m = mark(this, cx);
            slog!("LEAK script in the locked view: {}", script(this, cx, p, &leak_script(c.port, "locked")).await);
            sleep(cx, 3500).await;
            slog!("LEAK results in the page: {}", script(this, cx, p, "JSON.stringify(window.__leak)").await);
            slog!("LEAK requests the server received: {:?}", leak_hits(hits_before));
            slog!("LEAK udp datagrams received: {}", support::udp_packets() - udp_before);
            for line in guarded(this, cx, p, m) {
                slog!("LEAK guard: {line}");
            }
            // Top-level moves away: by script, by a form.
            let m = mark(this, cx);
            let hits_before = support::hits().len();
            let nav = format!("location.href = 'http://127.0.0.1:{}/leak?locked-nav'; 'moved'", c.port);
            slog!("LEAK script navigation: {}", script(this, cx, p, &nav).await);
            sleep(cx, 800).await;
            let form = format!(
                "(() => {{ const f = document.createElement('form'); f.method = 'POST'; \
                 f.action = 'http://127.0.0.1:{}/leak?locked-form'; document.documentElement.appendChild(f); f.submit(); return 'submitted'; }})()",
                c.port
            );
            slog!("LEAK form post: {}", script(this, cx, p, &form).await);
            sleep(cx, 1200).await;
            slog!("LEAK navigation requests the server received: {:?}", leak_hits(hits_before));
            for line in guarded(this, cx, p, m) {
                slog!("LEAK guard: {line}");
            }
            log_view(this, cx, p, "after the leak tries");

            // Page script is off: a script element added to the page does not
            // run (the hook itself runs, as WebView2 documents).
            let js = "(() => { window.__ran = false; const s = document.createElement('script'); \
                s.textContent = 'window.__ran = true'; document.documentElement.appendChild(s); \
                const i = document.createElement('img'); i.setAttribute('onerror', 'window.__handler = true'); \
                i.src = 'data:,x'; document.documentElement.appendChild(i); return 'added'; })()";
            script(this, cx, p, js).await;
            sleep(cx, 500).await;
            slog!("SCRIPT OFF in the locked view: {}", script(this, cx, p, "({ script_ran: window.__ran, handler_ran: window.__handler === true })").await);
            // A download (a link with the download attribute): refused.
            let m = mark(this, cx);
            let js = "(() => { const a = document.createElement('a'); a.href = '/clip.mp4'; a.download = 'copy.mp4'; \
                document.documentElement.appendChild(a); a.click(); return 'clicked'; })()";
            slog!("DOWNLOAD in the locked view: {}", script(this, cx, p, js).await);
            wait_event(this, cx, p, m, 5_000, "download", |e| matches!(e, BrowserEvent::DownloadRequested { .. })).await;
            for line in guarded(this, cx, p, m) {
                slog!("DOWNLOAD guard: {line}");
            }

            // 3. Every allowed type: does it play or show?
            for name in [
                "clip.webm", "clip.m4v", "clip.mov", "clip.mkv", "clip-vp9.mkv", "tone.mp3", "tone.m4a", "tone.aac",
                "tone.flac", "tone.ogg", "tone.opus", "still.jpg", "anim.gif", "still.webp", "still.bmp", "still.avif",
            ] {
                if !folder.join(name).exists() {
                    slog!("FORMAT {name}: no file (not made)");
                    continue;
                }
                let m = mark(this, cx);
                let opened = open_local(this, cx, p, name).await;
                sleep(cx, 900).await;
                slog!("FORMAT {name}: {opened}");
                slog!("FORMAT {name} probe: {}", script(this, cx, p, PROBE).await);
                for line in guarded(this, cx, p, m) {
                    slog!("FORMAT {name} guard: {line}");
                }
            }

            // 4. Audio, as it comes up.
            slog!("AUDIO tone.wav: {}", open_local(this, cx, p, "tone.wav").await);
            for wait in [300u64, 1200] {
                sleep(cx, wait).await;
                let audio = read_view(this, cx, p, |v| v.is_playing_audio()).flatten();
                slog!("AUDIO probe +{wait} ms: {} playing_audio={audio:?}", script(this, cx, p, PROBE).await);
            }
            shot(this, cx, "media-audio").await;

            // 5. Image, a Japanese name with a space, # and %, a PDF.
            slog!("IMAGE still.png: {}", open_local(this, cx, p, "still.png").await);
            sleep(cx, 500).await;
            slog!("IMAGE probe: {}", script(this, cx, p, PROBE).await);
            shot(this, cx, "media-image").await;
            let name = "テスト 動画 #1 100%.mp4";
            slog!("NAME {name:?}: {}", open_local(this, cx, p, name).await);
            sleep(cx, 1200).await;
            slog!("NAME probe: {}", script(this, cx, p, PROBE).await);
            log_view(this, cx, p, "japanese name");
            shot(this, cx, "media-name").await;
            let m = mark(this, cx);
            slog!("PDF doc.pdf: {}", open_local(this, cx, p, "doc.pdf").await);
            sleep(cx, 2000).await;
            slog!("PDF probe: {}", script(this, cx, p, PROBE).await);
            for line in guarded(this, cx, p, m) {
                slog!("PDF guard: {line}");
            }
            shot(this, cx, "media-pdf").await;
            let m = mark(this, cx);
            let hits_before = support::hits().len();
            slog!("PDF hostile.pdf: {}", open_local(this, cx, p, "hostile.pdf").await);
            sleep(cx, 3000).await;
            slog!("PDF hostile probe: {}", script(this, cx, p, PROBE).await);
            slog!("PDF hostile requests the server received: {:?}", leak_hits(hits_before));
            for line in guarded(this, cx, p, m) {
                slog!("PDF hostile guard: {line}");
            }

            // 6. Refused: scriptable files, paths out of the folder, sites.
            let hits_before = support::hits().len();
            for name in ["page.html", "pic.svg", "notes.txt"] {
                let m = mark(this, cx);
                let by_path = on_view(this, cx, p, |v, _, cx| v.show_local(name, cx));
                let url = format!("https://{MEDIA_HOST}/{name}");
                let by_url = on_view(this, cx, p, |v, _, cx| v.load_url(&url, cx));
                slog!("REFUSED {name}: show_local -> {by_path:?}, load_url -> {by_url:?}");
                if name == "page.html" {
                    sleep(cx, 400).await;
                    shot(this, cx, "media-refused-html").await;
                }
                // The same file reached by a page script navigation.
                let js = format!("location.href = '{url}'; 'moved'");
                script(this, cx, p, &js).await;
                sleep(cx, 800).await;
                for line in guarded(this, cx, p, m) {
                    slog!("REFUSED {name} guard: {line}");
                }
            }
            slog!("REFUSED files: requests the server received: {:?}", leak_hits(hits_before));
            log_view(this, cx, p, "after the refused files");
            for path in [
                "../outside/outside.png",
                "..\\outside\\outside.png",
                "media-files/../../outside/outside.png",
                "C:\\Windows\\Web\\Wallpaper\\Windows\\img0.jpg",
                "C:/Windows/Web/Wallpaper/Windows/img0.jpg",
                "\\\\localhost\\C$\\Windows\\Web\\Wallpaper\\Windows\\img0.jpg",
                "\\\\?\\C:\\Windows\\Web\\Wallpaper\\Windows\\img0.jpg",
                "/outside.png",
                "still.png:hidden.png",
                "still.png.",
                "CON.mp4",
            ] {
                let r = on_view(this, cx, p, |v, _, cx| v.show_local(path, cx));
                slog!("TRAVERSAL show_local({path:?}) -> {r:?}");
            }
            shot(this, cx, "media-refused-path").await;
            let m = mark(this, cx);
            for url in [
                format!("https://{MEDIA_HOST}/..%2Foutside%2Foutside.png"),
                format!("https://{MEDIA_HOST}/..%5Coutside%5Coutside.png"),
                format!("https://{MEDIA_HOST}/%2e%2e/outside/outside.png"),
                format!("https://{MEDIA_HOST}/C%3A%5CWindows%5Cwin.ini"),
            ] {
                let r = on_view(this, cx, p, |v, _, cx| v.load_url(&url, cx));
                slog!("TRAVERSAL load_url({url}) -> {r:?}");
                // By a page script, so it reaches WebView2's navigation event.
                let js = format!("location.href = '{url}'; 'moved'");
                script(this, cx, p, &js).await;
                sleep(cx, 900).await;
                log_view(this, cx, p, &format!("after the script navigation to {url}"));
            }
            for line in guarded(this, cx, p, m) {
                slog!("TRAVERSAL guard: {line}");
            }
            slog!("IMAGE again in the locked view: {}", open_local(this, cx, p, "still.png").await);
            let m = mark(this, cx);
            let r = on_view(this, cx, p, |v, _, cx| v.load_url("https://example.com/", cx));
            slog!("SITE load_url(https://example.com/) -> {r:?}");
            let r = on_view(this, cx, p, |v, _, cx| v.navigate("www.wikipedia.org", cx));
            slog!("SITE navigate(www.wikipedia.org) -> {r:?}");
            let r = on_view(this, cx, p, |v, _, cx| v.load_url(&format!("http://{MEDIA_HOST}/still.png"), cx));
            slog!("SITE load_url(http://{MEDIA_HOST}/still.png) -> {r:?}");
            sleep(cx, 400).await;
            for line in guarded(this, cx, p, m) {
                slog!("SITE guard: {line}");
            }
            log_view(this, cx, p, "after the outside sites");
            shot(this, cx, "media-refused-site").await;

            // 7. Normal views must not reach the virtual host: one in the
            // same profile (same browser, same cache), one in another.
            let mut normal = Vec::new();
            for (label, profile) in [("same profile", media_profile.clone()), ("another profile", c.profile("Main"))] {
                let mut o = BrowserOptions::new(profile);
                o.start_url = Some(c.local("/start"));
                o.settings.muted = true;
                // The control below must not leave its page through window.open.
                o.new_window = NewWindowAction::Ignore;
                let q = add(this, cx, &format!("Normal view, {label}"), o, 0);
                if !created(this, cx, q).await {
                    continue;
                }
                loaded(this, cx, q, 0, 10_000).await;
                for url in [format!("https://{MEDIA_HOST}/still.png"), format!("http://{MEDIA_HOST}/still.png")] {
                    let m = mark(this, cx);
                    let r = on_view(this, cx, q, |v, _, cx| v.load_url(&url, cx));
                    let done = wait_event(this, cx, q, m, 15_000, "isolation load", |e| {
                        matches!(e, BrowserEvent::LoadingFinished { .. })
                    })
                    .await;
                    sleep(cx, 300).await;
                    slog!("ISOLATION {label}: load_url({url}) -> {r:?} -> {done:?}");
                    slog!("ISOLATION {label} probe: {}", script(this, cx, q, PROBE).await);
                    log_view(this, cx, q, &format!("isolation {label} {url}"));
                }
                let m = mark(this, cx);
                on_view(this, cx, q, |v, _, cx| v.navigate(&c.local(&format!("/probe-local?host={MEDIA_HOST}")), cx));
                let probe = wait_event(this, cx, q, m, 15_000, "probe title", |e| {
                    matches!(e, BrowserEvent::TitleChanged(t) if t.matches('=').count() >= 3)
                })
                .await;
                slog!("ISOLATION {label}: a normal page reading https://{MEDIA_HOST}/still.png -> {probe:?}");
                normal.push(q);
            }
            shot(this, cx, "media-isolation").await;
            // A service worker of a normal page in the locked view's profile.
            if let Some(&q) = normal.first() {
                let m = mark(this, cx);
                on_view(this, cx, q, |v, _, cx| v.navigate(&c.local(&format!("/sw-probe?host={MEDIA_HOST}")), cx));
                let sw = wait_event(this, cx, q, m, 15_000, "service worker probe", |e| {
                    matches!(e, BrowserEvent::TitleChanged(t) if t.starts_with("sw ") && (t.contains("failed") || t.matches('=').count() >= 3))
                })
                .await;
                slog!("ISOLATION same profile: a service worker reading https://{MEDIA_HOST}/ -> {sw:?}");
            }
            // The same page in a normal view: its script runs.
            if let Some(&q) = normal.first() {
                let js = "(() => { window.__ran = false; const s = document.createElement('script'); \
                    s.textContent = 'window.__ran = true'; document.documentElement.appendChild(s); return window.__ran; })()";
                slog!("SCRIPT ON in a normal view (control): {}", script(this, cx, q, js).await);
            }

            // 8. Control: the same leak script from a normal page reaches the
            // server, so the locked result above means something.
            if let Some(&q) = normal.first() {
                let m = mark(this, cx);
                on_view(this, cx, q, |v, _, cx| v.navigate(&c.local("/start"), cx));
                loaded(this, cx, q, m, 10_000).await;
                let hits_before = support::hits().len();
                let udp_before = support::udp_packets();
                slog!("CONTROL leak script in a normal view: {}", script(this, cx, q, &leak_script(c.port, "control")).await);
                sleep(cx, 3500).await;
                slog!("CONTROL results in the page: {}", script(this, cx, q, "JSON.stringify(window.__leak)").await);
                slog!("CONTROL requests the server received: {:?}", leak_hits(hits_before));
                slog!("CONTROL udp datagrams received: {}", support::udp_packets() - udp_before);
            }
            log_windows(this, cx, "end of media");
            stall_report(this, cx, "the media scenario");
        }

        // ---------------------------------------------------------- light

        /// What `/light` keeps: the mark a reload would change, scroll, the
        /// field, the video and the tone.
        const LIGHT_STATE: &str = "(() => { const v = document.getElementById('v'), a = document.getElementById('a'), \
            t = document.getElementById('t'); return { mark: window.__mark, y: Math.round(scrollY), text: t.value, \
            caret: t.selectionStart, video: { paused: v.paused, t: Math.round(v.currentTime * 100) / 100, ready: v.readyState, \
            w: v.videoWidth }, audio: { paused: a.paused, t: Math.round(a.currentTime * 100) / 100, err: window.__aerr || null }, \
            loads: performance.getEntriesByType('navigation').length, seen: document.visibilityState }; })()";

        /// The state that must survive, without what moves by itself.
        fn kept(state: &str) -> String {
            let v: serde_json::Value = serde_json::from_str(state).unwrap_or_default();
            format!(
                "mark={} y={} text={} caret={} video_paused={} video_t={} video_ready={} loads={}",
                v["mark"], v["y"], v["text"], v["caret"], v["video"]["paused"], v["video"]["t"], v["video"]["ready"], v["loads"]
            )
        }

        fn suspend_answers(this: &This, cx: &mut Cx, pane: usize, from: usize) -> Vec<Result<bool, String>> {
            this.read_with(cx, |d, _| {
                d.events
                    .borrow()
                    .iter()
                    .skip(from)
                    .filter_map(|(p, e)| match e {
                        BrowserEvent::Suspended(r) if *p == pane => Some(r.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
        }

        /// The rest of the view now: shown, suspended, memory target,
        /// refusals, next try, sound.
        fn rest_line(this: &This, cx: &mut Cx, pane: usize) -> String {
            read_view(this, cx, pane, |v| {
                format!(
                    "shown={} suspended={} memory_low={:?} refusals={} next_try={:?} playing_audio={:?}",
                    v.is_native_visible(),
                    v.is_suspended(),
                    v.is_memory_low(),
                    v.suspend_refusals(),
                    v.next_suspend_try(),
                    v.is_playing_audio()
                )
            })
            .unwrap_or_default()
        }

        /// Hide the page (another section) and wait until it is hidden.
        async fn hide_page(this: &This, cx: &mut Cx, pane: usize) {
            section(this, cx, 1);
            wait_until(this, cx, 2_000, "hidden", move |d, cx| d.view(pane).is_some_and(|v| !v.read(cx).is_native_visible()))
                .await;
        }

        /// Show the page again; how long until it is shown, and until the
        /// page draws an animation frame again.
        async fn show_page(this: &This, cx: &mut Cx, pane: usize) -> (u128, Option<u128>) {
            let raf: i64 = script(this, cx, pane, "window.__raf").await.parse().unwrap_or(-1);
            let t0 = Instant::now();
            section(this, cx, 0);
            wait_until(this, cx, 2_000, "shown", move |d, cx| d.view(pane).is_some_and(|v| v.read(cx).is_native_visible()))
                .await;
            let shown = t0.elapsed().as_millis();
            while t0.elapsed() < Duration::from_secs(3) {
                let now: i64 = script(this, cx, pane, "window.__raf").await.parse().unwrap_or(-1);
                if now > raf {
                    return (shown, Some(t0.elapsed().as_millis()));
                }
                sleep(cx, 5).await;
            }
            (shown, None)
        }

        /// Lane web-light: a page that is not on screen holds a low memory
        /// target at once, is suspended after its time, is tried again when
        /// it refuses, and comes back as it was. The view is muted: the tone
        /// plays (WebView2 says so) but nothing is heard.
        pub async fn light(this: &This, cx: &mut Cx) {
            let c = cfg(this, cx);
            let mut o = BrowserOptions::new(c.profile("Light"));
            o.start_url = Some(c.local("/light"));
            o.settings.suspend_after_secs = 2;
            o.settings.muted = true;
            let p = add(this, cx, "Light", o.clone(), 0);
            let _ = this.update(cx, |d, _| d.sections.push(Vec::new()));
            if !created(this, cx, p).await {
                return;
            }
            loaded(this, cx, p, 0, 20_000).await;
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_secs(8) && script(this, cx, p, "window.__video || ''").await != "\"ready\"" {
                sleep(cx, 100).await;
            }
            slog!("video recorded in the page after {} ms", t0.elapsed().as_millis());
            // Scroll, half a word typed, the video played a little and paused.
            let set = "(() => { scrollTo(0, 1234); const t = document.getElementById('t'); t.value = 'half-typ'; \
                t.setSelectionRange(8, 8); document.getElementById('v').play().catch(e => window.__verr = e.name); return 'set'; })()";
            slog!("set state: {}", script(this, cx, p, set).await);
            sleep(cx, 900).await;
            slog!("pause video: {}", script(this, cx, p, "(() => { const v = document.getElementById('v'); v.pause(); return [v.currentTime, window.__verr || null]; })()").await);
            sleep(cx, 300).await;
            let before = script(this, cx, p, LIGHT_STATE).await;
            slog!("STATE before: {before}");
            slog!("REST shown: {}", rest_line(this, cx, p));

            // 1. A quiet page, three times: low at once, suspended after 2 s,
            // back as it was.
            for round in 1..=3 {
                let m = mark(this, cx);
                hide_page(this, cx, p).await;
                sleep(cx, 100).await;
                slog!("REST quiet {round}, 100 ms after hiding: {}", rest_line(this, cx, p));
                wait_until(this, cx, 8_000, "a suspend answer", move |d, _| {
                    d.events.borrow().iter().skip(m).any(|(q, e)| *q == p && matches!(e, BrowserEvent::Suspended(_)))
                })
                .await;
                slog!("CASE quiet {round}: answers={:?}", suspend_answers(this, cx, p, m));
                sleep(cx, 1500).await;
                slog!("REST quiet {round}, suspended: {}", rest_line(this, cx, p));
                let (shown, frame) = show_page(this, cx, p).await;
                sleep(cx, 300).await;
                let after = script(this, cx, p, LIGHT_STATE).await;
                slog!("REST quiet {round}, shown again: {}", rest_line(this, cx, p));
                slog!(
                    "CASE quiet {round} back: shown after {shown} ms, first animation frame after {frame:?} ms, state kept={}",
                    kept(&before) == kept(&after)
                );
                slog!("STATE after {round}: {after}");
            }

            // 2. Hidden without a suspend (suspend time 0): the low target
            // alone, and how quickly the page comes back from it.
            let mut never = o.settings.clone();
            never.suspend_after_secs = 0;
            on_view(this, cx, p, |v, _, cx| v.apply_settings(never.clone(), cx));
            for round in 1..=3 {
                hide_page(this, cx, p).await;
                sleep(cx, 4000).await;
                slog!("REST low only {round}, hidden 4 s: {}", rest_line(this, cx, p));
                let (shown, frame) = show_page(this, cx, p).await;
                slog!("CASE low only {round} back: shown after {shown} ms, first animation frame after {frame:?} ms");
            }
            on_view(this, cx, p, |v, _, cx| v.apply_settings(o.settings.clone(), cx));

            // 3. A page playing sound, in a muted view (the 440 Hz tone) and
            // in a view that is not muted (the 30 Hz tone nobody hears):
            // what WebView2 answers, whether it is tried again, whether the
            // sound goes on while hidden and after the page is back.
            for (id, muted) in [("a", true), ("q", false)] {
                let mut s = o.settings.clone();
                s.muted = muted;
                on_view(this, cx, p, |v, _, cx| v.apply_settings(s.clone(), cx));
                let label = format!("sound {id} muted={muted}");
                let time = format!("document.getElementById('{id}').currentTime");
                let play = format!("(() => {{ document.getElementById('{id}').play().catch(e => window.__aerr = e.name); return 'asked'; }})()");
                slog!("{label}: play: {}", script(this, cx, p, &play).await);
                sleep(cx, 1200).await;
                slog!("{label}: REST playing, shown: {}", rest_line(this, cx, p));
                let m = mark(this, cx);
                hide_page(this, cx, p).await;
                let t1 = script(this, cx, p, &time).await;
                sleep(cx, 1000).await;
                let t2 = script(this, cx, p, &time).await;
                slog!("{label}: tone time {t1} -> {t2} a second later (hidden, not suspended yet) | {}", rest_line(this, cx, p));
                for n in 1..=3 {
                    let got = wait_until(this, cx, 12_000, "a suspend answer", move |d, _| {
                        d.events.borrow().iter().skip(m).filter(|(q, e)| *q == p && matches!(e, BrowserEvent::Suspended(_))).count()
                            >= n
                    })
                    .await;
                    let answers = suspend_answers(this, cx, p, m);
                    slog!("{label}: answer {n}: {:?} | {}", answers.last(), rest_line(this, cx, p));
                    let t1 = script(this, cx, p, &time).await;
                    sleep(cx, 1000).await;
                    let t2 = script(this, cx, p, &time).await;
                    slog!("{label}: tone time {t1} -> {t2} a second later (hidden)");
                    if !got || matches!(answers.last(), Some(Ok(true))) {
                        break;
                    }
                }
                let (shown, frame) = show_page(this, cx, p).await;
                sleep(cx, 500).await;
                let t1 = script(this, cx, p, &time).await;
                sleep(cx, 1000).await;
                let t2 = script(this, cx, p, &time).await;
                let after = script(this, cx, p, LIGHT_STATE).await;
                slog!(
                    "{label}: back after {shown} ms (frame {frame:?} ms), tone time {t1} -> {t2}, {} | state kept={}",
                    rest_line(this, cx, p),
                    kept(&before) == kept(&after)
                );
                slog!("{label}: STATE back: {after}");
                let stop = format!("(() => {{ const e = document.getElementById('{id}'); e.pause(); return e.paused; }})()");
                slog!("{label}: stopped: {}", script(this, cx, p, &stop).await);
            }
            on_view(this, cx, p, |v, _, cx| v.apply_settings(o.settings.clone(), cx));
            slog!("REST end: {}", rest_line(this, cx, p));
            stall_report(this, cx, "the light scenario");
        }
    }
}
