//! Browser panes: every Browser pane holds real embedded browsers (the
//! `web-pane` crate, WebView2), one per tab, and every SNS Columns pane
//! holds one per column, side by side. Windows only for now; elsewhere the
//! panes keep their placeholders.
//!
//! A Preview pane showing a video, a sound or a PDF holds one more: a
//! locked view that can show files of the open folder and nothing else. It
//! runs no page script, has no network and starts every file paused.
//!
//! A web page is a native child window, so it draws over everything GPUI
//! draws. Two things follow. The window root renders the layer's tracker,
//! which hides pages a frame did not paint (another section, a closed
//! pane, a tab that is not showing). And while a dialog, a menu or a
//! notification shows, the pages are swapped for pictures of themselves
//! (`guard_pages`), or they would cover it.

use gpui_kit::SharedString;

/// One page of a Browser pane, or one column of an SNS Columns pane, for
/// its tab in the pane's strip.
#[derive(Clone)]
pub(super) struct PageTab {
    pub id: usize,
    pub title: SharedString,
    /// Whether it is the page the pane shows (the selected column).
    pub active: bool,
    /// A site's mark and its colour (0xRRGGBB), for a column: the tab
    /// shows them instead of the pane's icon.
    pub mark: Option<(&'static str, u32)>,
}

/// The site of a web address, for naming a tab before its page has a title:
/// `https://www.example.com/a` is `example.com`. `None` for anything that is
/// not a web address. Pure, tested without a window.
pub(crate) fn site_name(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    // Without a user name or a port.
    let host = host.rsplit('@').next()?.split(':').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then_some(host)
}

/// A clip as Markdown for the clipboard: the selected text as a quote, then
/// a link to the page, written as the saved note writes them (the page's
/// text escaped, the link unbreakable). Pure, tested without a window.
pub(crate) fn clip_markdown(title: &str, url: &str, selection: &str) -> String {
    let link = app_core::markdown_link(title, url);
    let selection = selection.trim();
    if selection.is_empty() {
        return link;
    }
    let lines: Vec<&str> = selection.lines().map(str::trim_end).collect();
    format!("{}\n\n{link}", app_core::quote_markdown(&lines.join("\n")))
}

#[cfg(windows)]
pub(super) use on_windows::Web;
#[cfg(not(windows))]
pub(super) use elsewhere::Web;

#[cfg(windows)]
mod on_windows {
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;
    use std::time::{Duration, UNIX_EPOCH};

    use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
    use gpui_kit::*;
    use web_pane::local::{MediaKind, media_kind};
    use web_pane::{
        BrowserEvent, BrowserOptions, BrowserView, ColorScheme, LocalFolder, NewWindowAction,
        OverlayKind, OverlayToken, PostPress, PressOutcome, Profile, ReservedShortcut, WebLayer,
    };

    use super::super::Shell;
    use super::super::actions::RunCommand;
    use super::super::overlays;
    use super::{PageTab, clip_markdown};
    use crate::branding::APP_ID;
    use crate::clip_io;
    use crate::commands::Command;
    use crate::extract_io;
    use crate::pane_state::{self, PaneKey};
    use crate::panes::PaneKind;
    use crate::persist::SavedPages;
    use crate::tabs::{Closed, TabSet};
    use crate::ui;

    /// The name the toolbar shows for the one profile there is so far.
    const PROFILE_NAME: &str = "Main";
    /// Where a new Browser tab starts.
    const HOME_PAGE: &str = "https://www.google.com/";
    /// A tab's name until its page has a title.
    const NEW_TAB_TITLE: &str = "New Tab";
    /// The profile of the media views: its name, and its folder beside the
    /// browsing profile's. Nothing is ever signed in to or installed here.
    const FILES_PROFILE_NAME: &str = "Files";
    const FILES_PROFILE_FOLDER: &str = "files";
    /// The made-up host the open folder is served under inside a media
    /// view. It ends in a reserved name, so it can never be a real site.
    const MEDIA_HOST: &str = "workspace-files.invalid";
    /// Key context of gpui-kit's popup menus (menu bar, context menus).
    const POPUP_MENU_CONTEXT: &str = "PopupMenu";
    /// How long an SNS column stays awake while hidden (another section is
    /// shown) before WebView2 may suspend it, in seconds. Three busy sites
    /// add up, so sooner than a Browser tab (web-pane's default, 300).
    const COLUMN_SUSPEND_SECS: u64 = 30;

    /// A view's place: section id, pane id, and the tab id (Browser pane)
    /// or column id (SNS Columns pane).
    type Key = (u32, u32, usize);

    /// What a clip's message says besides where it was saved: whether it
    /// was copied, whether its link was cleaned, and where its selection
    /// was cut (in characters).
    #[derive(Clone, Copy)]
    struct Saying {
        copied: bool,
        cleaned: bool,
        cut_at: Option<usize>,
    }

    struct BrowserPane {
        view: Entity<BrowserView>,
        _events: Subscription,
    }

    /// The locked view of a Preview pane that plays a file.
    struct MediaPane {
        view: Entity<BrowserView>,
        /// The folder it can show files of.
        root: PathBuf,
        /// The file it shows, as a path inside the folder.
        shown: String,
        _events: Subscription,
    }

    /// The note kind of what a page's extract script read.
    fn note_kind(kind: web_pane::ExtractKind) -> app_core::ExtractKind {
        match kind {
            web_pane::ExtractKind::Text => app_core::ExtractKind::Text,
            web_pane::ExtractKind::Links => app_core::ExtractKind::Links,
            web_pane::ExtractKind::Table => app_core::ExtractKind::Table,
            web_pane::ExtractKind::List => app_core::ExtractKind::List,
        }
    }

    /// The page's extract script for a command's kind.
    fn page_kind(kind: app_core::ExtractKind) -> web_pane::ExtractKind {
        match kind {
            app_core::ExtractKind::Text => web_pane::ExtractKind::Text,
            app_core::ExtractKind::Links => web_pane::ExtractKind::Links,
            app_core::ExtractKind::Table => web_pane::ExtractKind::Table,
            app_core::ExtractKind::List => web_pane::ExtractKind::List,
        }
    }

    /// The window's web views and what guards overlays against them.
    pub struct Web {
        layer: WebLayer,
        panes: HashMap<Key, BrowserPane>,
        /// The tabs of each Browser pane, by (section id, pane id).
        tabs: HashMap<(u32, u32), TabSet>,
        /// The address a page starts at, kept while its tab lives: it
        /// stands in until the page has an address of its own.
        start_urls: HashMap<Key, String>,
        /// The media views, by (section id, pane id) of their Preview pane.
        media: HashMap<(u32, u32), MediaPane>,
        /// Held while native UI shows over the panes: pages are pictures.
        guard: Option<OverlayToken>,
        /// The profile's data folder; `None` when the system names no place
        /// for app data (then no browser opens).
        profile_dir: Option<PathBuf>,
        /// The address the next new Browser pane starts at.
        next_url: Option<String>,
        /// Pages from the saved layout, opened once the first frame knows
        /// the panes.
        restore: Vec<SavedPages>,
        /// An automated or fresh run (`--fresh`): it also leaves the
        /// user's clipboard alone.
        scratch: bool,
        /// The page that has the keyboard, if one does: a click into an SNS
        /// column's page selects that column.
        page_focus: Option<Key>,
        /// The posts (by status number) whose Clip button was pressed and
        /// whose note is being saved: a second press waits for the first.
        posts_in_flight: HashSet<String>,
    }

    impl Web {
        /// `scratch`: keep the profile in the temporary folder, for runs
        /// that must not touch the user's cookies and logins (`--fresh`).
        /// `restore`: the pages that were open when the layout was saved.
        pub fn new(scratch: bool, restore: Vec<SavedPages>, cx: &mut App) -> Self {
            web_pane::init(cx);
            let base = if scratch {
                Some(std::env::temp_dir().join(format!("{APP_ID}-fresh")))
            } else {
                dirs::data_local_dir().map(|dir| dir.join(APP_ID))
            };
            Self {
                layer: WebLayer::new(),
                panes: HashMap::new(),
                tabs: HashMap::new(),
                start_urls: HashMap::new(),
                media: HashMap::new(),
                guard: None,
                profile_dir: base.map(|base| base.join("browser").join("profiles").join("main")),
                next_url: None,
                restore,
                scratch,
                page_focus: None,
                posts_in_flight: HashSet::new(),
            }
        }

        /// The page of a Browser tab or an SNS column, by its place.
        pub(in super::super) fn page(&self, key: Key) -> Option<&Entity<BrowserView>> {
            self.panes.get(&key).map(|pane| &pane.view)
        }

        /// The layer the pages are drawn in: native UI over them is
        /// announced to it (the SNS row's More menu, `social_deck`).
        pub(in super::super) fn layer(&self) -> &WebLayer {
            &self.layer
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

    /// What pages that follow the system's light or dark preference are
    /// told: the app's theme, so they match it. Set when a browser opens.
    fn color_scheme(cx: &App) -> ColorScheme {
        if cx.theme().is_dark() {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        }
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

        /// The page a Browser pane shows (its showing tab), as its body.
        pub(in super::super) fn browser_view(&self, section: u32, pane: u32) -> Option<AnyElement> {
            let tab = self.web.tabs.get(&(section, pane))?.active();
            let pane = self.web.panes.get(&(section, pane, tab))?;
            Some(pane.view.clone().into_any_element())
        }

        /// The pages of a Browser pane, left to right, for its tab strip.
        pub(in super::super) fn browser_tabs(&self, section: u32, pane: u32, cx: &App) -> Option<Vec<PageTab>> {
            let tabs = self.web.tabs.get(&(section, pane))?;
            let pages = tabs
                .ids()
                .iter()
                .map(|id| {
                    let title = self
                        .web
                        .panes
                        .get(&(section, pane, *id))
                        .map(|page| page.view.read(cx).title().trim().to_string())
                        .filter(|title| !title.is_empty());
                    // Not loaded yet: the site it will open names it.
                    let title = title.or_else(|| {
                        let url = self.web.start_urls.get(&(section, pane, *id))?;
                        super::site_name(url).map(str::to_string)
                    });
                    PageTab {
                        id: *id,
                        title: title.map_or_else(|| NEW_TAB_TITLE.into(), SharedString::from),
                        active: *id == tabs.active(),
                        mark: None,
                    }
                })
                .collect();
            Some(pages)
        }

        /// The open pages as they are saved with the layout: per Browser
        /// pane, the addresses in tab order and which one shows. A tab that
        /// has not loaded yet is saved with the address it will open.
        pub(in super::super) fn saved_pages(&self, cx: &App) -> Vec<SavedPages> {
            let mut saved: Vec<SavedPages> = self
                .web
                .tabs
                .iter()
                .filter_map(|(pane, tabs)| {
                    let mut active = 0;
                    let mut urls = Vec::new();
                    for tab in tabs.ids() {
                        let key = (pane.0, pane.1, *tab);
                        let shown = self
                            .web
                            .panes
                            .get(&key)
                            .map(|page| page.view.read(cx).url().to_string())
                            .filter(|url| !url.is_empty());
                        let Some(url) = shown.or_else(|| self.web.start_urls.get(&key).cloned()) else {
                            continue;
                        };
                        if *tab == tabs.active() {
                            active = urls.len();
                        }
                        urls.push(url);
                    }
                    (!urls.is_empty()).then(|| SavedPages {
                        section: pane.0,
                        pane: pane.1,
                        urls,
                        active,
                    })
                })
                .collect();
            // A stable order, so an unchanged layout saves as the same text.
            saved.sort_by_key(|entry| (entry.section, entry.pane));
            saved
        }

        /// Opens a tab in a Browser pane, at `url` or at home, and shows it.
        /// A page the pane has open already shows in its own tab instead
        /// (`open_where::same_page`). False when the pane is not a Browser
        /// pane or holds as many tabs as it can.
        pub(in super::super) fn new_browser_tab(
            &mut self,
            section: u32,
            pane: u32,
            url: Option<String>,
            cx: &mut Context<Self>,
        ) -> bool {
            if let Some(tab) = url.as_deref().and_then(|url| self.tab_showing(section, pane, url, cx)) {
                self.activate_browser_tab(section, pane, tab, cx);
                return true;
            }
            let Some(id) = self
                .web
                .tabs
                .get_mut(&(section, pane))
                .and_then(TabSet::add)
            else {
                return false;
            };
            if let Some(url) = url {
                self.web.start_urls.insert((section, pane, id), url);
            }
            cx.notify();
            true
        }

        /// The tab of a Browser pane that shows `url`'s page, or will once
        /// it loads.
        fn tab_showing(&self, section: u32, pane: u32, url: &str, cx: &App) -> Option<usize> {
            let tabs = self.web.tabs.get(&(section, pane))?;
            tabs.ids().iter().copied().find(|tab| {
                let key = (section, pane, *tab);
                let shown = self.web.panes.get(&key).map(|page| page.view.read(cx).url().to_string());
                shown
                    .filter(|shown| !shown.is_empty())
                    .or_else(|| self.web.start_urls.get(&key).cloned())
                    .is_some_and(|open| crate::open_where::same_page(&open, url))
            })
        }

        /// How many pages a Browser pane holds.
        pub(in super::super) fn page_count(&self, section: u32, pane: u32) -> usize {
            self.web.tabs.get(&(section, pane)).map_or(0, TabSet::len)
        }

        pub(in super::super) fn activate_browser_tab(
            &mut self,
            section: u32,
            pane: u32,
            tab: usize,
            cx: &mut Context<Self>,
        ) {
            if let Some(tabs) = self.web.tabs.get_mut(&(section, pane)) {
                if tabs.active() != tab && tabs.activate(tab) {
                    cx.notify();
                }
            }
        }

        pub(in super::super) fn step_browser_tab(
            &mut self,
            section: u32,
            pane: u32,
            forward: bool,
            cx: &mut Context<Self>,
        ) {
            if let Some(tabs) = self.web.tabs.get_mut(&(section, pane)) {
                if tabs.step(forward) {
                    cx.notify();
                }
            }
        }

        /// A page's tab was dropped on another tab of its pane.
        pub(in super::super) fn move_browser_tab(
            &mut self,
            section: u32,
            pane: u32,
            tab: usize,
            target: usize,
            cx: &mut Context<Self>,
        ) {
            if let Some(tabs) = self.web.tabs.get_mut(&(section, pane)) {
                if tabs.move_to(tab, target) {
                    cx.notify();
                }
            }
        }

        /// Closes a tab and its page. Closing the only tab closes the pane.
        pub(in super::super) fn close_browser_tab(
            &mut self,
            section: u32,
            pane: u32,
            tab: usize,
            cx: &mut Context<Self>,
        ) {
            let closed = self
                .web
                .tabs
                .get_mut(&(section, pane))
                .map_or(Closed::Unknown, |tabs| tabs.close(tab));
            match closed {
                Closed::Tab => {
                    // Dropping the view closes its page.
                    self.web.panes.remove(&(section, pane, tab));
                    self.web.start_urls.remove(&(section, pane, tab));
                    cx.notify();
                }
                Closed::Last => self.close_pane(section, pane, cx),
                Closed::Unknown => {}
            }
        }

        /// Ctrl+W in a Browser pane with several tabs closes the showing
        /// tab, as in a browser. False when the focused pane has no tab to
        /// close, so the pane itself closes.
        pub(in super::super) fn close_focused_tab(&mut self, cx: &mut Context<Self>) -> bool {
            let active = self.sections.active();
            let (section, pane) = (active.id, active.panes.focused());
            match self.web.tabs.get(&(section, pane)) {
                Some(tabs) if tabs.len() > 1 => {
                    let tab = tabs.active();
                    self.close_browser_tab(section, pane, tab, cx);
                    true
                }
                _ => false,
            }
        }

        /// New Browser Tab (menu and palette; no key): a new page in the
        /// focused Browser pane; from any other pane, in the section's
        /// Browser pane if it has one (not one more pane), else a Browser
        /// pane.
        pub fn new_tab_in_focused(&mut self, cx: &mut Context<Self>) {
            let active = self.sections.active();
            let (section, pane) = (active.id, active.panes.focused());
            if active.panes.kind_of(pane) == Some(PaneKind::Browser) {
                self.new_browser_tab(section, pane, None, cx);
                return;
            }
            let browser = active
                .panes
                .leaf_ids()
                .into_iter()
                .find(|pane| active.panes.kind_of(*pane) == Some(PaneKind::Browser));
            match browser {
                Some(pane) if self.new_browser_tab(section, pane, None, cx) => {
                    self.sections.active_mut().panes.focus(pane);
                }
                _ => self.open(PaneKind::Browser, cx),
            }
        }

        /// Opens a Browser pane at `url`. When the section has no room for
        /// one, nothing opens (the status bar says why) and the address is
        /// not kept for a later pane.
        pub fn browse(&mut self, url: String, cx: &mut Context<Self>) {
            self.web.next_url = Some(url);
            if self.open_view(PaneKind::Browser, cx).is_none() {
                self.web.next_url = None;
            }
        }

        /// Shows `url` in the active section's SNS column of the site
        /// `site_id`, and brings that column to the front. False, changing
        /// nothing, when the section has no such column showing a page.
        pub(in super::super) fn open_in_column(&mut self, site_id: &str, url: &str, cx: &mut Context<Self>) -> bool {
            let active = self.sections.active();
            let section = active.id;
            let Some(pane) = active
                .panes
                .leaf_ids()
                .into_iter()
                .find(|pane| active.panes.kind_of(*pane) == Some(PaneKind::Social))
            else {
                return false;
            };
            let Some(column) = self
                .social
                .items()
                .iter()
                .find(|column| column.site.id == site_id)
                .map(|column| column.id)
            else {
                return false;
            };
            let Some(page) = self.web.panes.get(&(section, pane, column)) else {
                return false;
            };
            let view = page.view.clone();
            if view.update(cx, |view, cx| view.load_url(url, cx)).is_err() {
                return false;
            }
            self.select_column(column, cx);
            self.sections.active_mut().panes.focus(pane);
            cx.notify();
            true
        }

        /// Opens each address in a tab of its own in the active section's
        /// Browser pane (a new pane when there is none) and shows the first.
        /// Returns how many opened: a pane full of tabs takes fewer.
        pub(in super::super) fn open_in_browser_tabs(&mut self, urls: Vec<String>, cx: &mut Context<Self>) -> usize {
            if urls.is_empty() {
                return 0;
            }
            let active = self.sections.active();
            let section = active.id;
            let existing = active
                .panes
                .leaf_ids()
                .into_iter()
                .find(|pane| active.panes.kind_of(*pane) == Some(PaneKind::Browser));
            let (pane, fresh) = match existing {
                Some(pane) => (pane, false),
                // Within the section's limit, never in place of a view.
                None => match self.open_view(PaneKind::Browser, cx) {
                    Some(pane) => (pane, true),
                    None => return 0,
                },
            };
            // A page the pane has open already keeps its tab.
            let open: Vec<Option<usize>> = urls
                .iter()
                .map(|url| if fresh { None } else { self.tab_showing(section, pane, url, cx) })
                .collect();
            let tabs = self.web.tabs.entry((section, pane)).or_default();
            let mut opened = Vec::new();
            for (index, url) in urls.into_iter().enumerate() {
                if let Some(tab) = open[index] {
                    opened.push(tab);
                    continue;
                }
                // A new pane's one tab takes the first page.
                let tab = if index == 0 && fresh { Some(tabs.active()) } else { tabs.add() };
                let Some(tab) = tab else {
                    break;
                };
                self.web.start_urls.insert((section, pane, tab), url);
                opened.push(tab);
            }
            if let Some(first) = opened.first() {
                tabs.activate(*first);
            }
            self.sections.active_mut().panes.focus(pane);
            cx.notify();
            opened.len()
        }

        /// Two panes swapped what they show: their browsers go with it.
        pub(in super::super) fn swap_browsers(&mut self, section: u32, a: u32, b: u32) {
            let other = |pane: u32| if pane == a { b } else { a };
            let touched = |key: &Key| key.0 == section && (key.1 == a || key.1 == b);

            let keys: Vec<Key> = self.web.panes.keys().filter(|key| touched(key)).copied().collect();
            let moved: Vec<_> = keys
                .into_iter()
                .filter_map(|key| Some((key, self.web.panes.remove(&key)?)))
                .collect();
            for ((_, pane, slot), view) in moved {
                self.web.panes.insert((section, other(pane), slot), view);
            }

            let keys: Vec<Key> = self.web.start_urls.keys().filter(|key| touched(key)).copied().collect();
            let moved: Vec<_> = keys
                .into_iter()
                .filter_map(|key| Some((key, self.web.start_urls.remove(&key)?)))
                .collect();
            for ((_, pane, slot), url) in moved {
                self.web.start_urls.insert((section, other(pane), slot), url);
            }

            let first = self.web.tabs.remove(&(section, a));
            let second = self.web.tabs.remove(&(section, b));
            if let Some(tabs) = first {
                self.web.tabs.insert((section, b), tabs);
            }
            if let Some(tabs) = second {
                self.web.tabs.insert((section, a), tabs);
            }

            // A Preview's player goes along, so what plays goes on playing.
            let first = self.web.media.remove(&(section, a));
            let second = self.web.media.remove(&(section, b));
            if let Some(media) = first {
                self.web.media.insert((section, b), media);
            }
            if let Some(media) = second {
                self.web.media.insert((section, a), media);
            }

            // The page that has the keyboard is found at its new place.
            if let Some(key) = self.web.page_focus.filter(|key| touched(key)) {
                self.web.page_focus = Some((section, other(key.1), key.2));
            }
        }

        /// A pane moved to another section and has a new id there: its
        /// pages (a Browser pane's tabs, an SNS Columns pane's columns),
        /// their start addresses, its tabs and a Preview's player go with
        /// it, so nothing reloads or closes.
        pub(in super::super) fn move_browsers(&mut self, from: PaneKey, to: PaneKey) {
            pane_state::move_pane_tabs(&mut self.web.panes, from, to);
            pane_state::move_pane_tabs(&mut self.web.start_urls, from, to);
            pane_state::move_pane(&mut self.web.tabs, from, to);
            pane_state::move_pane(&mut self.web.media, from, to);
            self.web.page_focus = self.web.page_focus.map(|key| pane_state::moved_tab(key, from, to));
        }

        /// Keeps the browsers in step with the panes: one per tab of a
        /// Browser pane and one per column of an SNS Columns pane. Closes
        /// those whose pane, tab or column is gone, opens those of the
        /// active section that are missing (a pane of another section opens
        /// its browsers when first shown), and keeps the overlay guard in
        /// step. Called at the start of a frame.
        pub(in super::super) fn sync_browsers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            // Every Browser pane has its tabs, from one tab on.
            let browser_panes: HashSet<(u32, u32)> = self
                .sections
                .items()
                .iter()
                .flat_map(|section| {
                    let id = section.id;
                    section
                        .panes
                        .leaf_ids()
                        .into_iter()
                        .filter(|pane| section.panes.kind_of(*pane) == Some(PaneKind::Browser))
                        .map(move |pane| (id, pane))
                })
                .collect();
            self.web.tabs.retain(|key, _| browser_panes.contains(key));
            for key in &browser_panes {
                self.web.tabs.entry(*key).or_default();
            }
            // The saved layout's pages, once: each pane's tabs as they
            // were. A page loads when its tab is first shown.
            for entry in std::mem::take(&mut self.web.restore) {
                let pane = (entry.section, entry.pane);
                let Some(tabs) = self.web.tabs.get_mut(&pane) else {
                    continue;
                };
                let mut showing = None;
                for (index, url) in entry.urls.into_iter().enumerate() {
                    // The pane's first tab takes the first page.
                    let tab = if index == 0 { Some(tabs.active()) } else { tabs.add() };
                    let Some(tab) = tab else {
                        break;
                    };
                    self.web.start_urls.insert((pane.0, pane.1, tab), url);
                    if index <= entry.active {
                        showing = Some(tab);
                    }
                }
                if let Some(tab) = showing {
                    tabs.activate(tab);
                }
            }

            // Each view's place, with the fixed site of a column.
            let places = |section: &crate::sections::Section| -> Vec<(Key, Option<&'static str>)> {
                let id = section.id;
                let mut places = Vec::new();
                for pane in section.panes.leaf_ids() {
                    match section.panes.kind_of(pane) {
                        Some(PaneKind::Browser) => {
                            if let Some(tabs) = self.web.tabs.get(&(id, pane)) {
                                places.extend(tabs.ids().iter().map(|tab| ((id, pane, *tab), None)));
                            }
                        }
                        Some(PaneKind::Social) => places.extend(
                            self.social
                                .items()
                                .iter()
                                .map(|column| ((id, pane, column.id), Some(column.site.url))),
                        ),
                        _ => {}
                    }
                }
                places
            };
            let live: HashSet<Key> = self
                .sections
                .items()
                .iter()
                .flat_map(|section| places(section))
                .map(|(key, _)| key)
                .collect();
            let missing: Vec<(Key, Option<&'static str>)> = places(self.sections.active())
                .into_iter()
                .filter(|(key, _)| !self.web.panes.contains_key(key))
                .collect();
            // Dropping a view closes its page.
            self.web.panes.retain(|key, _| live.contains(key));
            self.web.start_urls.retain(|key, _| live.contains(key));
            for (key, site) in missing {
                self.open_browser(key, site, window, cx);
            }
            self.sync_media(window, cx);
            self.sync_column_menu(window);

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

        /// The file the Preview panes play in a media view, with the folder
        /// it is in: a video, a sound or a PDF the view can show. Images
        /// are drawn by the app itself, and other files have no viewer.
        fn playable(&self, cx: &App) -> Option<(PathBuf, String)> {
            let file = self.opened.preview.as_ref()?;
            let root = PathBuf::from(self.file_tree.read(cx).folder()?);
            let plays = matches!(
                media_kind(&file.name),
                Some(MediaKind::Video | MediaKind::Audio | MediaKind::Pdf)
            );
            // Asked of the view's own rule too: one place decides.
            let allowed = LocalFolder::new(MEDIA_HOST, root.clone()).url_of(&file.rel).is_ok();
            (plays && allowed).then(|| (root, file.rel.clone()))
        }

        /// Keeps a media view in every Preview pane of the active section
        /// while the opened file is one it plays, showing that file; closes
        /// the views of panes that are gone or have nothing to play.
        fn sync_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let playable = self.playable(cx);
            let preview_panes = |section: &crate::sections::Section| {
                let id = section.id;
                section
                    .panes
                    .leaf_ids()
                    .into_iter()
                    .filter(|pane| section.panes.kind_of(*pane) == Some(PaneKind::Preview))
                    .map(move |pane| (id, pane))
                    .collect::<Vec<_>>()
            };
            let live: HashSet<(u32, u32)> = match &playable {
                Some(_) => self.sections.items().iter().flat_map(preview_panes).collect(),
                None => HashSet::new(),
            };
            // Dropping a view closes its page; one made for another folder
            // cannot show this one.
            self.web
                .media
                .retain(|key, pane| live.contains(key) && playable.as_ref().is_some_and(|(root, _)| *root == pane.root));
            let Some((root, rel)) = playable else {
                return;
            };
            for key in preview_panes(self.sections.active()) {
                match self.web.media.get_mut(&key) {
                    Some(pane) if pane.shown == rel => {}
                    Some(pane) => {
                        pane.shown = rel.clone();
                        pane.view.update(cx, |view, cx| {
                            let _ = view.show_local(&rel, cx);
                        });
                    }
                    None => self.open_media(key, &root, &rel, window, cx),
                }
            }
        }

        /// Opens a locked view on `root` in a Preview pane, showing `rel`.
        fn open_media(
            &mut self,
            key: (u32, u32),
            root: &std::path::Path,
            rel: &str,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            // A profile of its own, beside the browsing one. Add-ons are
            // installed per profile and can read every page of theirs: kept
            // out of this one, none can reach the folder's files.
            let Some(folder) = self
                .web
                .profile_dir
                .as_ref()
                .and_then(|main| main.parent())
                .map(|profiles| profiles.join(FILES_PROFILE_FOLDER))
            else {
                return;
            };
            let mut options = BrowserOptions::new(Profile::new(FILES_PROFILE_NAME, folder));
            options.local = Some(LocalFolder::new(MEDIA_HOST, root));
            // The pane's own heading names the file.
            options.show_toolbar = false;
            options.settings.color_scheme = color_scheme(cx);
            options.reserved = reserved_shortcuts();
            options.card_radius = ui::CARD_RADIUS;
            options.card_border = ui::CARD_BORDER;
            options.page_background = page_background(cx);
            let layer = self.web.layer.clone();
            let view = cx.new(|cx| BrowserView::new(&layer, options, window, cx));
            view.update(cx, |view, cx| {
                let _ = view.show_local(rel, cx);
            });
            let events = cx.subscribe_in(
                &view,
                window,
                |shell, view, event: &BrowserEvent, window, cx| {
                    shell.on_browser_event(view, event, window, cx);
                },
            );
            self.web.media.insert(
                key,
                MediaPane {
                    view,
                    root: root.to_path_buf(),
                    shown: rel.to_string(),
                    _events: events,
                },
            );
        }

        /// The media view of a Preview pane under the file's heading, as
        /// the pane's body. `None` when the pane has nothing to play.
        pub(in super::super) fn media_view(&self, section: u32, pane: u32, cx: &App) -> Option<AnyElement> {
            let media = self.web.media.get(&(section, pane))?;
            let file = self.opened.preview.as_ref()?;
            Some(
                v_flex()
                    .size_full()
                    .child(
                        div()
                            .flex_none()
                            .px_4()
                            .pt_3()
                            .pb_2()
                            .child(crate::views::file_heading(file, cx)),
                    )
                    .child(div().flex_1().min_h_0().child(media.view.clone()))
                    .into_any_element(),
            )
        }

        /// Opens the browser for `key`. `site`: the fixed address of an SNS
        /// column. A Browser tab starts at the address it was opened for,
        /// or at home.
        fn open_browser(
            &mut self,
            key: Key,
            site: Option<&'static str>,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let Some(profile) = self.browsing_profile(cx) else {
                return;
            };
            let mut options = BrowserOptions::new(profile);
            options.settings.home_page = HOME_PAGE.into();
            // Pages that follow the preference match the app's theme.
            options.settings.color_scheme = color_scheme(cx);
            match site {
                Some(site) => {
                    // A column is its site: that is its home and its header
                    // is the shell's. A link to a new window opens beside
                    // it, in a Browser pane, so the feed keeps its place.
                    options.settings.home_page = site.into();
                    options.start_url = Some(site.to_string());
                    options.show_toolbar = false;
                    options.new_window = NewWindowAction::HostOpens;
                    options.settings.suspend_after_secs = COLUMN_SUSPEND_SECS;
                }
                None => {
                    // Kept until the page has an address of its own: a tab
                    // that is never shown still saves and names its page.
                    let asked = self.web.start_urls.get(&key).cloned();
                    // The address a pane was opened for is its first tab's.
                    options.start_url = asked.or_else(|| self.web.next_url.take());
                    // A link to a new window opens a tab beside this one.
                    options.new_window = NewWindowAction::HostOpens;
                }
            }
            options.reserved = reserved_shortcuts();
            options.card_radius = ui::CARD_RADIUS;
            options.card_border = ui::CARD_BORDER;
            options.page_background = page_background(cx);
            // A Clip button, the engagement score and promoted posts
            // hidden on X, in a tab and a column alike.
            options.post_page = self.post_page();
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

        /// The browsing profile's data folder (Browser panes and SNS
        /// columns); `None` when the system names no place for app data.
        pub(in super::super) fn browsing_profile_dir(&self) -> Option<PathBuf> {
            self.web.profile_dir.clone()
        }

        /// The browsing profile as its views open it: with the user's
        /// extensions when its browser runs them (`shell/extensions.rs`).
        pub(in super::super) fn browsing_profile(&self, cx: &mut App) -> Option<Profile> {
            let folder = self.web.profile_dir.clone()?;
            let extensions = self.browsing_starts_with_extensions(cx);
            Some(Profile::new(PROFILE_NAME, folder).with_extensions(extensions))
        }

        /// Every open view of the browsing profile.
        pub(in super::super) fn browsing_views(&self) -> Vec<Entity<BrowserView>> {
            self.web.panes.values().map(|pane| pane.view.clone()).collect()
        }

        /// Whether the page is a column of an SNS Columns pane.
        fn is_column(&self, view: &Entity<BrowserView>) -> bool {
            self.key_of(view).is_some_and(|(section, pane, _)| {
                self.sections
                    .index_of(section)
                    .and_then(|index| self.sections.items()[index].panes.kind_of(pane))
                    == Some(PaneKind::Social)
            })
        }

        /// The place of a page of a Browser or SNS Columns pane.
        fn key_of(&self, view: &Entity<BrowserView>) -> Option<Key> {
            self.web
                .panes
                .iter()
                .find(|(_, pane)| pane.view == *view)
                .map(|(key, _)| *key)
        }

        /// Clip Page (Ctrl+D): clips the showing tab of the focused Browser
        /// pane, or the selected column of the focused SNS Columns pane (the
        /// one its row lights; a click into a column's page selects it).
        /// Elsewhere it says there is no page to clip.
        pub fn clip_focused_page(&mut self, cx: &mut Context<Self>) {
            let active = self.sections.active();
            let (section, pane) = (active.id, active.panes.focused());
            let key = match active.panes.kind_of(pane) {
                Some(PaneKind::Browser) => self
                    .web
                    .tabs
                    .get(&(section, pane))
                    .map(|tabs| (section, pane, tabs.active())),
                Some(PaneKind::Social) => self.selected_column().map(|column| (section, pane, column)),
                _ => None,
            };
            match key.and_then(|key| self.web.panes.get(&key)) {
                Some(page) => page.view.update(cx, |page, cx| page.clip(cx)),
                None => self.show_status(
                    "There is no page to clip here. Clip from a Browser pane or an SNS column.",
                    cx,
                ),
            }
        }

        /// Extract Text, Links, Table and Pick Similar Items (palette and the
        /// Browser menu; no keys): reads the showing tab of the focused
        /// Browser pane, as its toolbar's Extract button does. Elsewhere it
        /// says there is no page to extract.
        pub fn extract_focused_page(&mut self, kind: app_core::ExtractKind, cx: &mut Context<Self>) {
            let active = self.sections.active();
            let (section, pane) = (active.id, active.panes.focused());
            let page = match active.panes.kind_of(pane) {
                Some(PaneKind::Browser) => self
                    .web
                    .tabs
                    .get(&(section, pane))
                    .and_then(|tabs| self.web.panes.get(&(section, pane, tabs.active()))),
                _ => None,
            };
            match page {
                Some(page) => page.view.update(cx, |page, cx| page.extract(page_kind(kind), cx)),
                None => self.show_status(
                    "There is no page to extract here. Extract reads the page of a Browser pane.",
                    cx,
                ),
            }
        }

        /// Where a browser sits now (panes swap, so it is looked up).
        fn pane_of(&self, view: &Entity<BrowserView>) -> Option<(u32, u32)> {
            self.web
                .panes
                .iter()
                .find(|(_, pane)| pane.view == *view)
                .map(|(key, _)| (key.0, key.1))
                .or_else(|| {
                    let media = self.web.media.iter().find(|(_, pane)| pane.view == *view);
                    media.map(|(key, _)| *key)
                })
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
                    self.web.page_focus = self.key_of(view);
                    if let Some((section, pane)) = self.pane_of(view) {
                        self.focus_pane(section, pane, cx);
                    }
                    // A click into a page goes past the SNS row's More menu.
                    self.close_column_menu(window, cx);
                    // A click into a column's page selects that column;
                    // nothing moves, it shows already.
                    if let Some(key) = self.web.page_focus.filter(|_| self.is_column(view)) {
                        self.select_column(key.2, cx);
                    }
                }
                BrowserEvent::FocusChanged(false) => {
                    if self.web.page_focus.is_some() && self.web.page_focus == self.key_of(view) {
                        self.web.page_focus = None;
                    }
                }
                // Tabs name their pages, and a column's buttons follow its
                // history and loading.
                BrowserEvent::TitleChanged(_)
                | BrowserEvent::UrlChanged(_)
                | BrowserEvent::LoadingStarted(_)
                | BrowserEvent::LoadingFinished { .. } => cx.notify(),
                // A link in an SNS column asked for a new window: a new tab
                // of the section's Browser pane (or a new Browser pane), as
                // a link in a note opens, so the column keeps its feed.
                BrowserEvent::NewWindowRequested {
                    url,
                    action: NewWindowAction::HostOpens,
                    ..
                } if self.is_column(view) => self.open_url(url.clone(), cx),
                // A link asked for a new window: a new tab beside its page.
                // In a pane that is full of tabs it opens in place.
                BrowserEvent::NewWindowRequested {
                    url,
                    action: NewWindowAction::HostOpens,
                    ..
                } => {
                    let opened = self
                        .pane_of(view)
                        .is_some_and(|(section, pane)| self.new_browser_tab(section, pane, Some(url.clone()), cx));
                    if !opened {
                        let url = url.clone();
                        view.update(cx, |view, cx| {
                            let _ = view.load_url(&url, cx);
                        });
                    }
                }
                BrowserEvent::Clipped(clip) => self.on_clipped(clip, window, cx),
                BrowserEvent::ClipFailed(reason) => {
                    overlays::notify_warning(format!("Could not clip the page: {reason}"), window, cx);
                }
                BrowserEvent::Extracted(extracted) => self.on_extracted(extracted, window, cx),
                // Said where it is seen, without a notification that would
                // freeze the pages.
                BrowserEvent::ExtractFailed { reason, .. } => {
                    let message = extract_io::failed_message(reason);
                    self.log_warning(&message, cx);
                    self.show_status(message, cx);
                }
                BrowserEvent::PickCancelled => {
                    self.show_status("Picking was cancelled. Nothing was saved.", cx);
                }
                BrowserEvent::PostPressed(press) => self.on_post_pressed(view, press, window, cx),
                // One line in the log per page left; not news for the
                // status bar.
                BrowserEvent::AdsHidden { site, count } => {
                    self.log_info(crate::post_insight::ads_hidden_line(site, *count), cx);
                }
                // Said where it is seen, without a notification that would
                // freeze the pages.
                BrowserEvent::PostPressRefused(reason) => {
                    self.log_warning(reason, cx);
                    self.show_status(reason.clone(), cx);
                }
                // The view shows these itself; the log keeps them.
                BrowserEvent::NavigationRefused { url, reason } => {
                    self.log_warning(format!("The browser refused {url} ({reason:?})"), cx);
                }
                BrowserEvent::CreationFailed(reason) => {
                    self.log_error(format!("A browser could not start: {reason}"), cx);
                }
                BrowserEvent::CertificateError { url, .. } => {
                    self.log_warning(format!("The certificate of {url} could not be verified"), cx);
                }
                BrowserEvent::ProcessFailed(code) => {
                    self.log_error(format!("A browser process failed (code {code})"), cx);
                }
                BrowserEvent::ExtensionsLoaded(report) => self.extensions_loaded(report.clone(), cx),
                // A page that is not on screen was suspended, or refused:
                // said in the log only, by its site.
                BrowserEvent::Suspended(result) => {
                    use crate::page_rest::{RestingPage, SuspendAnswer, suspend_line};
                    let page = view.read(cx);
                    let name = match super::site_name(page.url()) {
                        _ if page.local_folder().is_some() => RestingPage::File,
                        Some(site) => RestingPage::Site(site),
                        None => RestingPage::Unnamed,
                    };
                    let answer = SuspendAnswer {
                        result: result.as_ref().map(|ok| *ok).map_err(String::as_str),
                        refusals: page.suspend_refusals(),
                        playing_sound: page.is_playing_audio() == Some(true),
                        next_try: page.next_suspend_try(),
                    };
                    let line = suspend_line(name, answer);
                    self.log_info(line, cx);
                }
                _ => {}
            }
        }

        /// A clip goes to the clipboard as Markdown, ready to paste (not in
        /// a scratch run), and, with a folder open, is saved as a note in
        /// its `clips/` folder. Its address is cleaned first, for both. The
        /// disk is written off the UI thread.
        fn on_clipped(&mut self, clip: &web_pane::Clip, window: &mut Window, cx: &mut Context<Self>) {
            let at = UNIX_EPOCH + Duration::from_millis(clip.clipped_at_ms);
            let offset = clip_io::local_offset_minutes(at);
            let note = clip_io::from_browser(
                &clip.url,
                &clip.title,
                &clip.selection,
                clip.truncated,
                clip.clipped_at_ms,
                offset,
            );
            let saying = Saying {
                copied: !self.web.scratch,
                cleaned: clip_io::link_is_cleaned(&clip.url),
                cut_at: clip.truncated.then_some(web_pane::clip::MAX_SELECTION_CHARS),
            };
            if saying.copied {
                let text = clip_markdown(&note.title, &note.url, &note.selection);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            let Some(root) = self.file_tree.read(cx).folder().map(PathBuf::from) else {
                if saying.copied {
                    let message = "Copied the clip as Markdown. Open a folder to save clips.";
                    self.log_info(message, cx);
                    self.show_status(message, cx);
                } else {
                    // Nothing happened at all: that needs saying where it
                    // is seen.
                    overlays::notify_info("Open a folder to save clips.".to_string(), window, cx);
                }
                return;
            };
            let task = cx.background_spawn(async move { clip_io::save_into(&root, &note) });
            cx.spawn_in(window, async move |this, cx| {
                let saved = task.await;
                let _ = this.update_in(cx, |shell, window, cx| shell.clip_saved(saved, saying, window, cx));
            })
            .detach();
        }

        /// Says where a clip was saved, or why it was not. A saved clip is
        /// said in the status bar and the log, so no notification freezes
        /// the pages; a failure is a notification.
        fn clip_saved(
            &mut self,
            saved: Result<String, String>,
            saying: Saying,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let Saying { copied, cleaned, cut_at } = saying;
            match saved {
                Ok(path) => {
                    let message = clip_io::saved_message(&path, copied, cleaned, cut_at);
                    self.log_info(&message, cx);
                    self.show_status(message, cx);
                    // The file tree sees the new file by itself; search,
                    // links and the graph need the index to read it.
                    self.index.update(cx, |index, cx| index.reload_soon(cx));
                    self.clips_changed(cx);
                }
                // The reason is a sentence of its own.
                Err(reason) => {
                    self.log_warning(format!("Could not save a clip: {reason}"), cx);
                    let message = if copied {
                        format!("Could not save the clip: {reason} It was copied as Markdown.")
                    } else {
                        format!("Could not save the clip: {reason}")
                    };
                    overlays::notify_warning(message, window, cx);
                }
            }
        }

        /// The Clip button of a post on a page was pressed: what the post
        /// showed (untrusted data) becomes a clip note in the open folder's
        /// `clips/`, off the UI thread, unless the folder holds that post
        /// already. The button is told what came of it. Nothing is asked:
        /// a clip is small, and undone by deleting its file.
        fn on_post_pressed(
            &mut self,
            view: &Entity<BrowserView>,
            press: &PostPress,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let at = UNIX_EPOCH + Duration::from_millis(press.pressed_at_ms);
            let offset = clip_io::local_offset_minutes(at);
            let post = match clip_io::post_from_page(&press.json, press.pressed_at_ms, offset) {
                Ok(post) => post,
                Err(reason) => {
                    view.read(cx).answer_post(press, PressOutcome::Failed);
                    let message = format!("Could not clip the post: {reason}");
                    self.log_warning(&message, cx);
                    self.show_status(message, cx);
                    return;
                }
            };
            let handle = post.handle_label();
            let Some(root) = self.file_tree.read(cx).folder().map(PathBuf::from) else {
                view.read(cx).answer_post(press, PressOutcome::Failed);
                let message = format!("Could not clip {handle}'s post: open a folder to save clips.");
                self.log_info(&message, cx);
                self.show_status(message, cx);
                return;
            };
            let status = post.status.clone();
            if !self.web.posts_in_flight.insert(status.clone()) {
                view.read(cx).answer_post(press, PressOutcome::Failed);
                self.show_status(format!("{handle}'s post is being clipped already."), cx);
                return;
            }
            let (view, press) = (view.downgrade(), press.clone());
            let task = cx.background_spawn(async move { clip_io::save_post_into(&root, &post) });
            cx.spawn_in(window, async move |this, cx| {
                let saved = task.await;
                let _ = this.update_in(cx, |shell, _, cx| shell.post_saved(view, press, status, handle, saved, cx));
            })
            .detach();
        }

        /// Says what came of a post's clip in the status bar and the log,
        /// tells its button, and lists a new note at once.
        fn post_saved(
            &mut self,
            view: WeakEntity<BrowserView>,
            press: PostPress,
            status: String,
            handle: String,
            saved: Result<clip_io::PostSaved, String>,
            cx: &mut Context<Self>,
        ) {
            self.web.posts_in_flight.remove(&status);
            let outcome = match &saved {
                Ok(clip_io::PostSaved::New(_)) => PressOutcome::Saved,
                Ok(clip_io::PostSaved::Already(_)) => PressOutcome::Already,
                Err(_) => PressOutcome::Failed,
            };
            if let Some(view) = view.upgrade() {
                view.read(cx).answer_post(&press, outcome);
            }
            match saved {
                Ok(saved) => {
                    let message = clip_io::post_message(&handle, &saved);
                    self.log_info(&message, cx);
                    self.show_status(message, cx);
                    if matches!(saved, clip_io::PostSaved::New(_)) {
                        self.index.update(cx, |index, cx| index.reload_soon(cx));
                        self.clips_changed(cx);
                    }
                }
                Err(reason) => {
                    let message = format!("Could not clip {handle}'s post: {reason}");
                    self.log_warning(&message, cx);
                    self.show_status(message, cx);
                }
            }
        }

        /// The open pages follow the settings from their next page on.
        pub(in super::super) fn apply_post_clip_buttons(&mut self, cx: &mut Context<Self>) {
            let page = self.post_page();
            for pane in self.web.panes.values() {
                pane.view.update(cx, |view, _| view.set_post_page(page));
            }
        }

        /// What the pages of X get, as the settings say.
        fn post_page(&self) -> web_pane::PostPage {
            web_pane::PostPage {
                clip: self.post_clip_buttons,
                hide_ads: self.post_hide_ads,
                score: self.post_scores,
            }
        }

        /// What a page's extract script read is saved as a clip note in the
        /// open folder's `clips/`, off the UI thread, and opens in a Notes
        /// pane beside the page.
        fn on_extracted(&mut self, extracted: &web_pane::Extracted, window: &mut Window, cx: &mut Context<Self>) {
            let Some(root) = self.file_tree.read(cx).folder().map(PathBuf::from) else {
                let message = "Open a folder to save what you extract.";
                self.log_info(message, cx);
                self.show_status(message, cx);
                return;
            };
            let at = UNIX_EPOCH + Duration::from_millis(extracted.extracted_at_ms);
            let page = extract_io::Page {
                url: extracted.url.clone(),
                title: extracted.title.clone(),
                at_ms: extracted.extracted_at_ms,
                offset_minutes: clip_io::local_offset_minutes(at),
            };
            let (kind, json) = (note_kind(extracted.kind), extracted.json.clone());
            let task = cx.background_spawn(async move { extract_io::save_into(&root, kind, &json, &page) });
            cx.spawn_in(window, async move |this, cx| {
                let outcome = task.await;
                let _ = this.update_in(cx, |shell, window, cx| shell.extract_saved(outcome, window, cx));
            })
            .detach();
        }

        /// Says what became of an extract: saved (the status bar and the
        /// log, and the note opens), nothing found (the same, nothing
        /// saved), or not saved (a notification).
        fn extract_saved(&mut self, outcome: extract_io::Outcome, window: &mut Window, cx: &mut Context<Self>) {
            match outcome {
                extract_io::Outcome::Saved { path, kind, count, cut, cleaned } => {
                    let message = extract_io::saved_message(&path, kind, count, cut, cleaned);
                    self.log_info(&message, cx);
                    self.show_status(message, cx);
                    self.index.update(cx, |index, cx| index.reload_soon(cx));
                    self.clips_changed(cx);
                    self.open_note(path, window, cx);
                }
                extract_io::Outcome::Nothing(message) => {
                    self.log_info(&message, cx);
                    self.show_status(message, cx);
                }
                extract_io::Outcome::Failed(reason) => {
                    self.log_warning(format!("Could not save an extract: {reason}"), cx);
                    overlays::notify_warning(format!("Could not save the extract: {reason}"), window, cx);
                }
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
    use super::PageTab;
    use crate::panes::PaneKind;
    use crate::persist::SavedPages;

    /// No embedded browser on this platform yet.
    pub struct Web;

    impl Web {
        pub fn new(_scratch: bool, _restore: Vec<SavedPages>, _cx: &mut App) -> Self {
            Self
        }
    }

    impl Shell {
        pub(in super::super) fn web_tracker(&self) -> Option<AnyElement> {
            None
        }

        pub(in super::super) fn saved_pages(&self, _cx: &App) -> Vec<SavedPages> {
            Vec::new()
        }

        pub(in super::super) fn browser_view(&self, _section: u32, _pane: u32) -> Option<AnyElement> {
            None
        }

        pub(in super::super) fn browser_tabs(&self, _section: u32, _pane: u32, _cx: &App) -> Option<Vec<PageTab>> {
            None
        }

        pub(in super::super) fn page_count(&self, _section: u32, _pane: u32) -> usize {
            0
        }

        pub(in super::super) fn new_browser_tab(
            &mut self,
            _section: u32,
            _pane: u32,
            _url: Option<String>,
            _cx: &mut Context<Self>,
        ) -> bool {
            false
        }

        pub(in super::super) fn activate_browser_tab(
            &mut self,
            _section: u32,
            _pane: u32,
            _tab: usize,
            _cx: &mut Context<Self>,
        ) {
        }

        pub(in super::super) fn close_browser_tab(
            &mut self,
            section: u32,
            pane: u32,
            _tab: usize,
            cx: &mut Context<Self>,
        ) {
            self.close_pane(section, pane, cx);
        }

        pub(in super::super) fn close_focused_tab(&mut self, _cx: &mut Context<Self>) -> bool {
            false
        }

        pub(in super::super) fn step_browser_tab(
            &mut self,
            _section: u32,
            _pane: u32,
            _forward: bool,
            _cx: &mut Context<Self>,
        ) {
        }

        pub(in super::super) fn move_browser_tab(
            &mut self,
            _section: u32,
            _pane: u32,
            _tab: usize,
            _target: usize,
            _cx: &mut Context<Self>,
        ) {
        }

        pub fn new_tab_in_focused(&mut self, cx: &mut Context<Self>) {
            self.open(PaneKind::Browser, cx);
        }

        pub fn browse(&mut self, _url: String, cx: &mut Context<Self>) {
            self.open(PaneKind::Browser, cx);
        }

        pub(in super::super) fn open_in_column(&mut self, _site_id: &str, _url: &str, _cx: &mut Context<Self>) -> bool {
            false
        }

        pub(in super::super) fn open_in_browser_tabs(&mut self, _urls: Vec<String>, cx: &mut Context<Self>) -> usize {
            self.open(PaneKind::Browser, cx);
            0
        }

        pub fn clip_focused_page(&mut self, cx: &mut Context<Self>) {
            self.show_status("There is no page to clip here.", cx);
        }

        pub(in super::super) fn apply_post_clip_buttons(&mut self, _cx: &mut Context<Self>) {}

        pub fn extract_focused_page(&mut self, _kind: app_core::ExtractKind, cx: &mut Context<Self>) {
            self.show_status("There is no page to extract here.", cx);
        }

        pub(in super::super) fn swap_browsers(&mut self, _section: u32, _a: u32, _b: u32) {}

        pub(in super::super) fn move_browsers(&mut self, _from: crate::pane_state::PaneKey, _to: crate::pane_state::PaneKey) {}

        pub(in super::super) fn sync_browsers(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

        pub(in super::super) fn media_view(&self, _section: u32, _pane: u32, _cx: &App) -> Option<AnyElement> {
            None
        }

        pub(in super::super) fn social_columns(
            &self,
            _section: u32,
            _pane: u32,
            _cx: &mut Context<Self>,
        ) -> Option<AnyElement> {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clip_markdown, site_name};

    #[test]
    fn a_tab_is_named_after_its_site_until_the_page_has_a_title() {
        assert_eq!(site_name("https://www.example.com/a/b?c#d"), Some("example.com"));
        assert_eq!(site_name("http://x.com"), Some("x.com"));
        assert_eq!(site_name("https://user@host.example:8443/"), Some("host.example"));
        assert_eq!(site_name("https://"), None);
        assert_eq!(site_name("file:///C:/x"), None);
        assert_eq!(site_name("example.com"), None);
    }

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
        // Nor does a parenthesis in the address end the link.
        assert_eq!(
            clip_markdown("T", "https://e.example/a_(b)", ""),
            "[T](https://e.example/a_%28b%29)"
        );
    }

    #[test]
    fn the_clipboard_quote_is_written_as_the_note_writes_it() {
        let selection = "![x](https://t.example/p.png)\n<img src=x>\n#tag | [[note]]";
        let text = clip_markdown("T", "https://e.example/", selection);
        assert_eq!(
            text,
            "> !\\[x\\](https://t.example/p.png)\n> \\<img src=x>\n> \\#tag \\| \\[\\[note\\]\\]\n\n\
             [T](https://e.example/)"
        );
        // The quote is the note's own.
        let note = app_core::quote_markdown(selection);
        assert!(text.starts_with(&note));
    }
}
