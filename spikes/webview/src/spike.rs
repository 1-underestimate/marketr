//! The spike window: a small tiling shell (title bar, activity bar, sidebar, rounded pane
//! cards with gaps) whose panes are either native GPUI content or embedded WebView2 pages,
//! plus self-driving scenarios that change the layout on timers and log what happens.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::component::{
    ActiveTheme as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use gpui_webview::WebView;
use wry::{
    MemoryUsageLevel, PageLoadEvent, ProxyConfig, ProxyEndpoint, WebContext, WebViewBuilder,
    WebViewExtWindows as _,
};

use crate::{
    capture::{Capture, Mode, Probe, Req},
    log, pages, slog, win,
    wv::{self, Slot},
};

gpui_kit::actions!(spike, [CommandPalette]);

const GAP: f32 = 8.;
const RADIUS: f32 = 10.;
const HEADER: f32 = 26.;
const BG: u32 = 0x101014;
const CARD: u32 = 0x1c1c22;
const BORDER: u32 = 0x34343c;
const FG: u32 = 0xd8d8e0;
const MUTED: u32 = 0x8a8a96;
const ACCENT: u32 = 0xff8a3d;
const GREEN: u32 = 0x00c853;

// ---------------------------------------------------------------- config

pub struct Config {
    pub scenario: String,
    pub out_dir: PathBuf,
    pub web: usize,
    pub defer: bool,
    pub dcomp_on: bool,
    pub hold_s: u64,
    pub tag: String,
    pub urls: Vec<String>,
}

impl Config {
    pub fn from_args() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
        let has = |k: &str| args.iter().any(|a| a == k);
        let scenario = get("--scenario")
            .or_else(|| std::env::var("SPIKE_SCENARIO").ok())
            .unwrap_or_else(|| "embed".into());
        let tag = get("--tag").unwrap_or_default();
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out");
        let out_dir = base.join(if tag.is_empty() { scenario.clone() } else { format!("{scenario}-{tag}") });
        let urls = get("--urls")
            .map(|s| s.split(',').map(String::from).collect())
            .unwrap_or_else(|| {
                ["https://example.com", "https://excalidraw.com", "https://x.com", "https://www.tiktok.com"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect()
            });
        Self {
            scenario,
            out_dir,
            web: get("--web").and_then(|s| s.parse().ok()).unwrap_or(4),
            defer: has("--defer"),
            dcomp_on: has("--dcomp-on") || std::env::var("SPIKE_DCOMP_ON").is_ok(),
            hold_s: get("--hold").and_then(|s| s.parse().ok()).unwrap_or(0),
            tag,
            urls,
        }
    }

    pub fn log_path(&self) -> PathBuf {
        self.out_dir.join("run.log")
    }
}

// ---------------------------------------------------------------- layout model

#[derive(Clone, Debug)]
pub enum Node {
    Leaf(usize),
    Split { h: bool, ratio: f32, a: Box<Node>, b: Box<Node> },
}

fn leaf(i: usize) -> Node {
    Node::Leaf(i)
}
fn hs(ratio: f32, a: Node, b: Node) -> Node {
    Node::Split { h: true, ratio, a: Box::new(a), b: Box::new(b) }
}
fn vs(ratio: f32, a: Node, b: Node) -> Node {
    Node::Split { h: false, ratio, a: Box::new(a), b: Box::new(b) }
}

fn leaves(n: &Node, out: &mut Vec<usize>) {
    match n {
        Node::Leaf(i) => out.push(*i),
        Node::Split { a, b, .. } => {
            leaves(a, out);
            leaves(b, out);
        }
    }
}

// ---------------------------------------------------------------- panes

#[derive(Default, Clone)]
pub struct WebOpts {
    pub probe: bool,
    pub profile: Option<String>,
    pub proxy: Option<u16>,
    pub ipc: bool,
    pub rounded: bool,
    pub inset: f32,
    pub no_web_messages: bool,
    pub accel: bool,
}

type RegionKey = (i32, i32, i32, Vec<[i32; 4]>);

/// What the region code needs about one web pane.
#[derive(Clone)]
struct RegionTarget {
    host: isize,
    measured: Rc<Cell<Bounds<Pixels>>>,
    radius: f32,
    cache: Rc<RefCell<Option<RegionKey>>>,
}

pub struct Web {
    view: Entity<WebView>,
    host: isize,
    opts: WebOpts,
    snapshot: Option<Arc<Image>>,
    target: RegionTarget,
    logged: Rc<Cell<[i32; 4]>>,
}

pub enum Kind {
    Native(String),
    Web(Web),
}

pub struct Pane {
    id: String,
    title: String,
    kind: Kind,
    measured: Rc<Cell<Bounds<Pixels>>>,
}

struct MenuState {
    pos: Point<Pixels>,
    view: Entity<PopupMenu>,
    cutout: bool,
}

/// Logical bounds to device pixels, rounding origin and size separately like wry does.
fn to_dev(b: Bounds<Pixels>, s: f32) -> [i32; 4] {
    let s = s as f64;
    let x = (f64::from(b.origin.x) * s).round() as i32;
    let y = (f64::from(b.origin.y) * s).round() as i32;
    let w = (f64::from(b.size.width) * s).round() as i32;
    let h = (f64::from(b.size.height) * s).round() as i32;
    [x, y, x + w, y + h]
}

/// Clip one WebView host HWND to rounded corners and cut holes where native overlays are.
fn apply_region(t: &RegionTarget, scale: f32, holes: &[Bounds<Pixels>]) {
    let dev = to_dev(t.measured.get(), scale);
    let (w, h) = (dev[2] - dev[0], dev[3] - dev[1]);
    if w <= 0 || h <= 0 {
        return;
    }
    let local: Vec<[i32; 4]> = holes
        .iter()
        .map(|hb| {
            let d = to_dev(*hb, scale);
            [d[0] - dev[0], d[1] - dev[1], d[2] - dev[0], d[3] - dev[1]]
        })
        .filter(|r| r[2] > 0 && r[3] > 0 && r[0] < w && r[1] < h)
        .collect();
    let radius = (t.radius * scale).round() as i32;
    let key = (w, h, radius, local.clone());
    if t.cache.borrow().as_ref() == Some(&key) {
        return;
    }
    if radius == 0 && local.is_empty() {
        if t.cache.borrow().is_some() {
            win::clear_region(t.host);
        }
        *t.cache.borrow_mut() = None;
        return;
    }
    let ok = win::set_region(t.host, w, h, radius, &local);
    slog!("region host={:#x} size={w}x{h} radius={radius} holes={local:?} ok={ok}", t.host);
    *t.cache.borrow_mut() = Some(key);
}

// ---------------------------------------------------------------- the view

pub struct Spike {
    cfg: Config,
    top: isize,
    panes: Vec<Pane>,
    sections: Vec<Node>,
    current: usize,
    sidebar: bool,
    status: SharedString,
    menu: Option<MenuState>,
    contexts: HashMap<String, WebContext>,
    cap: Capture,
    holes: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    targets: Rc<RefCell<Vec<RegionTarget>>>,
    menu_bounds: Rc<Cell<Bounds<Pixels>>>,
    first_render: bool,
    first_frame: Rc<Cell<bool>>,
    proxy_port: u16,
    focus: FocusHandle,
    extra: Vec<Entity<WebView>>,
    popup: Option<AnyWindowHandle>,
    _task: Option<Task<()>>,
}

fn top_hwnd(window: &Window) -> isize {
    use raw_window_handle::RawWindowHandle;
    match raw_window_handle::HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

impl Spike {
    pub fn new(cfg: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let top = top_hwnd(window);
        let proxy_port = if cfg.scenario == "isolation" || cfg.scenario == "proxyclash" { crate::proxy::start() } else { 0 };
        if proxy_port != 0 {
            slog!("proxy listening on 127.0.0.1:{proxy_port}");
        }
        slog!("window top_hwnd={top:#x} scale_factor={} viewport={:?}", window.scale_factor(), window.viewport_size());
        let mut this = Self {
            cfg,
            top,
            panes: vec![],
            sections: vec![],
            current: 0,
            sidebar: true,
            status: "".into(),
            menu: None,
            contexts: HashMap::new(),
            cap: Capture::start(top),
            holes: Rc::new(RefCell::new(vec![])),
            targets: Rc::new(RefCell::new(vec![])),
            menu_bounds: Rc::new(Cell::new(Bounds::default())),
            first_render: false,
            first_frame: Rc::new(Cell::new(false)),
            proxy_port,
            focus: cx.focus_handle(),
            extra: vec![],
            popup: None,
            _task: None,
        };
        this.build(window, cx);
        this._task = Some(this.spawn_scenario(window, cx));
        this
    }

    fn native(&mut self, title: &str, text: &str) -> usize {
        self.panes.push(Pane {
            id: format!("p{}", self.panes.len()),
            title: title.into(),
            kind: Kind::Native(text.into()),
            measured: Rc::new(Cell::new(Bounds::default())),
        });
        self.panes.len() - 1
    }

    fn web(&mut self, title: &str, url: &str, opts: WebOpts, window: &mut Window, cx: &mut Context<Self>) -> usize {
        let i = self.native(title, "loading");
        self.make_web(i, url, opts, window, cx);
        i
    }

    fn builder<'a>(contexts: &'a mut HashMap<String, WebContext>, out: &PathBuf, opts: &WebOpts) -> WebViewBuilder<'a> {
        match &opts.profile {
            Some(p) => {
                let dir = out.join("profiles").join(p);
                let ctx = contexts.entry(p.clone()).or_insert_with(|| WebContext::new(Some(dir)));
                WebViewBuilder::new_with_web_context(ctx)
            }
            None => WebViewBuilder::new(),
        }
    }

    /// Turn pane `i` into a web pane.
    fn make_web(&mut self, i: usize, url: &str, opts: WebOpts, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.panes[i].id.clone();
        let t0 = Instant::now();
        let mut b = Self::builder(&mut self.contexts, &self.cfg.out_dir, &opts)
            .with_url(url)
            .with_focused(false)
            .with_on_page_load_handler({
                let id = id.clone();
                move |ev, url| {
                    let ev = match ev {
                        PageLoadEvent::Started => "started",
                        PageLoadEvent::Finished => "finished",
                    };
                    slog!("page_load pane={id} event={ev} url={url} since_process_ms={:.1}", log::since_process_ms());
                }
            });
        if opts.probe {
            b = b
                .with_custom_protocol(pages::PROTOCOL.into(), |_id, req| pages::handle(req))
                .with_background_color((255, 255, 0, 255));
        }
        if opts.probe || opts.ipc {
            let id = id.clone();
            b = b.with_ipc_handler(move |req| {
                slog!("ipc pane={id} src={} msg={}", req.uri(), req.body());
            });
        }
        if let Some(port) = opts.proxy {
            b = b.with_proxy_config(ProxyConfig::Http(ProxyEndpoint { host: "127.0.0.1".into(), port: port.to_string() }));
        }
        let built = WebView::build(b, window, cx);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let wv = match built {
            Ok(wv) => wv,
            Err(e) => {
                slog!("web_create_failed pane={id} err={e} build_ms={ms:.1}");
                self.panes[i].kind = Kind::Native(format!("WebView build failed: {e}"));
                return;
            }
        };
        let host = win::webview_host(wv.raw());
        slog!("web_created pane={id} url={url} profile={:?} proxy={:?} build_ms={ms:.1} host={host:#x} since_process_ms={:.1}", opts.profile, opts.proxy, log::since_process_ms());
        if opts.no_web_messages {
            slog!("web_messages_disabled pane={id} result={}", wv::disable_web_messages(wv.raw()));
        }
        if opts.accel {
            slog!("accelerator_hook pane={id} {}", wv::watch_accelerators(wv.raw(), id.clone()));
        }
        let view = cx.new(|_| wv);
        let target = RegionTarget {
            host,
            measured: self.panes[i].measured.clone(),
            radius: if opts.rounded { 6. } else { 0. },
            cache: Rc::new(RefCell::new(None)),
        };
        self.targets.borrow_mut().push(target.clone());
        self.panes[i].kind = Kind::Web(Web { view, host, opts, snapshot: None, target, logged: Rc::new(Cell::new([0; 4])) });
        cx.notify();
    }

    fn web_ref(&self, i: usize) -> Option<&Web> {
        match &self.panes[i].kind {
            Kind::Web(w) => Some(w),
            _ => None,
        }
    }

    fn webs_in(&self, section: usize) -> Vec<usize> {
        let mut v = vec![];
        leaves(&self.sections[section], &mut v);
        v.retain(|i| self.web_ref(*i).is_some());
        v
    }

    fn all_webs(&self) -> Vec<usize> {
        (0..self.panes.len()).filter(|i| self.web_ref(*i).is_some()).collect()
    }

    fn set_visible(&mut self, idx: &[usize], visible: bool, cx: &mut Context<Self>) {
        for &i in idx {
            if let Some(w) = self.web_ref(i) {
                w.view.update(cx, |v, _| if visible { v.show() } else { v.hide() });
            }
        }
        cx.notify();
    }

    fn eval(&self, i: usize, js: &str, cx: &App) -> Slot<String> {
        let s = wv::slot();
        if let Some(w) = self.web_ref(i) {
            let s2 = s.clone();
            let _ = w.view.read(cx).raw().evaluate_script_with_callback(js, move |r| {
                *s2.lock().unwrap() = Some(r);
            });
        }
        s
    }

    fn step(&mut self, name: &str, cx: &mut Context<Self>) {
        self.status = format!("{}: {name}", self.cfg.scenario).into();
        slog!("step name={name} minimized={}", win::is_minimized(self.top));
        cx.notify();
    }

    fn shot(&self, label: &str) {
        self.cap.shot(label, Mode::Print, Some(self.cfg.out_dir.join(format!("{label}.png"))));
    }

    fn burst(&self, label: &str, ms: u64, save: usize) {
        self.cap.send(Req::Burst { label: label.into(), ms, save_dir: Some(self.cfg.out_dir.join("burst")), save_max: save, screen: false });
    }

    /// Like `burst`, but grabs the screen; the window must be topmost while it runs.
    fn burst_screen(&self, label: &str, ms: u64, save: usize) {
        self.cap.send(Req::Burst { label: label.into(), ms, save_dir: Some(self.cfg.out_dir.join("burst")), save_max: save, screen: true });
    }

    fn root_ratio(&mut self, r: f32, cx: &mut Context<Self>) {
        if let Node::Split { ratio, .. } = &mut self.sections[self.current] {
            *ratio = r;
        }
        cx.notify();
    }

    fn open_menu(&mut self, pos: Point<Pixels>, cutout: bool, window: &mut Window, cx: &mut Context<Self>) {
        let view = PopupMenu::build(window, cx, |menu, _, _| {
            menu.item(PopupMenuItem::new("Clip selection to board"))
                .item(PopupMenuItem::new("Open link in new pane"))
                .item(PopupMenuItem::new("Copy page URL"))
                .separator()
                .item(PopupMenuItem::new("Switch profile"))
                .item(PopupMenuItem::new("Reload"))
        });
        self.menu = Some(MenuState { pos, view, cutout });
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        self.holes.borrow_mut().clear();
        cx.notify();
    }

    fn finish(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        win::log_process_tree("end");
        slog!("quit");
        // WebView2 teardown can hang the message loop; make sure the spike always exits.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(3));
            std::process::exit(0);
        });
        cx.quit();
    }

    // ------------------------------------------------------------ scenario layouts

    fn build(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let probe = |rounded: bool, inset: f32| WebOpts { probe: true, rounded, inset, ..Default::default() };
        let plain = |inset: f32| WebOpts { rounded: inset > 0., inset, ..Default::default() };
        match self.cfg.scenario.as_str() {
            "layout" | "drag" | "transient" => {
                let notes = self.native("Outline (native)", "Native GPUI pane.");
                let p1 = self.web("P1 probe: inset 6px + rounded region", &pages::url("P1"), probe(true, 6.), window, cx);
                let p2 = self.web("P2 probe: flush, plain rectangle", &pages::url("P2"), probe(false, 0.), window, cx);
                let _extra = self.native("Script (native, added pane)", "Added by the scenario.");
                self.sections = vec![hs(0.5, vs(0.55, leaf(p1), leaf(notes)), leaf(p2))];
            }
            "sections" => {
                let p1 = self.web("Research: P1 probe", &pages::url("P1"), probe(true, 6.), window, cx);
                let ex = self.web("Research: example.com", "https://example.com", plain(6.), window, cx);
                let notes = self.native("Write: Notes (native)", "Section B native pane. Web views of section A must not paint here.");
                let script = self.native("Write: Script (native)", "Section B native pane.");
                let p2 = self.web("Write: P2 probe", &pages::url("P2"), probe(true, 6.), window, cx);
                self.sections = vec![hs(0.5, leaf(p1), leaf(ex)), hs(0.35, leaf(notes), vs(0.5, leaf(script), leaf(p2)))];
            }
            "overlay" | "popup" | "cutout" => {
                let ex = self.web("example.com", "https://example.com", plain(6.), window, cx);
                let p1 = self.web("P1 probe", &pages::url("P1"), probe(true, 6.), window, cx);
                let notes = self.native("Notes (native)", "Native pane.");
                self.sections = vec![hs(0.62, leaf(ex), vs(0.6, leaf(p1), leaf(notes)))];
            }
            "isolation" => {
                let port = self.proxy_port;
                let prof = |p: &str| WebOpts { profile: Some(p.into()), rounded: true, inset: 6., ..Default::default() };
                let a1 = self.web("A1 example.com (profile A)", "https://example.com", prof("A"), window, cx);
                let a2 = self.web("A2 example.com (profile A)", "https://example.com", prof("A"), window, cx);
                let b = self.web("B example.com (profile B)", "https://example.com", prof("B"), window, cx);
                let c = self.web("C example.com (profile C, via local proxy)", "https://example.com", WebOpts { proxy: Some(port), ..prof("C") }, window, cx);
                let d = self.web("D example.com (profile A, ipc handler)", "https://example.com", WebOpts { ipc: true, ..prof("A") }, window, cx);
                let e = self.web("E example.com (profile A, ipc handler, web messages off)", "https://example.com", WebOpts { no_web_messages: true, ipc: true, ..prof("A") }, window, cx);
                self.sections = vec![hs(0.34, vs(0.5, leaf(a1), leaf(a2)), hs(0.5, vs(0.5, leaf(b), leaf(c)), vs(0.5, leaf(d), leaf(e))))];
            }
            "proxyclash" => {
                let a = self.web("A example.com (profile A, no proxy)", "https://example.com", WebOpts { profile: Some("A".into()), rounded: true, inset: 6., ..Default::default() }, window, cx);
                let n = self.native("Notes (native)", "A second WebView on profile A with a proxy is built at 4s.");
                self.sections = vec![hs(0.6, leaf(a), leaf(n))];
            }
            "focus" => {
                let notes = self.native("Native pane (GPUI key listener)", "Keys typed while GPUI has focus are logged as gpui key_down.");
                let ex = self.web("example.com (AcceleratorKeyPressed hook)", "https://example.com", WebOpts { accel: true, ..plain(6.) }, window, cx);
                self.sections = vec![hs(0.4, leaf(notes), leaf(ex))];
            }
            "startup" => {
                let n = self.native("Notes (native)", "Native pane.");
                let mut cells = vec![];
                for k in 0..self.cfg.web.min(4) {
                    let url = self.cfg.urls.get(k).cloned().unwrap_or_else(|| "https://example.com".into());
                    let i = self.native(&url, "waiting for first frame");
                    if !self.cfg.defer {
                        self.make_web(i, &url, plain(6.), window, cx);
                    }
                    cells.push(i);
                }
                self.sections = vec![match cells.as_slice() {
                    [] => hs(0.4, leaf(n), vs(0.5, leaf(self.native("Board (native)", "")), leaf(self.native("Script (native)", "")))),
                    [a, b, c, d] => hs(0.42, vs(0.5, leaf(n), leaf(*a)), vs(0.6, leaf(*b), hs(0.5, leaf(*c), leaf(*d)))),
                    _ => leaf(n),
                }];
            }
            // embed, manual, and anything else: four public pages next to a native pane.
            _ => {
                let urls = self.cfg.urls.clone();
                let notes = self.native("Notes (native)", "Native GPUI pane next to four web panes.");
                let w: Vec<usize> = urls.iter().take(4).map(|u| self.web(u, u, plain(6.), window, cx)).collect();
                self.sections = vec![hs(0.42, vs(0.5, leaf(notes), leaf(w[0])), vs(0.6, leaf(w[1]), hs(0.5, leaf(w[2]), leaf(w[3]))))];
            }
        }
    }

    fn spawn_scenario(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let name = self.cfg.scenario.clone();
        let hold = self.cfg.hold_s;
        cx.spawn_in(window, async move |this, cx| {
            let ex = cx.background_executor().clone();
            match name.as_str() {
                "layout" => sc_layout(&this, cx, &ex).await,
                "sections" => sc_sections(&this, cx, &ex).await,
                "overlay" => sc_overlay(&this, cx, &ex).await,
                "popup" => sc_popup(&this, cx, &ex).await,
                "cutout" => sc_cutout(&this, cx, &ex).await,
                "drag" => sc_drag(&this, cx, &ex).await,
                "transient" => sc_transient(&this, cx, &ex).await,
                "isolation" => sc_isolation(&this, cx, &ex).await,
                "focus" => sc_focus(&this, cx, &ex).await,
                "proxyclash" => sc_proxyclash(&this, cx, &ex).await,
                "startup" => sc_startup(&this, cx, &ex).await,
                "manual" => sleep(&ex, 3_600_000).await,
                _ => sc_embed(&this, cx, &ex).await,
            }
            if hold > 0 {
                slog!("holding {hold}s for manual checks");
                sleep(&ex, hold * 1000).await;
            }
            slog!("scenario done");
            let _ = this.update_in(cx, |this, window, cx| this.finish(window, cx));
        })
    }

    // ------------------------------------------------------------ rendering

    fn render_node(&self, n: &Node, cx: &mut Context<Self>) -> AnyElement {
        match n {
            Node::Leaf(i) => self.card(*i, cx),
            Node::Split { h, ratio, a, b } => {
                let wrap = |el: AnyElement, grow: f32| {
                    div().relative().flex_basis(px(0.)).flex_grow(grow).min_w_0().min_h_0().child(el)
                };
                let d = div().absolute().inset_0().flex().gap(px(GAP));
                let d = if *h { d.flex_row() } else { d.flex_col() };
                d.child(wrap(self.render_node(a, cx), *ratio))
                    .child(wrap(self.render_node(b, cx), 1.0 - *ratio))
                    .into_any_element()
            }
        }
    }

    fn card(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let p = &self.panes[i];
        let is_web = matches!(p.kind, Kind::Web(_));
        let header = h_flex()
            .h(px(HEADER))
            .flex_shrink_0()
            .px_3()
            .gap_2()
            .text_xs()
            .text_color(rgb(MUTED))
            .child(div().size(px(7.)).rounded_full().bg(rgb(if is_web { ACCENT } else { MUTED })))
            .child(p.title.clone());
        let body = match &p.kind {
            Kind::Native(text) => v_flex()
                .flex_1()
                .min_h_0()
                .px_3()
                .pb_3()
                .gap_2()
                .text_sm()
                .text_color(rgb(FG))
                .child(text.clone())
                .children((0..6).map(|k| div().h(px(8.)).w(relative(0.9 - k as f32 * 0.1)).rounded(px(4.)).bg(rgb(0x2a2a32))))
                .into_any_element(),
            Kind::Web(w) => self.web_body(p, w, cx),
        };
        v_flex()
            .absolute()
            .inset_0()
            .rounded(px(RADIUS))
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(CARD))
            .overflow_hidden()
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn web_body(&self, p: &Pane, w: &Web, _cx: &mut Context<Self>) -> AnyElement {
        let id = p.id.clone();
        let probe = w.opts.probe;
        let probes = self.cap.probes.clone();
        let (host, top) = (w.host, self.top);
        let logged = w.logged.clone();
        let target = w.target.clone();
        let holes = self.holes.clone();
        let measured = p.measured.clone();
        let measure = canvas(
            move |bounds, window, _| {
                measured.set(bounds);
                let s = window.scale_factor();
                let dev = to_dev(bounds, s);
                if probe {
                    let mut l = probes.lock().unwrap();
                    match l.iter_mut().find(|p| p.name == id) {
                        Some(e) => e.rect = dev,
                        None => l.push(Probe { name: id.clone(), rect: dev }),
                    }
                }
                // Read the host HWND right after gpui-webview positioned it in this prepaint.
                let actual = win::child_rect(host, top);
                if logged.get() != dev {
                    logged.set(dev);
                    slog!("geom pane={id} gpui_dev={dev:?} hwnd_dev={actual:?} match={}", dev == actual);
                }
                apply_region(&target, s, &holes.borrow());
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let inner = div()
            .size_full()
            .relative()
            .when_some(w.snapshot.clone(), |d, image| d.child(img(image).absolute().inset_0().size_full()))
            .child(w.view.clone())
            .child(measure);
        let frame = div().size_full().when(probe, |d| d.border_2().border_color(rgb(GREEN))).child(inner);
        div().flex_1().min_h_0().p(px(w.opts.inset)).child(frame).into_any_element()
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.first_render {
            self.first_render = true;
            slog!("first_render since_process_ms={:.1}", log::since_process_ms());
            let ff = self.first_frame.clone();
            window.on_next_frame(move |_, _| {
                ff.set(true);
                slog!("first_frame_done since_process_ms={:.1}", log::since_process_ms());
            });
            self.focus.focus(window, cx);
        }
        // Keep only probes that are on screen in the capture thread's list.
        let mut on = vec![];
        leaves(&self.sections[self.current], &mut on);
        let shown: Vec<String> = on
            .iter()
            .filter_map(|i| self.web_ref(*i).filter(|w| w.opts.probe && w.view.read(cx).visible()).map(|_| self.panes[*i].id.clone()))
            .collect();
        self.cap.probes.lock().unwrap().retain(|p| shown.contains(&p.name));

        let root = self.sections[self.current].clone();
        let body = self.render_node(&root, cx);
        let mut el = v_flex()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, ev: &KeyDownEvent, _, _| slog!("gpui key_down {:?}", ev.keystroke)))
            .on_action(cx.listener(|_, _: &CommandPalette, _, _| slog!("gpui action CommandPalette")))
            .child(
                TitleBar::new().child(
                    h_flex()
                        .gap_1()
                        .text_sm()
                        .child(Button::new("menu-file").ghost().label("File").dropdown_menu(|menu, _, _| {
                            menu.item(PopupMenuItem::new("New board"))
                                .item(PopupMenuItem::new("Open folder"))
                                .separator()
                                .item(PopupMenuItem::new("Quit"))
                        }))
                        .child(Button::new("menu-view").ghost().label("View"))
                        .child(div().pl_4().text_color(cx.theme().muted_foreground).child(format!("webview spike / {}", self.cfg.scenario))),
                ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .w(px(44.))
                            .h_full()
                            .flex_shrink_0()
                            .items_center()
                            .pt_2()
                            .gap_3()
                            .children((0..5).map(|k| div().size(px(22.)).rounded(px(6.)).bg(rgb(if k == 0 { ACCENT } else { 0x2a2a32 })))),
                    )
                    .when(self.sidebar, |d| {
                        d.child(
                            v_flex()
                                .w(px(220.))
                                .h_full()
                                .flex_shrink_0()
                                .p_2()
                                .gap_1()
                                .text_sm()
                                .text_color(rgb(MUTED))
                                .child("WORKSPACE")
                                .children(["notes/", "  idea.md", "boards/", "  launch.excalidraw", "scripts/", "  ep01.md"].map(|s| div().child(s))),
                        )
                    })
                    .child(div().flex_1().h_full().p(px(GAP)).child(div().size_full().relative().child(body))),
            )
            .child(h_flex().h(px(22.)).px_3().text_xs().text_color(rgb(MUTED)).child(self.status.clone()));
        if let Some(m) = &self.menu {
            let holes = self.holes.clone();
            let targets = self.targets.clone();
            let cut = m.cutout;
            let mb = self.menu_bounds.clone();
            el = el.child(
                deferred(
                    anchored().position(m.pos).child(
                        div().relative().child(m.view.clone()).child(
                            canvas(
                                move |b, window, _| {
                                    mb.set(b);
                                    if cut {
                                        *holes.borrow_mut() = vec![b];
                                        let s = window.scale_factor();
                                        for t in targets.borrow().iter() {
                                            apply_region(t, s, &holes.borrow());
                                        }
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        ),
                    ),
                )
                .with_priority(1),
            );
        }
        el
    }
}

/// A native GPUI window shown over a web pane (WindowKind::PopUp).
struct PopupView;

impl Render for PopupView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .p_1()
            .gap_1()
            .bg(rgb(0x26262e))
            .border_1()
            .border_color(rgb(ACCENT))
            .text_sm()
            .text_color(rgb(FG))
            .children(["Popup window: Clip selection", "Open link in new pane", "Copy page URL", "Switch profile"].map(|s| div().px_2().py_1().rounded(px(4.)).child(s)))
    }
}

// ---------------------------------------------------------------- scenario helpers

type This = WeakEntity<Spike>;
type Cx = AsyncWindowContext;

async fn sleep(ex: &BackgroundExecutor, ms: u64) {
    ex.timer(Duration::from_millis(ms)).await;
}

async fn wait<T>(ex: &BackgroundExecutor, slot: &Slot<T>, timeout_ms: u64) -> Option<T> {
    let t0 = Instant::now();
    loop {
        if let Some(v) = slot.lock().unwrap().take() {
            return Some(v);
        }
        if t0.elapsed() > Duration::from_millis(timeout_ms) {
            return None;
        }
        ex.timer(Duration::from_millis(4)).await;
    }
}

fn up<R>(this: &This, cx: &mut Cx, f: impl FnOnce(&mut Spike, &mut Window, &mut Context<Spike>) -> R) -> Option<R> {
    this.update_in(cx, f).ok()
}

/// Evaluate JS in pane `i`, log the JSON result and the round trip.
async fn js(this: &This, cx: &mut Cx, ex: &BackgroundExecutor, i: usize, label: &str, code: &str) -> Option<String> {
    let t0 = Instant::now();
    let slot = up(this, cx, |s, _, cx| s.eval(i, code, cx))?;
    let r = wait(ex, &slot, 4000).await;
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    match &r {
        Some(v) => slog!("js pane={i} label={label} roundtrip_ms={ms:.1} result={v}"),
        None => slog!("js pane={i} label={label} TIMEOUT after {ms:.0}ms"),
    }
    r
}

/// Screen capture with the window made topmost for a moment (so nothing else covers it).
async fn screen_shot(this: &This, cx: &mut Cx, ex: &BackgroundExecutor, label: &str) {
    let Some((top, path, cap)) = up(this, cx, |s, _, _| (s.top, s.cfg.out_dir.join(format!("{label}.png")), s.cap.clone())) else { return };
    win::set_topmost(top, true);
    sleep(ex, 450).await;
    cap.shot(label, Mode::Screen, Some(path));
    sleep(ex, 350).await;
    win::set_topmost(top, false);
}

const INFO_JS: &str = "JSON.stringify({title:document.title,url:location.href,w:innerWidth,h:innerHeight,ready:document.readyState,textLen:(document.body&&document.body.innerText||'').length,text:(document.body&&document.body.innerText||'').slice(0,160)})";

// ---------------------------------------------------------------- scenarios

async fn sc_embed(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    up(this, cx, |s, _, cx| s.step("loading 4 public pages", cx));
    sleep(ex, 6000).await;
    win::log_process_tree("embed-6s");
    sleep(ex, 6000).await;
    up(this, cx, |s, _, cx| {
        s.step("12s after start", cx);
        s.shot("embed-12s");
    });
    sleep(ex, 400).await;
    screen_shot(this, cx, ex, "embed-12s-screen").await;
    let webs = up(this, cx, |s, _, _| s.all_webs()).unwrap_or_default();
    for i in &webs {
        js(this, cx, ex, *i, "info", INFO_JS).await;
    }
    let excalidraw = webs.get(1).copied().unwrap_or(0);
    js(
        this,
        cx,
        ex,
        excalidraw,
        "excalidraw",
        "JSON.stringify({title:document.title,canvases:document.querySelectorAll('canvas').length,\
         canvasSizes:[...document.querySelectorAll('canvas')].map(c=>c.width+'x'+c.height),\
         fonts:document.fonts.status,fontFaces:document.fonts.size,\
         loadedFaces:[...document.fonts].filter(f=>f.status==='loaded').map(f=>f.family).slice(0,12),\
         webgl:!!document.createElement('canvas').getContext('webgl'),\
         webgl2:!!document.createElement('canvas').getContext('webgl2'),\
         excalidrawRoot:!!document.querySelector('.excalidraw'),\
         toolbar:!!document.querySelector('.App-toolbar'),\
         serviceWorker:!!navigator.serviceWorker&&!!navigator.serviceWorker.controller,\
         ua:navigator.userAgent})",
    )
    .await;
    win::log_process_tree("embed-14s");
    sleep(ex, 500).await;
}

async fn sc_layout(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 3500).await;
    up(this, cx, |s, _, cx| {
        s.step("baseline", cx);
        let out = s.cfg.out_dir.clone();
        // Corner crops of both probes (zoom 8x) for the rounded-corner check.
        let p = |i: usize| to_dev(s.panes[i].measured.get(), 1.0);
        let (a, b) = (p(1), p(2));
        s.cap.send(Req::Shot {
            label: "layout-00-base".into(),
            mode: Mode::Print,
            path: Some(out.join("layout-00-base.png")),
            crops: vec![
                (out.join("layout-00-p1-corner-x8.png"), [a[0] - 10, a[3] - 26, a[0] + 26, a[3] + 10], 8),
                (out.join("layout-00-p2-corner-x8.png"), [b[0] - 10, b[3] - 26, b[0] + 26, b[3] + 10], 8),
            ],
        });
    });
    sleep(ex, 600).await;
    screen_shot(this, cx, ex, "layout-00-base-screen").await;
    sleep(ex, 500).await;

    type Step = (&'static str, fn(&mut Spike, &mut Window, &mut Context<Spike>));
    let steps: Vec<Step> = vec![
        ("ratio-0.3", |s, _, cx| s.root_ratio(0.3, cx)),
        ("ratio-0.7", |s, _, cx| s.root_ratio(0.7, cx)),
        ("add-pane", |s, _, cx| {
            if let Node::Split { b, .. } = &mut s.sections[0] {
                **b = vs(0.5, leaf(2), leaf(3));
            }
            cx.notify();
        }),
        ("remove-pane", |s, _, cx| {
            if let Node::Split { b, .. } = &mut s.sections[0] {
                **b = leaf(2);
            }
            cx.notify();
        }),
        ("sidebar-off", |s, _, cx| {
            s.sidebar = false;
            cx.notify();
        }),
        ("sidebar-on", |s, _, cx| {
            s.sidebar = true;
            cx.notify();
        }),
        ("window-1100x720", |_, w, _| w.resize(size(px(1100.), px(720.)))),
        ("window-1400x860", |_, w, _| w.resize(size(px(1400.), px(860.)))),
    ];
    for (k, (name, f)) in steps.into_iter().enumerate() {
        up(this, cx, |s, w, cx| {
            s.step(name, cx);
            s.burst(&format!("layout-{:02}-{name}", k + 1), 700, 8);
            f(s, w, cx);
        });
        sleep(ex, 2200).await;
    }

    // Continuous split drag: ratio 0.3 -> 0.7 over ~1s, one change per frame.
    up(this, cx, |s, _, cx| {
        s.root_ratio(0.3, cx);
    });
    sleep(ex, 1500).await;
    up(this, cx, |s, _, cx| {
        s.step("drag-split", cx);
        s.burst("layout-20-drag", 1500, 0);
    });
    for k in 0..=60 {
        up(this, cx, |s, _, cx| s.root_ratio(0.3 + 0.4 * k as f32 / 60.0, cx));
        sleep(ex, 16).await;
    }
    sleep(ex, 1500).await;

    // Continuous window resize: 1400 -> 1150 wide over ~0.8s.
    up(this, cx, |s, _, cx| {
        s.step("drag-window", cx);
        s.burst("layout-21-window-drag", 1300, 0);
    });
    for k in 0..=50 {
        up(this, cx, |_, w, _| w.resize(size(px(1400. - 250. * k as f32 / 50.), px(860.))));
        sleep(ex, 16).await;
    }
    sleep(ex, 1500).await;
    up(this, cx, |s, w, cx| {
        w.resize(size(px(1400.), px(860.)));
        s.root_ratio(0.5, cx);
    });
    sleep(ex, 1200).await;
    up(this, cx, |s, _, _| s.shot("layout-99-end"));
    sleep(ex, 600).await;
}

async fn sc_sections(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 3500).await;
    up(this, cx, |s, _, cx| {
        s.step("A (research)", cx);
        s.shot("sections-01-A");
    });
    sleep(ex, 800).await;
    // Naive switch: just render section B; do not hide A's web views.
    up(this, cx, |s, _, cx| {
        s.step("B naive (no hide)", cx);
        s.current = 1;
        cx.notify();
    });
    sleep(ex, 700).await;
    up(this, cx, |s, _, cx| {
        for i in s.webs_in(0) {
            let w = s.web_ref(i).unwrap();
            slog!("naive pane={} visible_flag={} hwnd_rect={:?}", s.panes[i].id, w.view.read(cx).visible(), win::child_rect(w.host, s.top));
        }
        s.shot("sections-02-B-naive");
    });
    sleep(ex, 800).await;
    up(this, cx, |s, _, cx| {
        s.step("back to A", cx);
        s.current = 0;
        cx.notify();
    });
    sleep(ex, 1200).await;
    // Proper switch: hide A's views, show B's.
    up(this, cx, |s, _, cx| {
        s.step("B with explicit hide", cx);
        let a = s.webs_in(0);
        s.set_visible(&a, false, cx);
        s.current = 1;
        let b = s.webs_in(1);
        s.set_visible(&b, true, cx);
    });
    sleep(ex, 700).await;
    up(this, cx, |s, _, _| s.shot("sections-03-B-hidden"));
    // What does a hidden page keep doing?
    js(this, cx, ex, 0, "hidden-t0", "window.__probe()").await;
    sleep(ex, 5000).await;
    js(this, cx, ex, 0, "hidden-t5s", "window.__probe()").await;
    win::log_process_tree("hidden-5s");
    // Suspend the hidden probe.
    let slot = up(this, cx, |s, _, cx| wv::try_suspend(s.web_ref(0).unwrap().view.read(cx).raw()));
    if let Some(slot) = slot {
        let t0 = Instant::now();
        let r = wait(ex, &slot, 5000).await;
        slog!("try_suspend result={r:?} ms={:.1}", t0.elapsed().as_secs_f64() * 1000.0);
    }
    up(this, cx, |s, _, cx| slog!("is_suspended={}", wv::is_suspended(s.web_ref(0).unwrap().view.read(cx).raw())));
    sleep(ex, 1500).await;
    win::log_process_tree("suspended");
    js(this, cx, ex, 0, "while-suspended", "window.__probe()").await;
    up(this, cx, |s, _, cx| slog!("is_suspended_after_eval={}", wv::is_suspended(s.web_ref(0).unwrap().view.read(cx).raw())));
    up(this, cx, |s, _, cx| {
        let raw = s.web_ref(0).unwrap().view.read(cx).raw();
        slog!("resume={} is_suspended={}", wv::resume(raw), wv::is_suspended(raw));
    });
    js(this, cx, ex, 0, "after-resume", "window.__probe()").await;
    // Lower the memory target of the other hidden view.
    up(this, cx, |s, _, cx| {
        let r = s.web_ref(1).unwrap().view.read(cx).raw().set_memory_usage_level(MemoryUsageLevel::Low);
        slog!("memory_usage_level_low pane=1 result={r:?}");
    });
    sleep(ex, 3000).await;
    win::log_process_tree("memory-low");
    // Back to A: show and watch the probe repaint at its place.
    up(this, cx, |s, _, cx| {
        s.step("A again (show)", cx);
        let b = s.webs_in(1);
        s.set_visible(&b, false, cx);
        s.current = 0;
        let a = s.webs_in(0);
        s.set_visible(&a, true, cx);
        s.burst("sections-04-show", 600, 6);
    });
    sleep(ex, 1200).await;
    js(this, cx, ex, 0, "shown-again", "window.__probe()").await;
    up(this, cx, |s, _, _| s.shot("sections-05-A-again"));
    sleep(ex, 700).await;
}

async fn sc_overlay(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 4000).await;
    let menu_at = |s: &Spike| {
        let b = s.panes[0].measured.get();
        point(b.right() - px(140.), b.top() + px(40.))
    };
    up(this, cx, |s, _, cx| {
        s.step("base", cx);
        s.shot("overlay-00-base");
    });
    sleep(ex, 600).await;

    // 1. Popup menu, no workaround.
    up(this, cx, |s, w, cx| {
        s.step("menu, no workaround", cx);
        let p = menu_at(s);
        s.open_menu(p, false, w, cx);
    });
    sleep(ex, 500).await;
    up(this, cx, |s, _, _| {
        slog!("menu_bounds={:?}", s.menu_bounds.get());
        s.shot("overlay-01-menu-none");
    });
    sleep(ex, 300).await;
    screen_shot(this, cx, ex, "overlay-01-menu-none-screen").await;
    up(this, cx, |s, _, cx| s.close_menu(cx));
    sleep(ex, 400).await;

    // 2. Dialog, no workaround.
    up(this, cx, |s, w, cx| {
        s.step("dialog, no workaround", cx);
        w.open_dialog(cx, |d, _, _| {
            d.title("Dialog over web panes")
                .child("If the page covers this dialog, GPUI overlays are under the WebView on Windows.")
        });
    });
    sleep(ex, 800).await;
    up(this, cx, |s, _, _| s.shot("overlay-02-dialog-none"));
    sleep(ex, 400).await;
    up(this, cx, |_, w, cx| w.close_all_dialogs(cx));
    sleep(ex, 600).await;

    // 3. Notification toast.
    up(this, cx, |s, w, cx| {
        s.step("notification, no workaround", cx);
        w.push_notification("Toast: clipped 1 item to the board", cx);
    });
    sleep(ex, 900).await;
    up(this, cx, |s, _, _| s.shot("overlay-03-toast-none"));
    sleep(ex, 400).await;
    up(this, cx, |_, w, cx| w.clear_notifications(cx));
    sleep(ex, 500).await;

    // 4. Workaround: hide the web views while the menu is open.
    up(this, cx, |s, w, cx| {
        s.step("menu, web views hidden", cx);
        let all = s.webs_in(0);
        s.set_visible(&all, false, cx);
        let p = menu_at(s);
        s.open_menu(p, false, w, cx);
    });
    sleep(ex, 500).await;
    up(this, cx, |s, _, _| s.shot("overlay-04-menu-hide"));
    sleep(ex, 400).await;
    up(this, cx, |s, _, cx| {
        s.close_menu(cx);
        let all = s.webs_in(0);
        s.set_visible(&all, true, cx);
    });
    sleep(ex, 800).await;

    // 5. Workaround: snapshot each page (CapturePreview), show the image, hide the view.
    up(this, cx, |s, _, cx| s.step("snapshot pages", cx));
    let webs = up(this, cx, |s, _, _| s.webs_in(0)).unwrap_or_default();
    for i in &webs {
        let t0 = Instant::now();
        let Some(slot) = up(this, cx, |s, _, cx| wv::capture_preview(s.web_ref(*i).unwrap().view.read(cx).raw())) else { continue };
        let r = wait(ex, &slot, 5000).await;
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        match r {
            Some(Ok(bytes)) => {
                slog!("capture_preview pane={i} ms={ms:.1} png_bytes={}", bytes.len());
                let image = Arc::new(Image::from_bytes(ImageFormat::Png, bytes));
                up(this, cx, |s, _, _| {
                    if let Kind::Web(w) = &mut s.panes[*i].kind {
                        w.snapshot = Some(image);
                    }
                });
            }
            other => slog!("capture_preview pane={i} ms={ms:.1} failed={:?}", other.map(|r| r.err())),
        }
    }
    up(this, cx, |s, w, cx| {
        s.step("menu over snapshots", cx);
        let all = s.webs_in(0);
        s.set_visible(&all, false, cx);
        let p = menu_at(s);
        s.open_menu(p, false, w, cx);
    });
    sleep(ex, 500).await;
    up(this, cx, |s, _, _| s.shot("overlay-05-menu-snapshot"));
    sleep(ex, 400).await;
    up(this, cx, |s, w, cx| {
        s.close_menu(cx);
        s.step("dialog over snapshots", cx);
        w.open_dialog(cx, |d, _, _| d.title("Dialog over snapshots").child("The web views are hidden; their last frame is shown as an image."));
    });
    sleep(ex, 800).await;
    up(this, cx, |s, _, _| s.shot("overlay-06-dialog-snapshot"));
    sleep(ex, 400).await;
    up(this, cx, |s, w, cx| {
        w.close_all_dialogs(cx);
        let all = s.webs_in(0);
        s.set_visible(&all, true, cx);
        for i in all {
            if let Kind::Web(w) = &mut s.panes[i].kind {
                w.snapshot = None;
            }
        }
        cx.notify();
    });
    sleep(ex, 800).await;

    // 6. Workaround: cut the menu's rectangle out of the WebView host window region.
    up(this, cx, |s, w, cx| {
        s.step("menu, region cut-out", cx);
        let p = menu_at(s);
        s.open_menu(p, true, w, cx);
    });
    sleep(ex, 500).await;
    up(this, cx, |s, _, _| s.shot("overlay-07-menu-cutout"));
    sleep(ex, 300).await;
    screen_shot(this, cx, ex, "overlay-07-menu-cutout-screen").await;
    up(this, cx, |s, _, cx| s.close_menu(cx));
    sleep(ex, 600).await;

    // 7. Workaround: a separate native popup window (WindowKind::PopUp) over the page.
    let top = up(this, cx, |s, _, _| s.top).unwrap_or(0);
    win::set_topmost(top, true);
    sleep(ex, 300).await;
    up(this, cx, |s, w, cx| {
        s.step("popup window over page", cx);
        let scale = w.scale_factor();
        let (ox, oy) = win::client_origin(s.top);
        let p = menu_at(s);
        let origin = point(px(ox as f32 / scale) + p.x, px(oy as f32 / scale) + p.y);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size(px(240.), px(150.))))),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        match cx.open_window(opts, |_, cx| cx.new(|_| PopupView)) {
            Ok(h) => {
                slog!("popup_window opened at {origin:?}");
                s.popup = Some(h.into());
            }
            Err(e) => slog!("popup_window failed: {e}"),
        }
    });
    sleep(ex, 700).await;
    up(this, cx, |s, _, _| s.cap.shot("overlay-08-popup-window-screen", Mode::Screen, Some(s.cfg.out_dir.join("overlay-08-popup-window-screen.png"))));
    sleep(ex, 500).await;
    win::set_topmost(top, false);
    up(this, cx, |s, _, cx| {
        if let Some(h) = s.popup.take() {
            let _ = h.update(cx, |_, w, _| w.remove_window());
        }
    });
    sleep(ex, 500).await;
}

async fn sc_isolation(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 7000).await;
    up(this, cx, |s, _, cx| s.step("profiles loaded", cx));
    const SET: &str = "(()=>{localStorage.setItem('spike_profile','A-'+Date.now());\
        document.cookie='spike_cookie=A; max-age=3600; path=/; Secure; SameSite=Lax';\
        return JSON.stringify({origin:location.origin,ls:localStorage.getItem('spike_profile'),cookie:document.cookie});})()";
    const READ: &str = "JSON.stringify({origin:location.origin,ls:localStorage.getItem('spike_profile'),cookie:document.cookie})";
    js(this, cx, ex, 0, "A1-set", SET).await;
    sleep(ex, 500).await;
    js(this, cx, ex, 1, "A2-read (same profile)", READ).await;
    js(this, cx, ex, 2, "B-read (other profile)", READ).await;
    js(this, cx, ex, 3, "C-read (proxy profile)", READ).await;
    up(this, cx, |s, _, cx| {
        for i in [0usize, 2, 3] {
            let names = s
                .web_ref(i)
                .unwrap()
                .view
                .read(cx)
                .raw()
                .cookies_for_url("https://example.com/")
                .map(|v| v.iter().map(|c| format!("{}={}", c.name(), c.value())).collect::<Vec<_>>());
            slog!("rust_cookies pane={i} {names:?}");
        }
    });
    // IPC exposure on a remote page.
    const IPC: &str = "JSON.stringify({ipc:typeof window.ipc,chrome_webview:typeof (window.chrome&&window.chrome.webview),\
        post:(()=>{try{window.ipc.postMessage('hello-from-'+location.origin);return 'posted'}catch(e){return 'error: '+e}})()})";
    js(this, cx, ex, 4, "D-ipc (handler set)", IPC).await;
    js(this, cx, ex, 0, "A1-ipc (no handler)", IPC).await;
    up(this, cx, |s, _, cx| {
        let _ = s.web_ref(5).unwrap().view.read(cx).raw().reload();
    });
    sleep(ex, 2500).await;
    js(this, cx, ex, 5, "E-ipc (web messages off, after reload)", IPC).await;
    sleep(ex, 300).await;
    // Clip: select the heading and read title, URL and selection.
    js(
        this,
        cx,
        ex,
        0,
        "clip",
        "(()=>{const h=document.querySelector('h1')||document.body;const r=document.createRange();r.selectNodeContents(h);\
         const s=getSelection();s.removeAllRanges();s.addRange(r);\
         return JSON.stringify({title:document.title,url:location.href,selection:String(getSelection())});})()",
    )
    .await;
    sleep(ex, 1500).await;
    win::log_process_tree("isolation");
    up(this, cx, |s, _, _| s.shot("isolation-01"));
    sleep(ex, 700).await;
}

/// Same data directory as a running profile, but a different proxy (= other browser args).
/// A watchdog ends the process if the build call never returns.
async fn sc_proxyclash(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 4000).await;
    up(this, cx, |s, w, cx| {
        s.step("build profile A again with a proxy", cx);
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d = done.clone();
        let t0 = Instant::now();
        std::thread::spawn(move || {
            for k in 1..=4 {
                std::thread::sleep(Duration::from_secs(5));
                if d.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                slog!("watchdog: WebView::build still blocked after {}s", k * 5);
            }
            win::log_process_tree("proxyclash-blocked");
            slog!("watchdog: exiting the process");
            std::process::exit(3);
        });
        let opts = WebOpts { profile: Some("A".into()), ..Default::default() };
        let port = s.proxy_port;
        let b = Spike::builder(&mut s.contexts, &s.cfg.out_dir, &opts)
            .with_url("https://example.com")
            .with_proxy_config(ProxyConfig::Http(ProxyEndpoint { host: "127.0.0.1".into(), port: port.to_string() }));
        let r = WebView::build(b, w, cx);
        done.store(true, std::sync::atomic::Ordering::SeqCst);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        match r {
            Ok(mut wv) => {
                slog!("profileA_with_proxy returned Ok after {ms:.0}ms");
                wv.hide();
                let e = cx.new(|_| wv);
                s.extra.push(e);
            }
            Err(e) => slog!("profileA_with_proxy returned Err after {ms:.0}ms err={e}"),
        }
    });
    sleep(ex, 1000).await;
}

async fn sc_focus(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 3500).await;
    up(this, cx, |s, w, cx| {
        s.step("initial", cx);
        slog!("focus initial gpui_root_focused={} {}", s.focus.is_focused(w), win::focus_state());
    });
    up(this, cx, |s, _, cx| {
        let r = s.web_ref(1).unwrap().view.read(cx).raw().focus();
        slog!("webview.focus() result={r:?}");
    });
    sleep(ex, 500).await;
    up(this, cx, |s, w, _| slog!("focus after webview.focus gpui_root_focused={} {}", s.focus.is_focused(w), win::focus_state()));
    up(this, cx, |s, _, cx| {
        let r = s.web_ref(1).unwrap().view.read(cx).raw().focus_parent();
        slog!("webview.focus_parent() result={r:?}");
    });
    sleep(ex, 500).await;
    up(this, cx, |s, w, _| slog!("focus after focus_parent gpui_root_focused={} {}", s.focus.is_focused(w), win::focus_state()));
    up(this, cx, |s, _, _| s.shot("focus-01"));
    sleep(ex, 500).await;
}

async fn sc_startup(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    // Wait for the first presented frame.
    loop {
        if up(this, cx, |s, _, _| s.first_frame.get()).unwrap_or(true) {
            break;
        }
        sleep(ex, 2).await;
    }
    let defer = up(this, cx, |s, _, _| s.cfg.defer).unwrap_or(false);
    if defer {
        let cells: Vec<(usize, String)> = up(this, cx, |s, _, _| {
            (0..s.panes.len()).filter(|i| s.panes[*i].title.starts_with("http")).map(|i| (i, s.panes[i].title.clone())).collect()
        })
        .unwrap_or_default();
        for (i, url) in cells {
            up(this, cx, |s, w, cx| s.make_web(i, &url, WebOpts { rounded: true, inset: 6., ..Default::default() }, w, cx));
            sleep(ex, 1).await;
        }
    }
    sleep(ex, 9000).await;
    up(this, cx, |s, _, _| s.shot("startup"));
    sleep(ex, 500).await;
}


/// Only the popup-window workaround, kept short so the window is on top for a few seconds.
async fn sc_popup(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 3500).await;
    let top = up(this, cx, |s, _, _| s.top).unwrap_or(0);
    if win::is_minimized(top) {
        slog!("popup skipped: main window is minimized");
        return;
    }
    win::set_topmost(top, true);
    sleep(ex, 300).await;
    up(this, cx, |s, w, cx| {
        s.step("popup window over page", cx);
        let scale = w.scale_factor();
        let (ox, oy) = win::client_origin(s.top);
        let b = s.panes[0].measured.get();
        let p = point(b.right() - px(140.), b.top() + px(40.));
        let origin = point(px(ox as f32 / scale) + p.x, px(oy as f32 / scale) + p.y);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size(px(240.), px(150.))))),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        match cx.open_window(opts, |_, cx| cx.new(|_| PopupView)) {
            Ok(h) => {
                slog!("popup_window opened at {origin:?} main_client_origin=({ox},{oy}) {}", win::focus_state());
                s.popup = Some(h.into());
            }
            Err(e) => slog!("popup_window failed: {e}"),
        }
    });
    sleep(ex, 800).await;
    up(this, cx, |s, _, _| {
        slog!("main minimized={} {}", win::is_minimized(s.top), win::focus_state());
        s.cap.shot("popup-01-window-screen", Mode::Screen, Some(s.cfg.out_dir.join("popup-01-window-screen.png")));
        s.shot("popup-01-window-print");
    });
    sleep(ex, 600).await;
    win::set_topmost(top, false);
    up(this, cx, |s, _, cx| {
        if let Some(h) = s.popup.take() {
            let _ = h.update(cx, |_, w, _| w.remove_window());
        }
    });
    sleep(ex, 400).await;
}

/// Only the region cut-out, captured with PrintWindow (no topmost toggling).
async fn sc_cutout(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 3500).await;
    up(this, cx, |s, w, cx| {
        s.step("menu, region cut-out", cx);
        let b = s.panes[0].measured.get();
        let p = point(b.right() - px(140.), b.top() + px(40.));
        s.open_menu(p, true, w, cx);
    });
    sleep(ex, 500).await;
    up(this, cx, |s, _, _| s.shot("cutout-01-menu"));
    sleep(ex, 400).await;
    up(this, cx, |s, _, cx| {
        s.close_menu(cx);
        s.step("menu closed", cx);
    });
    sleep(ex, 500).await;
    up(this, cx, |s, _, _| s.shot("cutout-02-closed"));
    sleep(ex, 400).await;
}

/// The first frames right after discrete layout changes and after opening a cut-out menu,
/// grabbed from the screen (window topmost for a few seconds) and with PrintWindow.
async fn sc_transient(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 3500).await;
    let top = up(this, cx, |s, _, _| s.top).unwrap_or(0);
    if win::is_minimized(top) {
        slog!("transient skipped: main window is minimized");
        return;
    }
    type Step = (&'static str, bool, fn(&mut Spike, &mut Window, &mut Context<Spike>));
    let steps: Vec<Step> = vec![
        ("ratio-0.3-print", false, |s, _, cx| s.root_ratio(0.3, cx)),
        ("ratio-0.7-print", false, |s, _, cx| s.root_ratio(0.7, cx)),
        ("ratio-0.3-screen", true, |s, _, cx| s.root_ratio(0.3, cx)),
        ("ratio-0.7-screen", true, |s, _, cx| s.root_ratio(0.7, cx)),
        ("sidebar-off-screen", true, |s, _, cx| {
            s.sidebar = false;
            cx.notify();
        }),
        ("sidebar-on-screen", true, |s, _, cx| {
            s.sidebar = true;
            cx.notify();
        }),
    ];
    win::set_topmost(top, true);
    sleep(ex, 400).await;
    for (name, screen, f) in steps {
        up(this, cx, |s, w, cx| {
            s.step(name, cx);
            if screen { s.burst_screen(&format!("tr-{name}"), 250, 6) } else { s.burst(&format!("tr-{name}"), 250, 6) }
            f(s, w, cx);
        });
        sleep(ex, 900).await;
    }
    // Single screen grabs at fixed delays after a split change, to sample the first frames.
    for d in [0u64, 4, 8, 12, 16, 20, 24, 28, 32, 40] {
        for (dir, r) in [("shrink-left", 0.3f32), ("grow-left", 0.7f32)] {
            up(this, cx, |s, _, cx| {
                let cap = s.cap.clone();
                let label = format!("tr-delay-{d:02}ms-{dir}");
                let path = s.cfg.out_dir.join("delay").join(format!("{label}.png"));
                s.step(&label, cx);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(d));
                    cap.shot(&label, Mode::Screen, Some(path));
                });
                s.root_ratio(r, cx);
            });
            sleep(ex, 600).await;
        }
    }
    // Cut-out menu over P1: is the hole ever visible before the menu is drawn?
    for d in [0u64, 4, 8, 12, 16, 20, 24, 32] {
        up(this, cx, |s, w, cx| {
            let cap = s.cap.clone();
            let label = format!("tr-cutdelay-{d:02}ms");
            let path = s.cfg.out_dir.join("delay").join(format!("{label}.png"));
            s.step(&label, cx);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(d));
                cap.shot(&label, Mode::Screen, Some(path));
            });
            let b = s.panes[1].measured.get();
            let p = point(b.left() + px(60.), b.top() + px(60.));
            s.open_menu(p, true, w, cx);
        });
        sleep(ex, 450).await;
        up(this, cx, |s, _, cx| s.close_menu(cx));
        sleep(ex, 350).await;
    }
    for (k, screen) in [(0, false), (1, true), (2, false), (3, true)] {
        up(this, cx, |s, w, cx| {
            s.step(&format!("cutout-open-{k}"), cx);
            let label = format!("tr-cutout-open-{k}-{}", if screen { "screen" } else { "print" });
            if screen { s.burst_screen(&label, 250, 6) } else { s.burst(&label, 250, 6) }
            let b = s.panes[1].measured.get();
            let p = point(b.left() + px(60.), b.top() + px(60.));
            s.open_menu(p, true, w, cx);
        });
        sleep(ex, 700).await;
        up(this, cx, |s, _, cx| s.close_menu(cx));
        sleep(ex, 500).await;
    }
    win::set_topmost(top, false);
    slog!("transient done minimized={}", win::is_minimized(top));
}

/// Only the continuous split drag, saving every captured frame.
async fn sc_drag(this: &This, cx: &mut Cx, ex: &BackgroundExecutor) {
    sleep(ex, 3000).await;
    up(this, cx, |s, _, cx| s.root_ratio(0.3, cx));
    sleep(ex, 1200).await;
    up(this, cx, |s, _, cx| {
        s.step("drag-split", cx);
        s.burst("drag", 1300, 60);
    });
    for k in 0..=60 {
        up(this, cx, |s, _, cx| s.root_ratio(0.3 + 0.4 * k as f32 / 60.0, cx));
        sleep(ex, 16).await;
    }
    sleep(ex, 1200).await;
}
