//! Throwaway spike: can WebView2 pages live inside GPUI tiling panes well enough?
//! Run with `--scenario <name>`; each scenario drives itself, logs to out/<name>/run.log
//! and exits. See README.md.

mod capture;
mod log;
mod pages;
mod proxy;
mod spike;
mod win;
mod wv;

use gpui_kit::component::{Theme, ThemeMode, TitleBar};
use gpui_kit::*;

fn main() {
    let cfg = spike::Config::from_args();
    log::init(&cfg.log_path());
    log::set_process_created(win::process_created_epoch_ms());
    slog!(
        "start scenario={} tag={} args={:?} main_entry_since_process_ms={:.1}",
        cfg.scenario,
        cfg.tag,
        std::env::args().skip(1).collect::<Vec<_>>(),
        log::since_process_ms()
    );
    // gpui-webview's example turns GPUI's DirectComposition off for WebView2; `--dcomp-on` keeps it.
    if !cfg.dcomp_on {
        unsafe { std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "true") };
    }
    slog!(
        "dcomp_disabled={} webview2_runtime={:?}",
        !cfg.dcomp_on,
        wry::webview_version().map_err(|e| e.to_string())
    );
    if cfg.scenario == "isolation" || cfg.scenario == "proxyclash" {
        let _ = std::fs::remove_dir_all(cfg.out_dir.join("profiles"));
    }

    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        cx.bind_keys([KeyBinding::new("ctrl-shift-p", spike::CommandPalette, None)]);
        let mut options = TitleBar::window_options();
        options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1400.), px(860.)), cx)));
        slog!("open_window since_process_ms={:.1}", log::since_process_ms());
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| spike::Spike::new(cfg, window, cx)))
            .expect("failed to open the window");
        cx.activate(true);
    });
}
