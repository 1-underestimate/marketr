//! Browser panes: every Browser pane holds a real embedded browser (the
//! `web-pane` crate, WebView2), and every SNS Columns pane holds one per
//! site, side by side. Windows only for now; elsewhere the panes keep their
//! placeholders.
//!
//! A web page is a native child window, so it draws over everything GPUI
//! draws. Two things follow. The window root renders the layer's tracker,
//! which hides pages a frame did not paint (another section, a closed
//! pane). And while a dialog, a menu or a notification shows, the pages are
//! swapped for pictures of themselves (`guard_pages`), or they would cover
//! it.

/// A clip as Markdown for the clipboard: the selected text as a quote, then
/// a link to the page. Pure, tested without a window.
pub(crate) fn clip_markdown(title: &str, url: &str, selection: &str) -> String {
    let title = title.trim();
    let label = if title.is_empty() { url } else { title };
    // Brackets would end the link text early.
    let label = label.replace('[', "\\[").replace(']', "\\]");
    let link = format!("[{label}]({url})");
    let selection = selection.trim();
    if selection.is_empty() {
        return link;
    }
    let quote: Vec<String> = selection
        .lines()
        .map(|line| format!("> {}", line.trim_end()).trim_end().to_string())
        .collect();
    format!("{}\n\n{link}", quote.join("\n"))
}

#[cfg(windows)]
pub(super) use on_windows::Web;
#[cfg(not(windows))]
pub(super) use elsewhere::Web;

#[cfg(windows)]
mod on_windows {
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;

    use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex};
    use gpui_kit::prelude::FluentBuilder as _;
    use gpui_kit::*;
    use web_pane::{
        BrowserEvent, BrowserOptions, BrowserView, ColorScheme, OverlayKind, OverlayToken,
        Profile, ReservedShortcut, WebLayer,
    };

    use super::super::Shell;
    use super::super::actions::RunCommand;
    use super::super::overlays;
    use super::clip_markdown;
    use crate::branding::APP_ID;
    use crate::commands::Command;
    use crate::panes::PaneKind;
    use crate::ui;

    /// The name the toolbar shows for the one profile there is so far.
    const PROFILE_NAME: &str = "Main";
    /// Where a new Browser pane starts.
    const HOME_PAGE: &str = "https://www.google.com/";
    /// The sites of an SNS Columns pane, left to right. Each is the real
    /// site in its own browser: the user signs in and acts by hand.
    const SOCIAL_SITES: [&str; 3] = [
        "https://www.instagram.com/",
        "https://x.com/",
        "https://www.tiktok.com/",
    ];
    /// Key context of gpui-kit's popup menus (menu bar, context menus).
    const POPUP_MENU_CONTEXT: &str = "PopupMenu";

    struct BrowserPane {
        view: Entity<BrowserView>,
        _events: Subscription,
    }

    /// The window's web views and what guards overlays against them.
    pub struct Web {
        layer: WebLayer,
        /// The views by (section id, pane id, slot): slot 0 of a Browser
        /// pane, one slot per site of an SNS Columns pane.
        panes: HashMap<(u32, u32, usize), BrowserPane>,
        /// Held while native UI shows over the panes: pages are pictures.
        guard: Option<OverlayToken>,
        /// The profile's data folder; `None` when the system names no place
        /// for app data (then no browser opens).
        profile_dir: Option<PathBuf>,
        /// The address the next new Browser pane starts at.
        next_url: Option<String>,
    }

    impl Web {
        /// `scratch`: keep the profile in the temporary folder, for runs
        /// that must not touch the user's cookies and logins (`--fresh`).
        pub fn new(scratch: bool, cx: &mut App) -> Self {
            web_pane::init(cx);
            let base = if scratch {
                Some(std::env::temp_dir().join(format!("{APP_ID}-fresh")))
            } else {
                dirs::data_local_dir().map(|dir| dir.join(APP_ID))
            };
            Self {
                layer: WebLayer::new(),
                panes: HashMap::new(),
                guard: None,
                profile_dir: base.map(|base| base.join("browser").join("profiles").join("main")),
                next_url: None,
            }
        }
    }

    /// The registry's keys that work everywhere, so they keep working while
    /// a page has the keyboard.
    fn reserved_shortcuts() -> Vec<ReservedShortcut> {
        Command::all()
            .into_iter()
            .filter(|command| command.key_context().is_none())
            .filter_map(|command| {
                let key = command.key()?;
                ReservedShortcut::new(key, RunCommand(command)).ok()
            })
            .collect()
    }

    /// The card colour as bytes, painted under the page.
    fn page_background(cx: &App) -> (u8, u8, u8) {
        let colour = Rgba::from(ui::card(cx));
        let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u8;
        (byte(colour.r), byte(colour.g), byte(colour.b))
    }

    /// Whether native UI that a page would cover is showing: a dialog (the
    /// palette, About, a confirmation), a notification, or a popup menu.
    ///
    /// `drawn`: whether the window has drawn a frame. Before the first one
    /// there is no focus path to read (GPUI asserts on it), and no menu.
    fn overlay_showing(drawn: bool, window: &mut Window, cx: &mut App) -> bool {
        window.has_active_dialog(cx)
            || !window.notifications(cx).is_empty()
            || (drawn
                && window
                    .context_stack()
                    .iter()
                    .any(|context| context.contains(POPUP_MENU_CONTEXT)))
    }

    impl Shell {
        /// Once per frame, in the window root: lets the layer hide pages
        /// the frame did not paint.
        pub(in super::super) fn web_tracker(&self) -> Option<AnyElement> {
            Some(self.web.layer.tracker().into_any_element())
        }

        /// The browser of a pane, to draw as its body.
        pub(in super::super) fn browser_view(&self, section: u32, pane: u32) -> Option<AnyElement> {
            let pane = self.web.panes.get(&(section, pane, 0))?;
            Some(pane.view.clone().into_any_element())
        }

        /// The sites of an SNS Columns pane side by side, each in its own
        /// browser. As many columns show as fit at their minimum width; the
        /// rest wrap out of sight, and a page that is not drawn is hidden
        /// and then suspended by the layer, so only what shows runs.
        pub(in super::super) fn social_columns(&self, section: u32, pane: u32, cx: &App) -> Option<AnyElement> {
            let border = cx.theme().border;
            let columns: Vec<AnyElement> = (0..SOCIAL_SITES.len())
                .filter_map(|slot| self.web.panes.get(&(section, pane, slot)))
                .enumerate()
                .map(|(index, column)| {
                    div()
                        .flex_1()
                        .min_w(px(ui::SOCIAL_COLUMN_MIN_WIDTH))
                        .h_full()
                        .when(index > 0, |column| column.border_l_1().border_color(border))
                        .child(column.view.clone())
                        .into_any_element()
                })
                .collect();
            if columns.is_empty() {
                return None;
            }
            Some(
                h_flex()
                    .size_full()
                    .flex_wrap()
                    .items_start()
                    .overflow_hidden()
                    .children(columns)
                    .into_any_element(),
            )
        }

        /// The page title of a pane's browser, for its tab.
        pub(in super::super) fn browser_title(&self, section: u32, pane: u32, cx: &App) -> Option<String> {
            let title = self.web.panes.get(&(section, pane, 0))?.view.read(cx).title();
            (!title.trim().is_empty()).then(|| title.trim().to_string())
        }

        /// Opens a Browser pane at `url`.
        pub fn browse(&mut self, url: String, cx: &mut Context<Self>) {
            self.web.next_url = Some(url);
            self.open(PaneKind::Browser, cx);
        }

        /// Two panes swapped what they show: their browsers go with it.
        pub(in super::super) fn swap_browsers(&mut self, section: u32, a: u32, b: u32) {
            let keys: Vec<(u32, u32, usize)> = self
                .web
                .panes
                .keys()
                .filter(|key| key.0 == section && (key.1 == a || key.1 == b))
                .copied()
                .collect();
            let moved: Vec<_> = keys
                .into_iter()
                .filter_map(|key| Some((key, self.web.panes.remove(&key)?)))
                .collect();
            for ((_, pane, slot), view) in moved {
                let target = if pane == a { b } else { a };
                self.web.panes.insert((section, target, slot), view);
            }
        }

        /// Keeps the browsers in step with the panes: one per Browser pane
        /// and one per site of an SNS Columns pane. Closes those whose pane
        /// is gone, opens those of the active section that are missing (a
        /// pane of another section opens its browsers when first shown),
        /// and keeps the overlay guard in step. Called at the start of a
        /// frame.
        pub(in super::super) fn sync_browsers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let browser_panes = |section: &crate::sections::Section| {
                let id = section.id;
                section
                    .panes
                    .leaf_ids()
                    .into_iter()
                    .flat_map(|pane| {
                        let slots = match section.panes.kind_of(pane) {
                            Some(PaneKind::Browser) => 1,
                            Some(PaneKind::Social) => SOCIAL_SITES.len(),
                            _ => 0,
                        };
                        (0..slots).map(move |slot| (id, pane, slot))
                    })
                    .collect::<Vec<_>>()
            };
            let live: HashSet<(u32, u32, usize)> = self
                .sections
                .items()
                .iter()
                .flat_map(browser_panes)
                .collect();
            // Dropping a view closes its page.
            self.web.panes.retain(|key, _| live.contains(key));

            let active = self.sections.active();
            let missing: Vec<((u32, u32, usize), Option<&'static str>)> = browser_panes(active)
                .into_iter()
                .filter(|key| !self.web.panes.contains_key(key))
                .map(|key| {
                    let site = match active.panes.kind_of(key.1) {
                        Some(PaneKind::Social) => SOCIAL_SITES.get(key.2).copied(),
                        _ => None,
                    };
                    (key, site)
                })
                .collect();
            for (key, site) in missing {
                self.open_browser(key, site, window, cx);
            }

            // Changing the guard refreshes the window, so it waits until
            // this frame is drawn.
            let drawn = self.web.layer.frames() > 0;
            if overlay_showing(drawn, window, cx) != self.web.guard.is_some() {
                let shell = cx.entity().downgrade();
                window.defer(cx, move |window, cx| {
                    let _ = shell.update(cx, |shell, cx| shell.guard_pages(window, cx));
                });
            }
        }

        /// Opens the browser for `key`. `site`: the fixed address of an SNS
        /// column; a Browser pane starts at the address asked for, or home.
        fn open_browser(
            &mut self,
            key: (u32, u32, usize),
            site: Option<&'static str>,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let Some(folder) = self.web.profile_dir.clone() else {
                return;
            };
            let mut options = BrowserOptions::new(Profile::new(PROFILE_NAME, folder));
            options.settings.home_page = HOME_PAGE.into();
            // The app is dark; pages that follow the preference match it.
            options.settings.color_scheme = ColorScheme::Dark;
            options.start_url = match site {
                Some(site) => {
                    // A column's home is its site.
                    options.settings.home_page = site.into();
                    Some(site.to_string())
                }
                None => self.web.next_url.take(),
            };
            options.reserved = reserved_shortcuts();
            options.card_radius = ui::CARD_RADIUS;
            options.card_border = ui::CARD_BORDER;
            options.page_background = page_background(cx);
            let layer = self.web.layer.clone();
            let view = cx.new(|cx| BrowserView::new(&layer, options, window, cx));
            let events = cx.subscribe_in(
                &view,
                window,
                |shell, view, event: &BrowserEvent, window, cx| {
                    shell.on_browser_event(view, event, window, cx);
                },
            );
            self.web.panes.insert(
                key,
                BrowserPane {
                    view,
                    _events: events,
                },
            );
        }

        /// Where a browser sits now (panes swap, so it is looked up).
        fn pane_of(&self, view: &Entity<BrowserView>) -> Option<(u32, u32)> {
            self.web
                .panes
                .iter()
                .find(|(_, pane)| pane.view == *view)
                .map(|(key, _)| (key.0, key.1))
        }

        fn on_browser_event(
            &mut self,
            view: &Entity<BrowserView>,
            event: &BrowserEvent,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            match event {
                // A click in the page never reaches GPUI: the pane takes
                // the shell's focus here instead.
                BrowserEvent::FocusChanged(true) => {
                    if let Some((section, pane)) = self.pane_of(view) {
                        self.focus_pane(section, pane, cx);
                    }
                }
                // The tab shows the page title.
                BrowserEvent::TitleChanged(_) => cx.notify(),
                // Until clips have a home of their own, a clip goes to the
                // clipboard as Markdown, ready to paste into a note.
                BrowserEvent::Clipped(clip) => {
                    let text = clip_markdown(&clip.title, &clip.url, &clip.selection);
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                    overlays::notify_info("Copied the clip as Markdown.".to_string(), window, cx);
                }
                BrowserEvent::ClipFailed(reason) => {
                    overlays::notify_warning(format!("Could not clip the page: {reason}"), window, cx);
                }
                _ => {}
            }
        }

        /// Swaps the pages for pictures while native UI shows over the
        /// panes, and brings them back when it is gone.
        fn guard_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let showing = overlay_showing(self.web.layer.frames() > 0, window, cx);
            match (showing, self.web.guard.take()) {
                (true, None) => {
                    let token = self
                        .web
                        .layer
                        .begin_overlay(OverlayKind::Modal, None, window, cx);
                    self.web.guard = Some(token);
                }
                (false, Some(token)) => self.web.layer.end_overlay(token, window),
                (_, token) => self.web.guard = token,
            }
        }
    }
}

#[cfg(not(windows))]
mod elsewhere {
    use gpui_kit::*;

    use super::super::Shell;
    use crate::panes::PaneKind;

    /// No embedded browser on this platform yet.
    pub struct Web;

    impl Web {
        pub fn new(_scratch: bool, _cx: &mut App) -> Self {
            Self
        }
    }

    impl Shell {
        pub(in super::super) fn web_tracker(&self) -> Option<AnyElement> {
            None
        }

        pub(in super::super) fn browser_view(&self, _section: u32, _pane: u32) -> Option<AnyElement> {
            None
        }

        pub(in super::super) fn social_columns(&self, _section: u32, _pane: u32, _cx: &App) -> Option<AnyElement> {
            None
        }

        pub(in super::super) fn browser_title(&self, _section: u32, _pane: u32, _cx: &App) -> Option<String> {
            None
        }

        pub fn browse(&mut self, _url: String, cx: &mut Context<Self>) {
            self.open(PaneKind::Browser, cx);
        }

        pub(in super::super) fn swap_browsers(&mut self, _section: u32, _a: u32, _b: u32) {}

        pub(in super::super) fn sync_browsers(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}
    }
}

#[cfg(test)]
mod tests {
    use super::clip_markdown;

    #[test]
    fn a_clip_is_a_quote_and_a_link() {
        assert_eq!(
            clip_markdown("Example Domain", "https://example.com/", "first line\nsecond line  "),
            "> first line\n> second line\n\n[Example Domain](https://example.com/)"
        );
        // An empty line inside the selection keeps the quote in one block.
        assert_eq!(
            clip_markdown("T", "https://a.example/", "a\n\nb"),
            "> a\n>\n> b\n\n[T](https://a.example/)"
        );
    }

    #[test]
    fn a_clip_without_a_selection_is_only_the_link() {
        assert_eq!(
            clip_markdown("Example", "https://example.com/", "  \n "),
            "[Example](https://example.com/)"
        );
        // No title: the address is the link text.
        assert_eq!(
            clip_markdown(" ", "https://example.com/", ""),
            "[https://example.com/](https://example.com/)"
        );
        // Brackets in a title do not end the link text.
        assert_eq!(
            clip_markdown("[News] today", "https://n.example/", ""),
            "[\\[News\\] today](https://n.example/)"
        );
    }
}
