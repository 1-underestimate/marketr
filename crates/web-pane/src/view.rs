//! [`BrowserView`]: a toolbar drawn by GPUI over one native web view.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures::StreamExt as _;
use futures::channel::{mpsc, oneshot};
use futures::future::{Either, Shared as SharedFuture, select};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::address::{AddressAction, parse_address};
use crate::clip::{Clip, build_clip};
use crate::element::WebArea;
use crate::extension::ExtensionReport;
use crate::extract::{self, ExtractKind, Extracted};
use crate::icons;
use crate::keys::{BROWSER_SHORTCUTS, BrowserKey, Shortcut, ShortcutError};
use crate::layer::{Slot, Snapshot, WebLayer};
use crate::lifecycle::min_inset;
use crate::local::{LocalFolder, LocalRefusal};
use crate::native::{self, ClearData, CreateArgs, DownloadOutcome, NativeEvent, Shared};
use crate::overlay::OverlayKind;
use crate::policy::{
    self, DownloadDecision, DownloadRequest, NewWindowAction, PageSecurity, PermissionRequest, Refusal, Security,
};
use crate::post_clip::{self, FloodGate, PostPage, PostPress, PressOutcome};
use crate::profile::Profile;
use crate::registry::{self, ProfileHold};
use crate::settings::{BrowserSettings, DownloadBehavior};

gpui_kit::actions!(
    web_pane,
    [
        /// Put the caret in the address field.
        FocusAddress,
        Reload,
        GoBack,
        GoForward,
        StopLoading,
        /// Clip the page (title, URL, selected text).
        ClipPage,
        /// End picking similar items, if the user is picking.
        CancelPick,
    ]
);

/// The key context of a browser view, for the host's own bindings.
pub const KEY_CONTEXT: &str = "WebPane";

/// Bind the browser's keys for when GPUI has focus (the toolbar). While the
/// page has focus the same keys arrive through [`BrowserOptions::reserved`].
pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-l", FocusAddress, Some(KEY_CONTEXT)),
        KeyBinding::new("alt-d", FocusAddress, Some(KEY_CONTEXT)),
        KeyBinding::new("f5", Reload, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-r", Reload, Some(KEY_CONTEXT)),
        KeyBinding::new("alt-left", GoBack, Some(KEY_CONTEXT)),
        KeyBinding::new("alt-right", GoForward, Some(KEY_CONTEXT)),
        // Passed on when no pick is waiting.
        KeyBinding::new("escape", CancelPick, Some(KEY_CONTEXT)),
    ]);
}

/// A host shortcut that keeps working while the page has keyboard focus.
pub struct ReservedShortcut {
    pub keys: Shortcut,
    pub action: Box<dyn Action>,
}

impl ReservedShortcut {
    /// `keys` in GPUI's spelling, for example `ctrl-shift-p`.
    pub fn new(keys: &str, action: impl Action) -> Result<Self, ShortcutError> {
        Ok(Self { keys: Shortcut::parse(keys)?, action: Box::new(action) })
    }
}

impl Clone for ReservedShortcut {
    fn clone(&self) -> Self {
        Self { keys: self.keys, action: self.action.boxed_clone() }
    }
}

/// How a view is set up. Everything about names and folders comes from the host.
#[derive(Clone)]
pub struct BrowserOptions {
    pub profile: Profile,
    pub settings: BrowserSettings,
    /// First page; `None` opens the settings' home page.
    pub start_url: Option<String>,
    pub reserved: Vec<ReservedShortcut>,
    /// Where links that ask for a new window open.
    pub new_window: NewWindowAction,
    /// Radius and border of the card the host draws around the view; the page
    /// sits far enough inside that its square corners stay under the card.
    pub card_radius: f32,
    pub card_border: f32,
    /// Give up creating the native view after this long. lb-wry waits once
    /// without a deadline inside creation (see the crate report); this
    /// timeout cannot end that wait.
    pub create_timeout: Duration,
    /// Unanswered download and permission requests are refused after this.
    pub answer_timeout: Duration,
    /// Painted under the page so a resize never shows a dark band.
    pub page_background: (u8, u8, u8),
    /// Whether the view draws its own toolbar. A host that draws its own
    /// controls for the page (a narrow column) turns it off; the loading
    /// line and the notices stay.
    pub show_toolbar: bool,
    /// Show files of this one folder and nothing else (a media preview). The
    /// view is locked: it opens only the video, audio, image and PDF files of
    /// the folder ([`BrowserView::show_local`]), is offline (creation fails
    /// if the network cannot be cut), answers requests to other hosts with
    /// 403, runs no page script, opens no windows, saves no downloads, grants
    /// no permissions, has no DevTools and starts every file paused. Use a
    /// folder of the user's media only: the files of the folder are readable
    /// to the view's own origin. `start_url`, if any, must be a URL of the
    /// folder; without one the view starts empty. Usually paired with
    /// `show_toolbar: false`.
    pub local: Option<LocalFolder>,
    /// The id of an extension of the profile whose own pages this view may
    /// show (its popup or options page, opened as `start_url`). Every other
    /// view, and every other extension's page, stays refused. Ignored for a
    /// locked view.
    pub extension_page: Option<String>,
    /// On the posts of a post site (X) the view shows
    /// ([`crate::post_clip`]): a Clip button on every post (a press arrives
    /// as [`BrowserEvent::PostPressed`]), its engagement score, and
    /// promoted posts hidden (how many arrives as
    /// [`BrowserEvent::AdsHidden`]). All off by default; never in a locked
    /// view.
    pub post_page: PostPage,
}

impl BrowserOptions {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            settings: BrowserSettings::default(),
            start_url: None,
            reserved: Vec::new(),
            new_window: NewWindowAction::OpenHere,
            card_radius: 10.0,
            card_border: 1.0,
            create_timeout: Duration::from_secs(30),
            answer_timeout: Duration::from_secs(60),
            page_background: (255, 255, 255),
            show_toolbar: true,
            local: None,
            extension_page: None,
            post_page: PostPage::default(),
        }
    }
}

/// Where the native view is in its life.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewState {
    /// Waiting for its first frame.
    Waiting,
    Creating,
    Ready,
    Failed(String),
    /// The page closed its own window (`window.close()` on the view's first
    /// page). The native view is gone; [`BrowserView::reopen`] or loading an
    /// address starts a new one.
    Closed,
}

/// What a view tells its host.
#[derive(Clone, Debug)]
pub enum BrowserEvent {
    Created,
    CreationFailed(String),
    TitleChanged(String),
    UrlChanged(String),
    LoadingStarted(String),
    LoadingFinished { ok: bool, error: Option<String> },
    NavigationRefused { url: String, reason: Refusal },
    /// A view locked to a folder answered a request of its page to another
    /// host with 403 (a second net: the view is offline as well).
    RequestBlocked { url: String, reason: Refusal },
    /// A link asked for a new window. With [`NewWindowAction::HostOpens`] the
    /// host opens `url` itself (for example in a new pane).
    NewWindowRequested { url: String, user_initiated: bool, action: NewWindowAction },
    DownloadRequested { request: DownloadRequest, outcome: DownloadOutcome },
    /// `asking` means the host must call [`BrowserView::answer_permission`].
    PermissionRequested { request: PermissionRequest, asking: bool },
    /// WebView2 could not verify a server certificate for `url`; the lock
    /// now shows "Not secure".
    CertificateError { url: String, status: i32 },
    /// The page closed its window; see [`ViewState::Closed`]. A host that
    /// opened this pane for a pop-up may close the pane.
    Closed,
    Clipped(Clip),
    ClipFailed(String),
    /// An extract script answered with what it read (see [`extract`]).
    Extracted(Extracted),
    /// An extract could not run, or its answer could not be taken; `reason`
    /// is a sentence part (`the page is still loading`).
    ExtractFailed { kind: ExtractKind, reason: String },
    /// Picking similar items ended without a pick (Escape, or Cancel pick).
    PickCancelled,
    /// The post script hid `count` promoted posts on a page of `site` (a
    /// host name, nothing more of the address) that the user has left.
    AdsHidden { site: String, count: u32 },
    /// The user pressed the Clip button of a post on the page. The host
    /// reads the post (untrusted data), saves it, and answers with
    /// [`BrowserView::answer_post`].
    PostPressed(PostPress),
    /// A press of a post's Clip button was not taken; `reason` is a
    /// sentence. The button was told.
    PostPressRefused(String),
    /// A reserved shortcut arrived from the page and was dispatched.
    ReservedShortcut(String),
    FocusChanged(bool),
    ZoomChanged(f64),
    /// Settings changed inside the view (a remembered site zoom); persist them.
    SettingsChanged(BrowserSettings),
    /// The result of applying each setting to WebView2.
    SettingsApplied(Vec<(String, Result<(), String>)>),
    BrowsingDataCleared { what: ClearData, result: Result<(), String> },
    Suspended(Result<bool, String>),
    ProcessFailed(i32),
    /// The profile runs extensions and their first load is done: what
    /// became of each folder (`None` if the profile was let go meanwhile).
    /// Every view of the profile that waited for it says so once; a view
    /// whose wait ran out opened its page first and says so when the load
    /// ends.
    ExtensionsLoaded(Option<ExtensionReport>),
}

const TOOLBAR_HEIGHT: f32 = 36.0;
const MENU_WIDTH: f32 = 280.0;
const EXTRACT_MENU_WIDTH: f32 = 240.0;
const NOTICE_SECS: u64 = 8;
/// The longest a new view of a profile that runs extensions waits for their
/// first load before it opens its page anyway.
const EXTENSION_LOAD_LIMIT: Duration = Duration::from_secs(15);

/// An extract that was asked for and has not answered: the page as the
/// user saw it when they asked.
struct PendingExtract {
    seq: u64,
    kind: ExtractKind,
    url: String,
    title: String,
}

/// A browser pane: toolbar plus page.
pub struct BrowserView {
    layer: WebLayer,
    slot: Rc<Slot>,
    shared: Rc<Shared>,
    options: BrowserOptions,
    state: ViewState,
    address: Entity<InputState>,
    editing: bool,
    title: String,
    url: String,
    pending_url: Option<String>,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    zoom: f64,
    security: PageSecurity,
    notice: Option<(u64, SharedString)>,
    notice_seq: u64,
    toolbar_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Where the Extract button is, for its menu.
    extract_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The open menu is the Extract menu (else the page menu).
    extract_menu: bool,
    /// The extract waiting for its answer; a pick waits for the user.
    extracting: Option<PendingExtract>,
    extract_seq: u64,
    /// The last navigation failed: the page shown is an error page.
    load_failed: bool,
    /// Presses of the posts' Clip buttons taken lately.
    post_presses: FloodGate,
    data_folder: Option<String>,
    asked_downloads: HashMap<u64, DownloadRequest>,
    focus: FocusHandle,
    tx: native::Tx,
    /// This view's claim on its profile's folder while it uses it.
    hold: Option<ProfileHold>,
    _pump: Task<()>,
    create_task: Option<Task<()>>,
    /// One timer for the notice: a new notice replaces the old timer.
    notice_task: Option<Task<()>>,
    /// The "refuse when unanswered" timers, by request id.
    answer_tasks: HashMap<u64, Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<BrowserEvent> for BrowserView {}

impl Focusable for BrowserView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Drop for BrowserView {
    fn drop(&mut self) {
        // An open menu's hole would stay cut in every other view.
        if let Some(token) = self.slot.menu.take() {
            self.layer.end_overlay_now(token);
        }
        // Hide and destroy the page now, not when the last frame's elements go.
        drop(self.slot.native.borrow_mut().take());
    }
}

impl BrowserView {
    pub fn new(layer: &WebLayer, options: BrowserOptions, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = lock_settings(options.settings.clone().sanitized(), options.local.is_some());
        let reserved: Vec<Shortcut> = BROWSER_SHORTCUTS
            .iter()
            .filter_map(|(text, _)| Shortcut::parse(text).ok())
            .chain(options.reserved.iter().map(|r| r.keys))
            .collect();
        let slot = Slot::new(Duration::from_secs(settings.suspend_after_secs));
        layer.register(&slot);
        let scope = options.extension_page.clone().filter(|_| options.local.is_none());
        let shared = Shared::new(settings.clone(), reserved, options.local.clone(), scope);
        let (tx, mut rx) = mpsc::unbounded::<NativeEvent>();
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("Search or enter an address"));
        let focus = cx.focus_handle();
        let subscriptions = vec![
            cx.subscribe_in(&address, window, Self::on_address_event),
            // GPUI focus went to something else (the address field, another
            // pane, a dialog): the page lets go of the keyboard too, or the
            // keys would keep going to the page.
            cx.on_blur(&focus, window, |view, _, _| {
                view.with_native(|n| n.focus_parent());
            }),
        ];
        let pump = cx.spawn_in(window, async move |this, cx| {
            while let Some(ev) = rx.next().await {
                if this.update_in(cx, |view, window, cx| view.on_native(ev, window, cx)).is_err() {
                    break;
                }
            }
        });
        // A locked view has no home page: it starts empty unless told.
        let start = match options.local {
            Some(_) => options.start_url.clone(),
            None => Some(options.start_url.clone().unwrap_or_else(|| settings.home_page.clone())),
        };
        Self {
            layer: layer.clone(),
            slot,
            shared,
            zoom: settings.default_zoom,
            options: BrowserOptions { settings, ..options },
            state: ViewState::Waiting,
            address,
            editing: false,
            title: String::new(),
            url: String::new(),
            pending_url: start,
            loading: false,
            can_back: false,
            can_forward: false,
            security: PageSecurity::default(),
            notice: None,
            notice_seq: 0,
            toolbar_bounds: Rc::new(Cell::new(Bounds::default())),
            extract_bounds: Rc::new(Cell::new(Bounds::default())),
            extract_menu: false,
            extracting: None,
            extract_seq: 0,
            load_failed: false,
            post_presses: FloodGate::default(),
            data_folder: None,
            asked_downloads: HashMap::new(),
            focus,
            tx,
            hold: None,
            _pump: pump,
            create_task: None,
            notice_task: None,
            answer_tasks: HashMap::new(),
            _subscriptions: subscriptions,
        }
    }

    // ------------------------------------------------------------ queries

    pub fn state(&self) -> &ViewState {
        &self.state
    }

    /// The page title, for the pane's tab.
    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn can_go_back(&self) -> bool {
        self.can_back
    }

    pub fn can_go_forward(&self) -> bool {
        self.can_forward
    }

    pub fn profile(&self) -> &Profile {
        &self.options.profile
    }

    /// The data folder WebView2 reports for this view's profile.
    pub fn data_folder(&self) -> Option<&str> {
        self.data_folder.as_deref()
    }

    pub fn settings(&self) -> BrowserSettings {
        self.shared.settings.borrow().clone()
    }

    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// What the lock area shows for the current page. A locked view's own
    /// files are "Local".
    pub fn security(&self) -> Security {
        match &self.options.local {
            Some(local) if crate::local::check_local_url(&local.host, &self.url).is_ok() => Security::Local,
            _ => policy::security_of(&self.url, self.security.has_certificate_error()),
        }
    }

    /// The folder this view is locked to, if any.
    pub fn local_folder(&self) -> Option<&LocalFolder> {
        self.options.local.as_ref()
    }

    /// Whether the page plays sound right now, also while muted (`None`
    /// before creation or when WebView2 cannot say).
    pub fn is_playing_audio(&self) -> Option<bool> {
        self.with_native(|n| n.is_playing_audio()).flatten()
    }

    /// Whether WebView2 mutes the page now: the `muted` setting, or a locked
    /// view's file that has not been paused yet.
    pub fn is_muted(&self) -> Option<bool> {
        self.with_native(|n| n.is_muted()).flatten()
    }

    /// Whether the native view is on screen right now.
    pub fn is_native_visible(&self) -> bool {
        self.slot.is_shown()
    }

    pub fn is_suspended(&self) -> bool {
        self.with_native(|n| n.is_suspended()).unwrap_or(false)
    }

    /// Whether WebView2 holds the page's memory low now. It does from the
    /// frame the page stops being shown (not under a modal's snapshot) until
    /// it is shown again. `None` before creation or when WebView2 cannot say.
    pub fn is_memory_low(&self) -> Option<bool> {
        self.with_native(|n| n.is_memory_low()).flatten()
    }

    /// How many times in a row WebView2 refused to suspend this hidden page
    /// (0 again once it is shown).
    pub fn suspend_refusals(&self) -> u32 {
        self.slot.rest.get().refusals()
    }

    /// How long until the next try to suspend this hidden page after a
    /// refusal (`None` when there is none to make).
    pub fn next_suspend_try(&self) -> Option<Duration> {
        self.slot.rest.get().next_try_in(std::time::Instant::now())
    }

    pub fn is_menu_open(&self) -> bool {
        self.slot.menu.get().is_some()
    }

    /// Timers and tasks this view holds (for tests: it must not grow with
    /// the number of refused pop-ups or requests).
    #[doc(hidden)]
    pub fn task_count(&self) -> usize {
        1 + usize::from(self.create_task.is_some()) + usize::from(self.notice_task.is_some()) + self.answer_tasks.len()
    }

    fn with_native<R>(&self, f: impl FnOnce(&native::NativeWeb) -> R) -> Option<R> {
        self.slot.native.borrow().as_ref().map(f)
    }

    // ------------------------------------------------------------ commands

    /// Treat `input` as typed into the address field. Returns what was done;
    /// a locked view refuses what it cannot show.
    pub fn navigate(&mut self, input: &str, cx: &mut Context<Self>) -> AddressAction {
        let template = self.shared.settings.borrow().search_template.clone();
        let action = parse_address(input, &template);
        match &action {
            AddressAction::Open(url) | AddressAction::Search(url) => {
                let url = url.clone();
                if let Err(refusal) = self.load_url(&url, cx) {
                    return AddressAction::Refuse(refusal);
                }
            }
            AddressAction::Refuse(refusal) => {
                self.show_notice(refusal.to_string(), cx);
                cx.emit(BrowserEvent::NavigationRefused { url: input.trim().to_string(), reason: refusal.clone() });
            }
            AddressAction::Nothing => {}
        }
        action
    }

    /// Open an http(s) URL (in a locked view: a media file of its folder).
    /// Anything else is refused with a notice.
    pub fn load_url(&mut self, url: &str, cx: &mut Context<Self>) -> Result<(), Refusal> {
        if let Err(refusal) = self.shared.check_navigation(url) {
            self.show_notice(refusal.to_string(), cx);
            cx.emit(BrowserEvent::NavigationRefused { url: url.to_string(), reason: refusal.clone() });
            return Err(refusal);
        }
        self.open_url(url, cx);
        Ok(())
    }

    /// Show a file of the locked folder. `relative_path` is a path inside
    /// it with `/` or `\` between folders (`clips/day 1.mp4`); every name is
    /// percent-encoded. Paths that leave the folder and files that are not
    /// video, audio, images or PDF are refused with a notice and
    /// [`BrowserEvent::NavigationRefused`]. Returns the URL that was opened.
    pub fn show_local(&mut self, relative_path: &str, cx: &mut Context<Self>) -> Result<String, Refusal> {
        let url = match &self.options.local {
            Some(local) => local.url_of(relative_path),
            None => Err(LocalRefusal::NoFolder),
        };
        match url {
            Ok(url) => {
                self.open_url(&url, cx);
                Ok(url)
            }
            Err(refusal) => {
                let refusal = Refusal::Local(refusal);
                self.show_notice(refusal.to_string(), cx);
                cx.emit(BrowserEvent::NavigationRefused { url: relative_path.to_string(), reason: refusal.clone() });
                Err(refusal)
            }
        }
    }

    /// Run a script in the page and get its JSON result. A test hook for the
    /// crate's own scenarios (a locked view runs no page script of its own);
    /// not part of the API.
    #[doc(hidden)]
    pub fn run_script_for_test(&self, script: &str) -> Option<oneshot::Receiver<Result<String, String>>> {
        self.with_native(|n| n.run_script(script))
    }

    fn open_url(&mut self, url: &str, cx: &mut Context<Self>) {
        if self.state == ViewState::Closed {
            self.reopen(Some(url), cx);
            return;
        }
        let sent = self.with_native(|n| n.load(url));
        match sent {
            Some(Ok(())) => {}
            Some(Err(e)) => self.show_notice(format!("Could not open the page: {e}"), cx),
            None => self.pending_url = Some(url.to_string()),
        }
        self.editing = false;
        cx.notify();
    }

    /// Start a new native view after the page closed itself or creation
    /// failed. It opens `url`, else the page that was about to open (after a
    /// failure), else the home page (a locked view starts empty). Does
    /// nothing in other states.
    pub fn reopen(&mut self, url: Option<&str>, cx: &mut Context<Self>) {
        if !matches!(self.state, ViewState::Closed | ViewState::Failed(_)) {
            return;
        }
        let home = match self.options.local {
            Some(_) => None,
            None => Some(self.shared.settings.borrow().home_page.clone()),
        };
        self.pending_url = url.map(str::to_string).or_else(|| self.pending_url.take()).or(home);
        self.hold = None;
        self.create_task = None;
        self.state = ViewState::Waiting;
        self.security = PageSecurity::default();
        self.notice = None;
        // The next frame that paints the page area creates the view.
        self.slot.create_requested.set(false);
        cx.notify();
    }

    pub fn back(&mut self, cx: &mut Context<Self>) {
        self.with_native(|n| n.back());
        cx.notify();
    }

    pub fn forward(&mut self, cx: &mut Context<Self>) {
        self.with_native(|n| n.forward());
        cx.notify();
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.with_native(|n| n.reload());
        cx.notify();
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.with_native(|n| n.stop());
        self.loading = false;
        cx.notify();
    }

    pub fn go_home(&mut self, cx: &mut Context<Self>) {
        let home = self.shared.settings.borrow().home_page.clone();
        let _ = self.load_url(&home, cx);
    }

    /// Ask the page for its selected text; the result arrives as
    /// [`BrowserEvent::Clipped`] (or `ClipFailed`). No IPC is involved.
    pub fn clip(&mut self, cx: &mut Context<Self>) {
        if self.with_native(|n| n.read_selection()).is_none() {
            cx.emit(BrowserEvent::ClipFailed("the page is not open yet".into()));
        }
    }

    /// Read the page the user is looking at with the `kind` script; the
    /// answer arrives as [`BrowserEvent::Extracted`] (or `ExtractFailed`).
    /// Only a web page that has loaded is read, and only now: nothing else
    /// is requested and nothing waits in the background. Picking similar
    /// items waits for the user's click on the page (Escape, or asking for
    /// it again, cancels). A newer request replaces one that is waiting.
    pub fn extract(&mut self, kind: ExtractKind, cx: &mut Context<Self>) {
        if kind == ExtractKind::List && self.is_picking() {
            self.cancel_pick(cx);
            return;
        }
        let refusal = if self.state != ViewState::Ready {
            Some("the page is not open yet")
        } else if self.options.local.is_some() {
            Some("this view only shows files")
        } else if self.loading {
            Some("the page is still loading. Try again once it has loaded")
        } else if self.load_failed {
            Some("the page did not load")
        } else if !extract::can_extract(&self.url) {
            Some("only web pages can be extracted")
        } else {
            None
        };
        if let Some(reason) = refusal {
            cx.emit(BrowserEvent::ExtractFailed { kind, reason: reason.into() });
            return;
        }
        if self.is_picking() {
            self.with_native(|n| n.cancel_pick());
        }
        self.extract_seq += 1;
        let seq = self.extract_seq;
        self.extracting = Some(PendingExtract { seq, kind, url: self.url.clone(), title: self.title.clone() });
        let started = match kind {
            ExtractKind::List => self.with_native(|n| {
                n.run_pick(seq);
                // So Escape reaches the page.
                n.focus();
            }),
            _ => self.with_native(|n| n.run_extract(kind.script(), seq)),
        };
        if started.is_none() {
            self.extracting = None;
            cx.emit(BrowserEvent::ExtractFailed { kind, reason: "the page is not open yet".into() });
        }
        cx.notify();
    }

    /// Whether the posts of a post site get their Clip buttons.
    pub fn post_clip(&self) -> bool {
        self.options.post_page.clip
    }

    /// What the posts of a post site get: Clip buttons, scores, ads
    /// hidden.
    pub fn post_page(&self) -> PostPage {
        self.options.post_page
    }

    /// Set what the posts of a post site get. Pages opened (or reloaded)
    /// from now on follow; the page that shows keeps what it has, and a
    /// press of a button while the buttons are off is answered as off.
    pub fn set_post_page(&mut self, page: PostPage) {
        let page = if self.options.local.is_none() { page } else { PostPage::default() };
        self.options.post_page = page;
        self.with_native(|n| n.set_post_page(page));
    }

    /// Tell the button of `press` what came of it: `Clipped`, or back to
    /// Clip. A page that has gone since is not told.
    pub fn answer_post(&self, press: &PostPress, outcome: PressOutcome) {
        self.with_native(|n| n.answer_post(press.context, press.press, outcome));
    }

    /// Whether the user is picking similar items on the page now.
    pub fn is_picking(&self) -> bool {
        self.extracting.as_ref().is_some_and(|p| p.kind == ExtractKind::List)
    }

    /// End picking similar items; [`BrowserEvent::PickCancelled`] follows.
    pub fn cancel_pick(&mut self, cx: &mut Context<Self>) {
        if !self.is_picking() {
            return;
        }
        if self.with_native(|n| n.cancel_pick()).is_none() {
            self.extracting = None;
            cx.emit(BrowserEvent::PickCancelled);
        }
        cx.notify();
    }

    /// Keep the view hidden (or allow it again) regardless of painting.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.slot.wanted.set(visible);
        if !visible && self.slot.sync(false, &[]).1 {
            crate::layer::schedule_suspend(&self.slot, cx);
        }
        cx.notify();
    }

    pub fn focus_page(&mut self) {
        self.with_native(|n| n.focus());
    }

    pub fn focus_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_native(|n| n.focus_parent());
        self.editing = true;
        self.address.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
    }

    pub fn set_zoom(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let zoom = crate::settings::clamp_zoom(zoom);
        self.with_native(|n| n.set_zoom(zoom));
        self.zoom = zoom;
        let url = self.url.clone();
        let changed = self.shared.settings.borrow_mut().remember_zoom(&url, zoom);
        if changed {
            cx.emit(BrowserEvent::SettingsChanged(self.settings()));
        }
        cx.emit(BrowserEvent::ZoomChanged(zoom));
        cx.notify();
    }

    /// Replace the settings and apply them to the page now.
    pub fn apply_settings(&mut self, settings: BrowserSettings, cx: &mut Context<Self>) {
        let settings = lock_settings(settings.sanitized(), self.options.local.is_some());
        self.slot.suspend_after.set(Duration::from_secs(settings.suspend_after_secs));
        let zoom = settings.zoom_for(&self.url);
        *self.shared.settings.borrow_mut() = settings.clone();
        if let Some(report) = self.with_native(|n| {
            n.set_zoom(zoom);
            n.apply_settings(&settings)
        }) {
            self.zoom = zoom;
            cx.emit(BrowserEvent::SettingsApplied(report.into_iter().map(|(k, v)| (k.to_string(), v)).collect()));
        }
        cx.notify();
    }

    /// Clear this view's profile data (all views of the profile share it).
    pub fn clear_data(&mut self, what: ClearData, cx: &mut Context<Self>) {
        if self.with_native(|n| n.clear_data(what)).is_none() {
            cx.emit(BrowserEvent::BrowsingDataCleared { what, result: Err("the page is not open yet".into()) });
        }
    }

    pub fn open_devtools(&mut self, cx: &mut Context<Self>) {
        if self.shared.settings.borrow().devtools {
            self.with_native(|n| n.open_devtools());
        } else {
            self.show_notice("DevTools are off in the browser settings.".into(), cx);
        }
    }

    /// Answer a download that is waiting ([`DownloadOutcome::Asking`]).
    /// Returns the new file it is saved to. An existing file is never
    /// replaced; the folder must be an absolute path.
    pub fn answer_download(&mut self, id: u64, decision: DownloadDecision, cx: &mut Context<Self>) -> Option<PathBuf> {
        self.answer_tasks.remove(&id);
        let request = self.asked_downloads.remove(&id)?;
        let result = self.with_native(|n| n.answer_download(id, &decision, &request.suggested_name)).flatten();
        match result {
            Some(Ok(path)) => Some(path),
            Some(Err(reason)) if decision != DownloadDecision::Refuse => {
                self.show_notice(format!("Download not saved ({reason}): {}", request.suggested_name), cx);
                None
            }
            _ => {
                self.show_notice(format!("Download refused: {}", request.suggested_name), cx);
                None
            }
        }
    }

    /// Answer a permission request that is waiting (`asking`).
    pub fn answer_permission(&mut self, id: u64, allow: bool) -> bool {
        self.answer_tasks.remove(&id);
        self.with_native(|n| n.answer_permission(id, allow)).unwrap_or(false)
    }

    pub fn open_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slot.menu.get().is_none() {
            let token = self.layer.begin_overlay(OverlayKind::Popup, None, window, cx);
            self.slot.menu.set(Some(token));
            self.extract_menu = false;
            cx.notify();
        }
    }

    /// The Extract button's menu: Text, Links, Table, Pick similar items.
    pub fn open_extract_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.slot.menu.get().is_none() {
            self.open_menu(window, cx);
            self.extract_menu = true;
        }
    }

    pub fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(token) = self.slot.menu.take() {
            self.layer.end_overlay(token, window);
            self.extract_menu = false;
            cx.notify();
        }
    }

    fn show_notice(&mut self, text: String, cx: &mut Context<Self>) {
        self.notice_seq += 1;
        let seq = self.notice_seq;
        self.notice = Some((seq, text.into()));
        // Replacing the task cancels the previous notice's timer.
        self.notice_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(NOTICE_SECS)).await;
            let _ = this.update(cx, |v, cx| {
                if v.notice.as_ref().is_some_and(|(s, _)| *s == seq) {
                    v.notice = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(_, s)| s.as_ref())
    }

    // ------------------------------------------------------------ creation

    pub(crate) fn start_create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state != ViewState::Waiting {
            return;
        }
        self.state = ViewState::Creating;
        if let Some(Err(e)) = self.options.local.as_ref().map(LocalFolder::validate) {
            return self.fail(e.to_string(), cx);
        }
        // An extension could read a locked view's files from the page's own
        // origin and send them on: local files never open in such a profile.
        if self.options.local.is_some() && self.options.profile.extensions {
            return self.fail("a view of local files cannot use a profile that runs extensions".into(), cx);
        }
        let (env, hold) = match registry::environment(&self.options.profile, cx) {
            Ok(found) => found,
            Err(e) => return self.fail(e.to_string(), cx),
        };
        let Some(parent) = native::window_hwnd(window) else {
            registry::creation_failed(hold, false, cx);
            return self.fail("the window has no Win32 handle".into(), cx);
        };
        // A profile that runs extensions loads them before this view's first
        // page, so their content scripts see it from the start.
        let extensions = self.options.profile.extensions.then(|| (hold.key().to_string(), self.options.profile.data_dir.clone()));
        self.hold = Some(hold);
        let bounds = self.slot.geometry.get().map(|g| g.document).unwrap_or_default();
        let background = self.options.page_background;
        let (shared, tx) = (self.shared.clone(), self.tx.clone());
        let timeout = self.options.create_timeout;
        // Whether the folder's browser answered; a failure before that is the
        // browser's, after it only this view's.
        let browser_ready = Rc::new(Cell::new(false));
        let ready = browser_ready.clone();
        // Dropping this task (the view closed) drops the creation; the
        // native layer then destroys the half-made window.
        self.create_task = Some(cx.spawn_in(window, async move |this, cx| {
            let work = async move {
                let env = env.await.map_err(|e| e.to_string())?;
                ready.set(true);
                native::create(CreateArgs { parent, env, bounds, background }, shared, tx).await
            };
            // The deadline is checked first: once it has passed, a creation
            // that became ready in the same wake is dropped too.
            let timer = cx.background_executor().timer(timeout);
            let created = match select(timer, Box::pin(work)).await {
                Either::Left(_) => Err(format!("the browser did not start within {timeout:?}")),
                Either::Right((r, _)) => r,
            };
            // The wait for the extensions has its own limit, after the
            // creation's: a slow load never fails a view that was made.
            let result = match created {
                Ok(web) => {
                    let mut first = None;
                    if let Some((key, dir)) = &extensions {
                        first = cx.update(|_, app| registry::extensions_ready(key, dir, &web, app)).ok().flatten();
                        if let Some(loading) = first.clone() {
                            // A slow load must not keep the page from opening.
                            let limit = cx.background_executor().timer(EXTENSION_LOAD_LIMIT);
                            if let Either::Right(_) = select(loading, limit).await {
                                log::warn!("the extensions did not load within {EXTENSION_LOAD_LIMIT:?}; the page opens without waiting");
                            }
                        }
                    }
                    Ok((web, first))
                }
                Err(e) => Err(e),
            };
            let browser_failed = !browser_ready.get();
            let _ = this.update_in(cx, |view, window, cx| view.finish_create(result, browser_failed, window, cx));
        }));
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        log::warn!("browser view: {message}");
        self.state = ViewState::Failed(message.clone());
        cx.emit(BrowserEvent::CreationFailed(message));
        cx.notify();
    }

    fn finish_create(
        &mut self,
        result: Result<(native::NativeWeb, Option<SharedFuture<Task<()>>>), String>,
        browser_failed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (native, extensions_loading) = match result {
            Ok(n) => n,
            Err(e) => {
                if let Some(hold) = self.hold.take() {
                    registry::creation_failed(hold, browser_failed, cx);
                }
                return self.fail(e, cx);
            }
        };
        let settings = self.settings();
        let report = native.apply_settings(&settings);
        let start = self.pending_url.take();
        let zoom = start.as_deref().map(|u| settings.zoom_for(u)).unwrap_or(settings.default_zoom);
        native.set_zoom(zoom);
        self.zoom = zoom;
        self.data_folder = native.user_data_folder();
        // Before the first page, so it gets its buttons.
        native.set_post_page(if self.options.local.is_none() { self.options.post_page } else { PostPage::default() });
        if let Some(url) = &start
            && let Err(e) = native.load(url)
        {
            self.show_notice(format!("Could not open the page: {e}"), cx);
        }
        *self.slot.native.borrow_mut() = Some(native);
        self.state = ViewState::Ready;
        cx.emit(BrowserEvent::Created);
        cx.emit(BrowserEvent::SettingsApplied(report.into_iter().map(|(k, v)| (k.to_string(), v)).collect()));
        // Said once the first load is done (at once unless it outlasted the
        // wait above).
        if let Some(loading) = extensions_loading {
            let dir = self.options.profile.data_dir.clone();
            cx.spawn(async move |this, cx| {
                loading.await;
                let _ = this.update(cx, |_, cx| {
                    let loaded = registry::extension_report(&dir, cx);
                    cx.emit(BrowserEvent::ExtensionsLoaded(loaded));
                });
            })
            .detach();
        }
        window.refresh();
        cx.notify();
    }

    /// The page closed its window: wry destroyed the host window, so the
    /// native view is dead. Drop it and say so.
    fn on_closed(&mut self, cx: &mut Context<Self>) {
        if self.state != ViewState::Ready {
            return;
        }
        if let Some(token) = self.slot.menu.take() {
            self.layer.end_overlay_now(token);
        }
        drop(self.slot.native.borrow_mut().take());
        self.state = ViewState::Closed;
        self.loading = false;
        self.can_back = false;
        self.can_forward = false;
        self.answer_tasks.clear();
        self.asked_downloads.clear();
        cx.emit(BrowserEvent::Closed);
        cx.notify();
    }

    // ------------------------------------------------------------ events

    fn on_address_event(
        &mut self,
        state: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => {
                let text = state.read(cx).value().to_string();
                if !matches!(self.navigate(&text, cx), AddressAction::Refuse(_) | AddressAction::Nothing) {
                    self.focus_page();
                }
            }
            InputEvent::Focus => {
                if !self.editing {
                    self.editing = true;
                    self.with_native(|n| n.focus_parent());
                    // A click selects the whole address, as in a browser;
                    // deferred so it comes after the click places the caret.
                    let address = self.address.clone();
                    window.defer(cx, move |window, cx| {
                        address.update(cx, |state, cx| state.select_all(window, cx));
                    });
                }
            }
            InputEvent::Blur => {
                self.editing = false;
                let url = self.url.clone();
                self.address.update(cx, |s, cx| s.set_value(url, window, cx));
            }
            InputEvent::Change => {}
        }
    }

    fn on_native(&mut self, ev: NativeEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            NativeEvent::Title(title) => {
                self.title = crate::clip::clean_text(&title, crate::clip::MAX_TITLE_CHARS, false).0;
                cx.emit(BrowserEvent::TitleChanged(self.title.clone()));
            }
            NativeEvent::Source { url, new_document } => {
                if new_document {
                    self.security.committed(&url);
                }
                if !self.editing {
                    let shown = url.clone();
                    self.address.update(cx, |s, cx| s.set_value(shown, window, cx));
                }
                self.url = url.clone();
                self.enforce_zoom();
                // A video or audio file has no title; name the tab after it.
                let file = self.options.local.as_ref().and_then(|l| crate::local::file_name_of(&l.host, &url));
                if new_document && let Some(name) = file {
                    self.title = name;
                    cx.emit(BrowserEvent::TitleChanged(self.title.clone()));
                }
                cx.emit(BrowserEvent::UrlChanged(url));
            }
            NativeEvent::History { back, forward } => {
                self.can_back = back;
                self.can_forward = forward;
            }
            NativeEvent::LoadStarted { url, redirected } => {
                self.security.navigation_started(redirected);
                self.loading = true;
                self.load_failed = false;
                // What was asked of the page that is going away is dropped;
                // a pick waiting on it is ended.
                if self.extracting.take().is_some_and(|p| p.kind == ExtractKind::List) {
                    self.with_native(|n| n.cancel_pick());
                }
                cx.emit(BrowserEvent::LoadingStarted(url));
            }
            NativeEvent::LoadFinished { ok, status } => {
                self.security.completed(&self.url, status);
                self.loading = false;
                self.enforce_zoom();
                // 9 (CONNECTION_ABORTED) and 14 (OPERATION_CANCELED) mean a
                // newer navigation or a refusal replaced this one.
                let error = (!ok && status != 9 && status != 14).then(|| format!("web error status {status}"));
                // Only a cancelled navigation (14) leaves the page that was
                // there; anything else unsuccessful shows an error page, and
                // that page's own reloads end aborted (9).
                self.load_failed = !ok && status != 14;
                cx.emit(BrowserEvent::LoadingFinished { ok, error });
            }
            NativeEvent::CertificateError { url, status } => {
                self.security.certificate_error(&url);
                cx.emit(BrowserEvent::CertificateError { url, status });
            }
            NativeEvent::Closed => self.on_closed(cx),
            NativeEvent::Refused { url, refusal } => {
                self.show_notice(refusal.to_string(), cx);
                cx.emit(BrowserEvent::NavigationRefused { url, reason: refusal });
            }
            // No notice: a page can make many requests.
            NativeEvent::Blocked { url, refusal } => cx.emit(BrowserEvent::RequestBlocked { url, reason: refusal }),
            NativeEvent::NewWindow { url, user_initiated } => {
                let block = self.shared.settings.borrow().block_popups;
                let screened = match self.options.local {
                    Some(_) => Err(Refusal::Local(LocalRefusal::NewWindow)),
                    None => policy::screen_new_window(&url, user_initiated, block),
                };
                match screened {
                    Err(refusal) => {
                        self.show_notice(refusal.to_string(), cx);
                        cx.emit(BrowserEvent::NavigationRefused { url, reason: refusal });
                    }
                    Ok(()) => {
                        let action = self.options.new_window;
                        cx.emit(BrowserEvent::NewWindowRequested { url: url.clone(), user_initiated, action });
                        if action == NewWindowAction::OpenHere {
                            self.open_url(&url, cx);
                        }
                    }
                }
            }
            NativeEvent::Download { request, outcome } => {
                match &outcome {
                    DownloadOutcome::Refused => {
                        self.show_notice(format!("Download blocked: {}", request.suggested_name), cx);
                    }
                    DownloadOutcome::Saving(path) => {
                        self.show_notice(format!("Downloading to {}", path.display()), cx);
                    }
                    DownloadOutcome::Failed(reason) => {
                        self.show_notice(format!("Download not saved ({reason}): {}", request.suggested_name), cx);
                    }
                    DownloadOutcome::Asking(id) => {
                        self.asked_downloads.insert(*id, request.clone());
                        self.refuse_later(*id, true, cx);
                    }
                }
                cx.emit(BrowserEvent::DownloadRequested { request, outcome });
            }
            NativeEvent::Permission { request, asking } => {
                if asking {
                    self.refuse_later(request.id, false, cx);
                } else {
                    self.show_notice(format!("Blocked {:?} for {}", request.kind, request.origin), cx);
                }
                cx.emit(BrowserEvent::PermissionRequested { request, asking });
            }
            NativeEvent::Key(index) => self.run_reserved(index, window, cx),
            NativeEvent::Focus(got) => {
                if got {
                    window.focus(&self.focus, cx);
                    self.editing = false;
                }
                cx.emit(BrowserEvent::FocusChanged(got));
            }
            NativeEvent::Zoom(zoom) => {
                let ours = (zoom - self.shared.expected_zoom.get()).abs() < 0.001;
                self.zoom = zoom;
                if !ours {
                    self.shared.expected_zoom.set(zoom);
                    let url = self.url.clone();
                    if self.shared.settings.borrow_mut().remember_zoom(&url, zoom) {
                        cx.emit(BrowserEvent::SettingsChanged(self.settings()));
                    }
                }
                cx.emit(BrowserEvent::ZoomChanged(zoom));
            }
            NativeEvent::Snapshot(result) => {
                if self.layer.modal_open() {
                    if let Ok(bytes) = &result {
                        let scale = self.slot.geometry.get().map(|g| g.scale).filter(|s| *s > 0.0).unwrap_or(1.0);
                        let size = png_size(bytes).map(|(w, h)| size(px(w as f32 / scale), px(h as f32 / scale)));
                        if let Some(size) = size {
                            let image = Arc::new(Image::from_bytes(ImageFormat::Png, bytes.clone()));
                            *self.slot.snapshot.borrow_mut() = Some(Snapshot { image, size });
                        }
                    }
                    // Hidden by the layer right after the frame that draws the image.
                    self.slot.covered.set(true);
                }
                if let Err(e) = result {
                    log::warn!("page snapshot failed: {e}");
                }
            }
            NativeEvent::Suspended(result) => {
                if !matches!(result, Ok(true)) {
                    // Hidden with its low target still; tried again later.
                    crate::layer::suspend_refused(&self.slot, cx);
                }
                cx.emit(BrowserEvent::Suspended(result));
            }
            NativeEvent::Cleared { what, result } => {
                let text = match &result {
                    Ok(()) => format!("Cleared {what:?} for profile {}", self.options.profile.name),
                    Err(e) => format!("Could not clear {what:?}: {e}"),
                };
                self.show_notice(text, cx);
                cx.emit(BrowserEvent::BrowsingDataCleared { what, result });
            }
            NativeEvent::Selection(result) => match result {
                Ok(raw) => {
                    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                    let clip = build_clip(&raw, &self.url, &self.title, &self.options.profile.name, now);
                    cx.emit(BrowserEvent::Clipped(clip));
                }
                Err(e) => cx.emit(BrowserEvent::ClipFailed(e)),
            },
            NativeEvent::Extract { seq, devtools, result } => {
                // An answer for a request that was replaced or dropped.
                let Some(pending) = self.extracting.take_if(|p| p.seq == seq) else {
                    return;
                };
                let kind = pending.kind;
                let answer = result.and_then(|raw| if devtools { extract::devtools_value(&raw) } else { Ok(Some(raw)) });
                match answer.and_then(|json| match json {
                    Some(json) => extract::check_size(&json).map(|()| Some(json)),
                    None => Ok(None),
                }) {
                    Ok(Some(json)) => {
                        let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                        cx.emit(BrowserEvent::Extracted(Extracted {
                            kind,
                            url: pending.url,
                            title: pending.title,
                            profile: self.options.profile.name.clone(),
                            extracted_at_ms: now,
                            json,
                        }));
                    }
                    Ok(None) => cx.emit(BrowserEvent::PickCancelled),
                    Err(reason) => cx.emit(BrowserEvent::ExtractFailed { kind, reason }),
                }
            }
            NativeEvent::PostPress(params) => self.on_post_press(&params, cx),
            NativeEvent::AdsHidden { url, count } => {
                let site = url::Url::parse(&url).ok().and_then(|u| u.host_str().map(str::to_string));
                if let Some(site) = site {
                    cx.emit(BrowserEvent::AdsHidden { site, count });
                }
            }
            NativeEvent::ProcessFailed(kind) => {
                self.loading = false;
                self.show_notice("The page stopped working. Reload to try again.".into(), cx);
                cx.emit(BrowserEvent::ProcessFailed(kind));
            }
        }
        cx.notify();
    }

    /// Make WebView2's real zoom match the settings for the current site. A
    /// navigation can reset it (seen after a reload), so compare with the
    /// value WebView2 reports, not with the one last set. The new page still
    /// lays out once at 100% first: WebView2 hands the zoom to the page after
    /// its first script runs, even when it was set before the navigation
    /// committed (tried at NavigationStarting and ContentLoading).
    fn enforce_zoom(&mut self) {
        let wanted = self.shared.settings.borrow().zoom_for(&self.url);
        let actual = self.with_native(|n| n.zoom_factor()).flatten();
        if actual.is_some_and(|a| (a - wanted).abs() > 0.001) {
            self.with_native(|n| n.set_zoom(wanted));
        }
        self.zoom = wanted;
    }

    /// A call of the post script's binding. It is taken as a press only
    /// when it is one (the binding's name, a press number, within the size
    /// limit), the buttons are on, the page shown is on a post site, and
    /// presses do not come faster than a person makes them. A press that is
    /// not taken is answered, so its button does not wait.
    fn on_post_press(&mut self, params: &str, cx: &mut Context<Self>) {
        let (context, press, json) = match post_clip::read_binding_call(params) {
            Ok(call) => call,
            Err(refusal) => {
                log::warn!("a post's Clip button sent something that is not a press ({refusal:?})");
                return;
            }
        };
        if !self.options.post_page.clip {
            self.with_native(|n| n.answer_post(context, press, PressOutcome::Off));
            return;
        }
        let refusal = if !post_clip::is_post_site(&self.url) {
            "the page is not a post site's"
        } else {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
            if self.post_presses.allow(now) {
                let page_url = self.url.clone();
                cx.emit(BrowserEvent::PostPressed(PostPress { context, press, json, page_url, pressed_at_ms: now }));
                return;
            }
            "more presses came at once than a person makes; wait a moment"
        };
        self.with_native(|n| n.answer_post(context, press, PressOutcome::Failed));
        cx.emit(BrowserEvent::PostPressRefused(format!("The post was not clipped: {refusal}.")));
    }

    /// The zoom WebView2 reports for the page (None before creation).
    pub fn page_zoom(&self) -> Option<f64> {
        self.with_native(|n| n.zoom_factor()).flatten()
    }

    fn refuse_later(&mut self, id: u64, download: bool, cx: &mut Context<Self>) {
        let wait = self.options.answer_timeout;
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |v, cx| {
                // This task is the one running: detach it rather than drop it.
                if let Some(me) = v.answer_tasks.remove(&id) {
                    me.detach();
                }
                if download {
                    v.answer_download(id, DownloadDecision::Refuse, cx);
                } else {
                    v.answer_permission(id, false);
                }
            });
        });
        self.answer_tasks.insert(id, task);
    }

    fn run_reserved(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((text, key)) = BROWSER_SHORTCUTS.get(index) {
            match key {
                BrowserKey::FocusAddress => self.focus_address(window, cx),
                BrowserKey::Reload => self.reload(cx),
                BrowserKey::Back => self.back(cx),
                BrowserKey::Forward => self.forward(cx),
            }
            cx.emit(BrowserEvent::ReservedShortcut(text.to_string()));
            return;
        }
        let Some(reserved) = self.options.reserved.get(index - BROWSER_SHORTCUTS.len()) else { return };
        let (name, action) = (reserved.keys.to_string(), reserved.action.boxed_clone());
        window.focus(&self.focus, cx);
        window.dispatch_action(action, cx);
        cx.emit(BrowserEvent::ReservedShortcut(name));
    }

    // ------------------------------------------------------------ rendering

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger, border) = (theme.muted_foreground, theme.danger, theme.border);
        let ready = self.state == ViewState::Ready;
        let not_secure = || div().text_xs().text_color(danger).whitespace_nowrap().child("Not secure").into_any_element();
        let lock = match self.security() {
            Security::Secure => Some(icons::icon(icons::LOCK).xsmall().text_color(muted).into_any_element()),
            Security::NotSecure | Security::CertificateError => Some(not_secure()),
            Security::Local => Some(div().text_xs().text_color(muted).whitespace_nowrap().child("Local").into_any_element()),
            Security::None => None,
        };
        let bounds_cell = self.toolbar_bounds.clone();
        let extract_cell = self.extract_bounds.clone();
        let icon_button =
            |id: &'static str, svg: &'static [u8]| Button::new(id).ghost().xsmall().icon(icons::icon(svg));
        h_flex()
            .relative()
            .h(px(TOOLBAR_HEIGHT))
            .px_2()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(border)
            .child(
                canvas(move |b, _, _| bounds_cell.set(b), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .child(
                icon_button("web-back", icons::BACK)
                    .disabled(!self.can_back)
                    .on_click(cx.listener(|v, _, _, cx| v.back(cx))),
            )
            .child(
                icon_button("web-forward", icons::FORWARD)
                    .disabled(!self.can_forward)
                    .on_click(cx.listener(|v, _, _, cx| v.forward(cx))),
            )
            .child(if self.loading {
                icon_button("web-stop", icons::STOP).on_click(cx.listener(|v, _, _, cx| v.stop(cx)))
            } else {
                icon_button("web-reload", icons::RELOAD)
                    .disabled(!ready)
                    .on_click(cx.listener(|v, _, _, cx| v.reload(cx)))
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .items_center()
                    .children(lock)
                    .child(div().flex_1().min_w_0().child(Input::new(&self.address).small())),
            )
            .child(
                div()
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(muted)
                    .whitespace_nowrap()
                    .child(SharedString::from(self.options.profile.name.clone())),
            )
            .child(
                Button::new("web-clip")
                    .ghost()
                    .xsmall()
                    .icon(icons::icon(icons::CLIP))
                    .label("Clip")
                    .disabled(!ready)
                    .on_click(cx.listener(|v, _, _, cx| v.clip(cx))),
            )
            .child(
                div()
                    .relative()
                    .child(canvas(move |b, _, _| extract_cell.set(b), |_, _, _, _| {}).absolute().size_full())
                    .child(
                        Button::new("web-extract")
                            .ghost()
                            .xsmall()
                            .icon(icons::icon(icons::EXTRACT))
                            .label(if self.is_picking() { "Cancel pick" } else { "Extract" })
                            .disabled(!ready)
                            .on_click(cx.listener(|v, _, window, cx| {
                                if v.is_picking() {
                                    v.cancel_pick(cx);
                                } else if v.slot.menu.get().is_some() && v.extract_menu {
                                    v.close_menu(window, cx);
                                } else {
                                    v.close_menu(window, cx);
                                    v.open_extract_menu(window, cx);
                                }
                            })),
                    ),
            )
            .child(
                icon_button("web-menu", icons::MENU).on_click(cx.listener(|v, _, window, cx| {
                    if v.slot.menu.get().is_some() && !v.extract_menu {
                        v.close_menu(window, cx);
                    } else {
                        v.close_menu(window, cx);
                        v.open_menu(window, cx);
                    }
                })),
            )
    }

    fn render_progress(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let color = cx.theme().primary;
        div().h(px(2.)).w_full().relative().overflow_hidden().when(self.loading, |el| {
            el.child(
                div().absolute().top_0().h_full().w(relative(0.3)).bg(color).with_animation(
                    "web-loading",
                    Animation::new(Duration::from_millis(1100)).repeat(),
                    |bar, t| bar.left(relative(t * 1.3 - 0.3)),
                ),
            )
        })
    }

    fn render_menu(&self, token: crate::overlay::OverlayToken, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let tb = self.toolbar_bounds.get();
        let position = point(tb.origin.x + tb.size.width - px(MENU_WIDTH) - px(4.), tb.origin.y + tb.size.height + px(2.));
        let layer = self.layer.clone();
        let muted = theme.muted_foreground;
        let devtools = self.shared.settings.borrow().devtools;
        let muted_now = self.shared.settings.borrow().muted;
        let hover = theme.list_hover;
        let item = move |id: &'static str, label: String| {
            div()
                .id(id)
                .flex_1()
                .px_2()
                .py_1()
                .rounded_md()
                .text_sm()
                .whitespace_nowrap()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(label)
        };
        let folder = self
            .data_folder
            .clone()
            .unwrap_or_else(|| self.options.profile.data_dir.display().to_string());
        let menu = v_flex()
            .id("web-menu-popup")
            .relative()
            .w(px(MENU_WIDTH))
            .p_1()
            .gap_0p5()
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .shadow_md()
            .on_mouse_down_out(cx.listener(|v, _, window, cx| v.close_menu(window, cx)))
            .child(canvas(move |b, _, _| layer.update_overlay(token, b), |_, _, _, _| {}).absolute().size_full())
            .child(item("web-menu-home", "Home".into()).on_click(cx.listener(|v, _, w, cx| {
                v.close_menu(w, cx);
                v.go_home(cx);
            })))
            .child(
                h_flex()
                    .gap_1()
                    .child(item("web-menu-zoom-out", "Zoom −".into()).on_click(cx.listener(|v, _, _, cx| {
                        let z = v.zoom - 0.1;
                        v.set_zoom(z, cx);
                    })))
                    .child(
                        item("web-menu-zoom-reset", format!("{:.0}%", self.zoom * 100.0))
                            .on_click(cx.listener(|v, _, _, cx| v.set_zoom(1.0, cx))),
                    )
                    .child(item("web-menu-zoom-in", "Zoom +".into()).on_click(cx.listener(|v, _, _, cx| {
                        let z = v.zoom + 0.1;
                        v.set_zoom(z, cx);
                    }))),
            )
            .child(item("web-menu-mute", if muted_now { "Unmute".into() } else { "Mute".into() }).on_click(
                cx.listener(|v, _, _, cx| {
                    let mut s = v.settings();
                    s.muted = !s.muted;
                    v.apply_settings(s.clone(), cx);
                    cx.emit(BrowserEvent::SettingsChanged(s));
                }),
            ))
            .child(div().h(px(1.)).my_1().bg(theme.border))
            .child(item("web-menu-clear-cookies", "Clear cookies".into()).on_click(cx.listener(|v, _, w, cx| {
                v.close_menu(w, cx);
                v.clear_data(ClearData::Cookies, cx);
            })))
            .child(item("web-menu-clear-cache", "Clear cache".into()).on_click(cx.listener(|v, _, w, cx| {
                v.close_menu(w, cx);
                v.clear_data(ClearData::Cache, cx);
            })))
            .child(item("web-menu-clear-all", "Clear all browsing data".into()).on_click(cx.listener(|v, _, w, cx| {
                v.close_menu(w, cx);
                v.clear_data(ClearData::Everything, cx);
            })))
            .when(devtools, |m| {
                m.child(item("web-menu-devtools", "Open DevTools".into()).on_click(cx.listener(|v, _, w, cx| {
                    v.close_menu(w, cx);
                    v.open_devtools(cx);
                })))
            })
            .child(div().h(px(1.)).my_1().bg(theme.border))
            .child(
                v_flex()
                    .px_2()
                    .py_1()
                    .gap_0p5()
                    .text_xs()
                    .child(SharedString::from(format!("Profile: {}", self.options.profile.name)))
                    .child(div().text_color(muted).child(SharedString::from(format!("Data folder: {folder}")))),
            );
        deferred(anchored().position(position).snap_to_window().child(menu)).with_priority(1).into_any_element()
    }

    /// The Extract button's menu, under the button: one row per kind, its
    /// name and what it reads.
    fn render_extract_menu(&self, token: crate::overlay::OverlayToken, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (tb, button) = (self.toolbar_bounds.get(), self.extract_bounds.get());
        let position = point(button.origin.x, tb.origin.y + tb.size.height + px(2.));
        let layer = self.layer.clone();
        let (muted, hover) = (theme.muted_foreground, theme.list_hover);
        let rows = ExtractKind::ALL.map(|kind| {
            v_flex()
                .id(SharedString::from(format!("web-extract-{}", kind.id())))
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(div().text_sm().whitespace_nowrap().child(kind.title()))
                .child(div().text_xs().text_color(muted).whitespace_nowrap().child(kind.hint()))
                .on_click(cx.listener(move |v, _, window, cx| {
                    v.close_menu(window, cx);
                    v.extract(kind, cx);
                }))
        });
        let menu = v_flex()
            .id("web-extract-popup")
            .relative()
            .w(px(EXTRACT_MENU_WIDTH))
            .p_1()
            .gap_0p5()
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .shadow_md()
            .on_mouse_down_out(cx.listener(|v, _, window, cx| v.close_menu(window, cx)))
            .child(canvas(move |b, _, _| layer.update_overlay(token, b), |_, _, _, _| {}).absolute().size_full())
            .children(rows);
        deferred(anchored().position(position).snap_to_window().child(menu)).with_priority(1).into_any_element()
    }

    /// A message in the page area, with one button.
    fn render_message(
        &self,
        title: &'static str,
        detail: Option<String>,
        button: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .p_4()
            .child(div().text_sm().child(title))
            .children(detail.map(|d| div().text_xs().text_color(muted).child(SharedString::from(d))))
            .child(
                Button::new("web-reopen")
                    .small()
                    .label(button)
                    .on_click(cx.listener(|v, _, _, cx| v.reopen(None, cx))),
            )
            .into_any_element()
    }

    fn render_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let (r, g, b) = self.options.page_background;
        let page_bg = rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
        match &self.state {
            ViewState::Failed(message) => {
                return self.render_message("The browser could not start.", Some(message.clone()), "Try again", cx);
            }
            ViewState::Closed => {
                return self.render_message("The page closed itself.", None, "Open the home page", cx);
            }
            _ => {}
        }
        let snapshot = self.slot.covered.get().then(|| self.slot.snapshot.borrow().clone()).flatten();
        let body = match snapshot {
            // At its own size from the top left: a layout change while the
            // modal is open crops the picture instead of shrinking it.
            Some(shot) => div()
                .size_full()
                .relative()
                .overflow_hidden()
                .child(
                    img(shot.image)
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(shot.size.width)
                        .h(shot.size.height)
                        .object_fit(ObjectFit::Fill),
                )
                .into_any_element(),
            // Covered without a picture: the page area still tracks its place
            // (and the view is still created) but stays hidden.
            None => WebArea::new(self.slot.clone(), self.layer.clone(), cx.entity().downgrade()).into_any_element(),
        };
        let label = match self.state {
            ViewState::Waiting | ViewState::Creating => Some("Opening the page…"),
            _ => None,
        };
        div()
            .relative()
            .size_full()
            .bg(page_bg)
            .children(label.map(|l| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(rgb(0x888888))
                    .child(l)
            }))
            .child(body)
            .into_any_element()
    }
}

/// A locked view saves nothing and grants nothing, whatever the settings say.
/// No DevTools either: its throttling menu could take the view back online.
fn lock_settings(mut settings: BrowserSettings, locked: bool) -> BrowserSettings {
    if locked {
        settings.downloads = DownloadBehavior::Refuse;
        settings.permissions.clear();
        settings.block_popups = true;
        settings.devtools = false;
    }
    settings
}

/// Width and height from a PNG header.
fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

impl Render for BrowserView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inset = min_inset(self.options.card_radius, self.options.card_border);
        let notice = self.notice.as_ref().map(|(_, text)| {
            h_flex()
                .px_3()
                .py_1()
                .gap_2()
                .items_center()
                .bg(cx.theme().warning.opacity(0.18))
                .text_xs()
                .child(div().flex_1().min_w_0().child(text.clone()))
                .child(
                    Button::new("web-notice-close")
                        .ghost()
                        .xsmall()
                        .icon(icons::icon(icons::STOP))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.notice = None;
                            cx.notify();
                        })),
                )
        });
        let menu = self.slot.menu.get().map(|token| {
            if self.extract_menu { self.render_extract_menu(token, cx) } else { self.render_menu(token, cx) }
        });
        // Records that this view painted in this frame; the layer ends the
        // menu of a view that did not.
        let (slot, layer) = (self.slot.clone(), self.layer.clone());
        let painted = canvas(|_, _, _| (), move |_, _, _, _| slot.view_epoch.set(layer.epoch())).absolute().size_0();
        v_flex()
            .id("web-pane")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .on_action(cx.listener(|v, _: &FocusAddress, window, cx| v.focus_address(window, cx)))
            .on_action(cx.listener(|v, _: &Reload, _, cx| v.reload(cx)))
            .on_action(cx.listener(|v, _: &GoBack, _, cx| v.back(cx)))
            .on_action(cx.listener(|v, _: &GoForward, _, cx| v.forward(cx)))
            .on_action(cx.listener(|v, _: &StopLoading, _, cx| v.stop(cx)))
            .on_action(cx.listener(|v, _: &ClipPage, _, cx| v.clip(cx)))
            .on_action(cx.listener(|v, _: &CancelPick, _, cx| {
                if v.is_picking() {
                    v.cancel_pick(cx);
                } else {
                    cx.propagate();
                }
            }))
            .child(painted)
            .children(self.options.show_toolbar.then(|| self.render_toolbar(cx).into_any_element()))
            .child(self.render_progress(cx))
            .children(notice)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pl(px(inset))
                    .pr(px(inset))
                    .pb(px(inset))
                    .child(self.render_page(cx)),
            )
            .children(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::{lock_settings, png_size};
    use crate::policy::{PermissionKind, PermissionPolicy};
    use crate::settings::{BrowserSettings, DownloadBehavior};

    #[test]
    fn locked_views_save_and_grant_nothing() {
        let mut s = BrowserSettings {
            downloads: DownloadBehavior::SaveInto("C:\\Downloads".into()),
            devtools: true,
            block_popups: false,
            ..Default::default()
        };
        s.permissions.insert(PermissionKind::Camera, PermissionPolicy::Ask);
        assert_eq!(lock_settings(s.clone(), false), s);
        let locked = lock_settings(s, true);
        assert_eq!(locked.downloads, DownloadBehavior::Refuse);
        assert!(locked.permissions.is_empty() && !locked.devtools && locked.block_popups);
    }

    #[test]
    fn png_header_size() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend_from_slice(&1374u32.to_be_bytes());
        png.extend_from_slice(&739u32.to_be_bytes());
        assert_eq!(png_size(&png), Some((1374, 739)));
        assert_eq!(png_size(b"not a png at all, not at all"), None);
        assert_eq!(png_size(&png[..20]), None);
    }
}
