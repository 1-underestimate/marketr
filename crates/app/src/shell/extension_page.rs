//! An extension's own page (its popup, or its options page) in a small
//! window of its own. The app's browser has no toolbar for extension
//! buttons, so `Open` in the Extensions list shows the page here instead:
//! a view of the browsing profile that may open that one extension's pages
//! (every other view refuses them) and nothing of the app. A link in it
//! that asks for a new window opens in a Browser pane of the main window;
//! the page closing itself (`window.close()`) closes the window. One window
//! per page: `Open` again brings it to the front.

use std::collections::HashMap;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use web_pane::{BrowserEvent, BrowserOptions, BrowserView, ColorScheme, NewWindowAction, Profile, WebLayer};

use super::Shell;
use crate::ui;

/// The windows open now, by page address.
#[derive(Default)]
struct OpenPages(HashMap<String, AnyWindowHandle>);

impl Global for OpenPages {}

/// The window's content: the page, and the layer that hides it when a
/// frame does not paint it.
struct ExtensionPage {
    layer: WebLayer,
    view: Entity<BrowserView>,
    _events: Subscription,
}

impl ExtensionPage {
    fn new(profile: Profile, url: String, id: String, shell: WeakEntity<Shell>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let layer = WebLayer::new();
        let mut options = BrowserOptions::new(profile);
        options.start_url = Some(url);
        options.extension_page = Some(id);
        options.show_toolbar = false;
        options.new_window = NewWindowAction::HostOpens;
        options.settings.color_scheme = if cx.theme().is_dark() { ColorScheme::Dark } else { ColorScheme::Light };
        options.card_radius = 0.;
        options.card_border = 0.;
        let view = cx.new(|cx| BrowserView::new(&layer, options, window, cx));
        let events = cx.subscribe_in(&view, window, move |_, _, event: &BrowserEvent, window, cx| match event {
            BrowserEvent::Closed => window.remove_window(),
            BrowserEvent::NewWindowRequested { url, action: NewWindowAction::HostOpens, .. } => {
                let url = url.clone();
                let _ = shell.update(cx, |shell, cx| shell.browse(url, cx));
            }
            _ => {}
        });
        Self { layer, view, _events: events }
    }
}

impl Render for ExtensionPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(ui::card(cx))
            .child(self.layer.tracker())
            .child(self.view.clone())
    }
}

/// Opens `url` (a page of the extension `id`) in its window, or brings the
/// window that shows it to the front.
pub(super) fn open(profile: Profile, url: String, id: String, title: String, shell: WeakEntity<Shell>, cx: &mut App) {
    let open = cx.default_global::<OpenPages>().0.get(&url).copied();
    if let Some(handle) = open
        && handle.update(cx, |_, window, _| window.activate_window()).is_ok()
    {
        return;
    }
    let mut options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(ui::EXTENSION_PAGE_WIDTH), px(ui::EXTENSION_PAGE_HEIGHT)),
            cx,
        ))),
        ..Default::default()
    };
    if let Some(titlebar) = options.titlebar.as_mut() {
        titlebar.title = Some(title.into());
    }
    let for_page = url.clone();
    match gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| ExtensionPage::new(profile, for_page, id, shell, window, cx))
    }) {
        Ok((handle, _)) => {
            cx.default_global::<OpenPages>().0.insert(url, handle);
        }
        Err(error) => eprintln!("could not open the extension's page: {error}"),
    }
}
