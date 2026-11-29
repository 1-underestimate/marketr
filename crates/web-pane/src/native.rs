//! The WebView2 side (Windows): starting a profile's browser, creating a view,
//! the events wry does not wrap, settings, and the window calls (bounds,
//! region, visibility, snapshot, suspend).
//!
//! WebView2 calls every handler on the UI thread from the message loop, outside
//! GPUI. Handlers only push a [`NativeEvent`] into a channel; the view reads it
//! inside GPUI. Requests that need an answer (downloads, permissions) keep
//! their deferral in [`Shared::pending`] until the host answers.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::num::NonZeroIsize;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use futures::channel::{mpsc, oneshot};
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, CapturePreviewCompletedHandler, ClearBrowsingDataCompletedHandler,
    CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler, ExecuteScriptCompletedHandler,
    FocusChangedEventHandler, HistoryChangedEventHandler, LaunchingExternalUriSchemeEventHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, ProcessFailedEventHandler, ServerCertificateErrorDetectedEventHandler,
    SourceChangedEventHandler, StateChangedEventHandler, TrySuspendCompletedHandler, WindowCloseRequestedEventHandler,
    ZoomFactorChangedEventHandler, take_pwstr,
};
use webview2_com::DownloadStartingEventHandler;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, RGN_DIFF, SetWindowRgn};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, IStream};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyWindow, FindWindowExW, IsWindow};
use windows::core::{HSTRING, Interface as _, PCWSTR, PWSTR, w};
use wry::dpi::{PhysicalPosition, PhysicalSize};
use wry::{WebViewBuilderExtWindows as _, WebViewExtWindows as _};

use crate::keys::{KeyInput, KeyPhase, KeyRoute, Shortcut, match_reserved};
use crate::lifecycle::{DevRect, RegionPlan};
use crate::policy::{self, DownloadDecision, DownloadPlan, DownloadRequest, PermissionKind, PermissionPolicy, Refusal};
use crate::profile::{Launch, dir_key};
use crate::settings::{BrowserSettings, ColorScheme, TrackingPrevention};

pub(crate) type Env = ICoreWebView2Environment;
pub(crate) type Tx = mpsc::UnboundedSender<NativeEvent>;

/// Everything a native handler reports to the view.
#[derive(Debug)]
pub(crate) enum NativeEvent {
    Title(String),
    /// The address changed; `new_document` is false for same-page moves.
    Source { url: String, new_document: bool },
    History { back: bool, forward: bool },
    LoadStarted { url: String, redirected: bool },
    LoadFinished { ok: bool, status: i32 },
    /// WebView2 could not verify a server certificate (its error page or a
    /// cancelled request follows; nothing is allowed).
    CertificateError { url: String, status: i32 },
    /// The page called window.close() and wry destroyed the view's window.
    Closed,
    Refused { url: String, refusal: Refusal },
    NewWindow { url: String, user_initiated: bool },
    Download { request: DownloadRequest, outcome: DownloadOutcome },
    Permission { request: policy::PermissionRequest, asking: bool },
    Key(usize),
    Focus(bool),
    Zoom(f64),
    Snapshot(Result<Vec<u8>, String>),
    Suspended(Result<bool, String>),
    Cleared { what: ClearData, result: Result<(), String> },
    Selection(Result<String, String>),
    ProcessFailed(i32),
}

/// What happened to a download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadOutcome {
    Refused,
    /// Being written to this new file (an existing file is never replaced).
    Saving(PathBuf),
    /// Waiting for [`crate::BrowserView::answer_download`] with this id.
    Asking(u64),
    /// Allowed, but no file could be made for it; cancelled.
    Failed(String),
}

/// Browsing data a profile can clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearData {
    Cookies,
    Cache,
    /// Cookies, storage, cache, history, passwords, autofill: everything.
    Everything,
}

pub(crate) enum Pending {
    Download(ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral),
    Permission(ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2Deferral),
}

/// State the view and its native handlers both use.
pub(crate) struct Shared {
    pub settings: RefCell<BrowserSettings>,
    /// Browser shortcuts first, then the host's.
    pub reserved: RefCell<Vec<Shortcut>>,
    pub pending: RefCell<HashMap<u64, Pending>>,
    pub next_id: Cell<u64>,
    pub focused: Cell<bool>,
    /// The zoom this crate last set, to tell it from the user's.
    pub expected_zoom: Cell<f64>,
    /// The last top-level navigation that was not cancelled: its URL and
    /// whether the user or the host started it (WebView2 counts host API
    /// navigations as user initiated). A download of exactly that URL
    /// consumes it.
    pub last_navigation: RefCell<Option<(String, bool)>>,
    /// Empty files reserved for downloads still in progress.
    pub placeholders: RefCell<Vec<PathBuf>>,
}

impl Shared {
    pub fn new(settings: BrowserSettings, reserved: Vec<Shortcut>) -> Rc<Self> {
        let zoom = settings.default_zoom;
        Rc::new(Self {
            settings: RefCell::new(settings),
            reserved: RefCell::new(reserved),
            pending: RefCell::new(HashMap::new()),
            next_id: Cell::new(1),
            focused: Cell::new(false),
            expected_zoom: Cell::new(zoom),
            last_navigation: RefCell::new(None),
            placeholders: RefCell::new(Vec::new()),
        })
    }

    /// Whether the navigation that became the download of `url` came from
    /// the user. Unknown (no matching navigation) is false.
    fn take_user_navigation(&self, url: &str) -> bool {
        self.last_navigation.borrow_mut().take_if(|(u, _)| u == url).is_some_and(|(_, user)| user)
    }

    fn next(&self) -> u64 {
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        id
    }
}

// ------------------------------------------------------------------ profiles

/// Start the browser of one data folder. The completion handler always sends
/// its result, errors included, so this never waits forever on a failure
/// (lb-wry's own environment code drops errors and hangs).
pub(crate) fn start_environment(data_dir: &Path, launch: &Launch) -> impl Future<Output = Result<Env, String>> + 'static {
    // SAFETY: COM on the UI thread; repeated calls only return S_FALSE.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let (tx, rx) = oneshot::channel::<Result<Env, String>>();
    let options = CoreWebView2EnvironmentOptions::default();
    // SAFETY: plain setters on our own options object.
    unsafe {
        options.set_additional_browser_arguments(launch.browser_arguments());
        if let Some(lang) = &launch.language {
            options.set_language(lang.clone());
        }
        // A second process may not share this folder (it gets an error, not a hang).
        options.set_exclusive_user_data_folder_access(true);
        options.set_are_browser_extensions_enabled(false);
        options.set_enable_tracking_prevention(true);
    }
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, env| {
        let out = result
            .map_err(|e| e.message().to_string())
            .and_then(|()| env.ok_or_else(|| "WebView2 returned no environment".to_string()));
        let _ = tx.send(out);
        Ok(())
    }));
    let dir = HSTRING::from(data_dir.as_os_str());
    let options: ICoreWebView2EnvironmentOptions = options.into();
    // SAFETY: all arguments outlive the call; the handler is reference counted.
    let started = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, &options, &handler) };
    async move {
        started.map_err(|e| e.message().to_string())?;
        rx.await.map_err(|_| "the browser start was cancelled".to_string())?
    }
}

/// Create the data folder if it is missing and name it for the registry.
/// Fails at once when the path is not a folder (WebView2 would start a
/// browser process that never answers and outlives the app).
pub(crate) fn prepare_data_dir(dir: &Path) -> Result<String, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let meta = std::fs::metadata(dir).map_err(|e| e.to_string())?;
    if !meta.is_dir() {
        return Err("the path is not a folder".into());
    }
    Ok(lookup_key(dir))
}

/// The registry key of a folder: its file identity when it exists, so every
/// spelling of one folder matches; the cleaned path otherwise.
pub(crate) fn lookup_key(dir: &Path) -> String {
    match folder_identity(dir) {
        Some((volume, index)) => format!("id:{volume:08x}:{index:016x}"),
        None => dir_key(dir),
    }
}

/// Volume serial number and file index of an existing folder.
fn folder_identity(dir: &Path) -> Option<(u32, u64)> {
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::AsRawHandle as _;
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES.0)
        .share_mode((FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE).0)
        // Needed to open a folder.
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(dir)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: a handle we own for the duration of the call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.ok()?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0 {
        return None;
    }
    Some((info.dwVolumeSerialNumber, (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow)))
}

/// The data folder WebView2 really uses for an environment.
pub(crate) fn user_data_folder(env: &Env) -> Option<String> {
    // SAFETY: COM getter; the string is freed by take_pwstr.
    unsafe {
        let env7 = env.cast::<ICoreWebView2Environment7>().ok()?;
        let mut p = PWSTR::null();
        env7.UserDataFolder(&mut p).ok()?;
        Some(take_pwstr(p))
    }
}

// ------------------------------------------------------------------ creation

/// The window's HWND as a raw-window-handle value wry can borrow in a task.
struct ParentHwnd(isize);

impl HasWindowHandle for ParentHwnd {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let hwnd = NonZeroIsize::new(self.0).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(hwnd));
        // SAFETY: the GPUI window outlives the views created in it.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

pub(crate) fn window_hwnd(window: &impl HasWindowHandle) -> Option<isize> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

pub(crate) struct CreateArgs {
    pub parent: isize,
    pub env: Env,
    pub bounds: DevRect,
    pub background: (u8, u8, u8),
}

fn wry_rect(r: DevRect) -> wry::Rect {
    wry::Rect {
        position: PhysicalPosition::new(r.left, r.top).into(),
        size: PhysicalSize::new(r.width().max(1) as u32, r.height().max(1) as u32).into(),
    }
}

/// Create a hidden view in the window. Uses lb-wry's async path, which does
/// not block the UI thread and returns an error when WebView2 fails.
pub(crate) async fn create(args: CreateArgs, shared: Rc<Shared>, tx: Tx) -> Result<NativeWeb, String> {
    let parent = ParentHwnd(args.parent);
    let s = shared.settings.borrow().clone();
    let (r, g, b) = args.background;
    let title_tx = tx.clone();
    let nav_tx = tx.clone();
    let builder = wry::WebViewBuilder::new()
        .with_environment(args.env)
        .with_visible(false)
        .with_focused(false)
        .with_bounds(wry_rect(args.bounds))
        .with_devtools(s.devtools)
        .with_hotkeys_zoom(s.zoom_keys)
        .with_clipboard(false)
        .with_back_forward_navigation_gestures(s.swipe_navigation)
        .with_default_context_menus(s.context_menus)
        .with_background_color((r, g, b, 255))
        .with_document_title_changed_handler(move |title| {
            let _ = title_tx.unbounded_send(NativeEvent::Title(title));
        })
        .with_navigation_handler(move |url| match policy::check_navigation(&url) {
            Ok(()) => true,
            Err(refusal) => {
                let _ = nav_tx.unbounded_send(NativeEvent::Refused { url, refusal });
                false
            }
        })
        // Cancel by default; our own DownloadStarting handler decides.
        .with_download_started_handler(|_, _| false);
    let building = ContainerGuard::new(Box::pin(builder.build_as_child_async(&parent)), HWND(args.parent as _));
    let webview = building.await.map_err(|e| match e {
        // lb-wry drops WebView2's error and reports only that its channel closed.
        wry::Error::WebView2Error(webview2_com::Error::TaskCanceled) => "WebView2 refused to create the view \
             (TaskCanceled). The data folder may be in use by another process."
            .to_string(),
        other => other.to_string(),
    })?;
    NativeWeb::attach(webview, shared, tx)
}

/// wry's host windows (class `WRY_WEBVIEW`) directly under `parent`.
pub(crate) fn wry_children(parent: HWND) -> Vec<isize> {
    let mut out = Vec::new();
    let mut after: Option<HWND> = None;
    // SAFETY: plain window enumeration; no further window ends the loop.
    while let Ok(h) = unsafe { FindWindowExW(Some(parent), after, w!("WRY_WEBVIEW"), PCWSTR::null()) } {
        if h.is_invalid() || out.len() > 4096 {
            break;
        }
        out.push(h.0 as isize);
        after = Some(h);
    }
    out
}

/// Wraps lb-wry's async creation. lb-wry makes its host window in the first
/// poll and only destroys it from a finished view, so a creation that fails,
/// times out or is dropped (the pane closed) would leave a hidden window in
/// the GPUI window. The guard notes which window the first poll made and
/// destroys it unless the view was built.
struct ContainerGuard<F> {
    inner: Pin<Box<F>>,
    parent: HWND,
    started: bool,
    container: Option<HWND>,
}

impl<F> ContainerGuard<F> {
    fn new(inner: Pin<Box<F>>, parent: HWND) -> Self {
        Self { inner, parent, started: false, container: None }
    }

    fn destroy(&mut self) {
        if let Some(h) = self.container.take() {
            // SAFETY: the window this creation made; checked to still exist.
            unsafe {
                if IsWindow(Some(h)).as_bool() {
                    let _ = DestroyWindow(h);
                }
            }
        }
    }
}

impl<F: Future<Output = wry::Result<wry::WebView>>> Future for ContainerGuard<F> {
    type Output = wry::Result<wry::WebView>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        let before = (!this.started).then(|| wry_children(this.parent));
        let result = this.inner.as_mut().poll(cx);
        if let Some(before) = before {
            this.started = true;
            this.container =
                wry_children(this.parent).into_iter().find(|h| !before.contains(h)).map(|h| HWND(h as _));
        }
        match result {
            Poll::Ready(Ok(webview)) => {
                this.container = None;
                Poll::Ready(Ok(webview))
            }
            Poll::Ready(Err(e)) => {
                this.destroy();
                Poll::Ready(Err(e))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl<F> Drop for ContainerGuard<F> {
    fn drop(&mut self) {
        self.destroy();
    }
}

// ------------------------------------------------------------------ the view

pub(crate) struct NativeWeb {
    webview: wry::WebView,
    core: ICoreWebView2,
    controller: ICoreWebView2Controller,
    /// wry's child window that hosts the controller.
    host: HWND,
    shown: Cell<bool>,
    bounds: Cell<Option<DevRect>>,
    region: RefCell<Option<RegionPlan>>,
    shared: Rc<Shared>,
    tx: Tx,
}

impl NativeWeb {
    fn attach(webview: wry::WebView, shared: Rc<Shared>, tx: Tx) -> Result<Self, String> {
        let core = webview.webview();
        let controller = webview.controller();
        let mut host = HWND::default();
        // SAFETY: wry created the controller with its child HWND as parent.
        unsafe { controller.ParentWindow(&mut host) }.map_err(|e| e.message().to_string())?;
        let this = Self {
            webview,
            core,
            controller,
            host,
            shown: Cell::new(false),
            bounds: Cell::new(None),
            region: RefCell::new(None),
            shared,
            tx,
        };
        this.register().map_err(|e| format!("event registration failed: {}", e.message()))?;
        Ok(this)
    }

    fn send(tx: &Tx, ev: NativeEvent) {
        let _ = tx.unbounded_send(ev);
    }

    fn register(&self) -> windows::core::Result<()> {
        let core = &self.core;
        let controller = &self.controller;
        let mut token = 0i64;
        // SAFETY: registrations on live COM objects on the UI thread. Every
        // handler only reads its arguments and queues an event.
        unsafe {
            let tx = self.tx.clone();
            core.add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |wv, args| {
                    if let Some(wv) = wv {
                        let mut p = PWSTR::null();
                        wv.Source(&mut p)?;
                        let mut new_document = windows::core::BOOL::from(true);
                        if let Some(args) = args {
                            args.IsNewDocument(&mut new_document)?;
                        }
                        let new_document = new_document.as_bool();
                        Self::send(&tx, NativeEvent::Source { url: take_pwstr(p), new_document });
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            let tx = self.tx.clone();
            core.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |wv, _| {
                    if let Some(wv) = wv {
                        let (mut back, mut forward) = (Default::default(), Default::default());
                        wv.CanGoBack(&mut back)?;
                        wv.CanGoForward(&mut forward)?;
                        Self::send(&tx, NativeEvent::History { back: back.as_bool(), forward: forward.as_bool() });
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            // Registered after wry's policy handler, so Cancel is already decided.
            let (tx, shared) = (self.tx.clone(), self.shared.clone());
            core.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut cancel = Default::default();
                        args.Cancel(&mut cancel)?;
                        if !cancel.as_bool() {
                            let mut p = PWSTR::null();
                            args.Uri(&mut p)?;
                            let url = take_pwstr(p);
                            let (mut user, mut redirected) = (Default::default(), Default::default());
                            args.IsUserInitiated(&mut user)?;
                            args.IsRedirected(&mut redirected)?;
                            *shared.last_navigation.borrow_mut() = Some((url.clone(), user.as_bool()));
                            Self::send(&tx, NativeEvent::LoadStarted { url, redirected: redirected.as_bool() });
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            let tx = self.tx.clone();
            core.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut ok = Default::default();
                        args.IsSuccess(&mut ok)?;
                        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                        args.WebErrorStatus(&mut status)?;
                        Self::send(&tx, NativeEvent::LoadFinished { ok: ok.as_bool(), status: status.0 });
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            // wry already marks every request handled (no pop-up window); we
            // only report it and let the view decide where it opens.
            let tx = self.tx.clone();
            core.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        args.SetHandled(true)?;
                        let mut p = PWSTR::null();
                        args.Uri(&mut p)?;
                        let mut user = Default::default();
                        args.IsUserInitiated(&mut user)?;
                        Self::send(&tx, NativeEvent::NewWindow { url: take_pwstr(p), user_initiated: user.as_bool() });
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            let core4 = core.cast::<ICoreWebView2_4>()?;
            let (tx, shared) = (self.tx.clone(), self.shared.clone());
            core4.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        Self::on_download(&args, &shared, &tx)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            let (tx, shared) = (self.tx.clone(), self.shared.clone());
            core.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        Self::on_permission(&args, &shared, &tx)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            // mailto:, ms-settings: and friends would offer to start another app.
            if let Ok(core18) = core.cast::<ICoreWebView2_18>() {
                let tx = self.tx.clone();
                core18.add_LaunchingExternalUriScheme(
                    &LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            args.SetCancel(true)?;
                            let mut p = PWSTR::null();
                            args.Uri(&mut p)?;
                            let url = take_pwstr(p);
                            let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
                            Self::send(&tx, NativeEvent::Refused { url, refusal: Refusal::Scheme(scheme) });
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }

            let tx = self.tx.clone();
            core.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                        args.ProcessFailedKind(&mut kind)?;
                        Self::send(&tx, NativeEvent::ProcessFailed(kind.0));
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            // wry's own handler destroys the host window; this one tells the view.
            let tx = self.tx.clone();
            core.add_WindowCloseRequested(
                &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                    Self::send(&tx, NativeEvent::Closed);
                    Ok(())
                })),
                &mut token,
            )?;

            // Only observed: the action stays the default (WebView2's error
            // page for navigations, cancel for other requests).
            if let Ok(core14) = core.cast::<ICoreWebView2_14>() {
                let tx = self.tx.clone();
                core14.add_ServerCertificateErrorDetected(
                    &ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let mut p = PWSTR::null();
                            args.RequestUri(&mut p)?;
                            let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                            args.ErrorStatus(&mut status)?;
                            Self::send(&tx, NativeEvent::CertificateError { url: take_pwstr(p), status: status.0 });
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }

            let tx = self.tx.clone();
            controller.add_ZoomFactorChanged(
                &ZoomFactorChangedEventHandler::create(Box::new(move |c, _| {
                    if let Some(c) = c {
                        let mut z = 1.0;
                        c.ZoomFactor(&mut z)?;
                        Self::send(&tx, NativeEvent::Zoom(z));
                    }
                    Ok(())
                })),
                &mut token,
            )?;

            for got in [true, false] {
                let (tx, shared) = (self.tx.clone(), self.shared.clone());
                let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
                    shared.focused.set(got);
                    Self::send(&tx, NativeEvent::Focus(got));
                    Ok(())
                }));
                if got {
                    controller.add_GotFocus(&handler, &mut token)?;
                } else {
                    controller.add_LostFocus(&handler, &mut token)?;
                }
            }

            let (tx, shared) = (self.tx.clone(), self.shared.clone());
            controller.add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        let input = key_input(&args)?;
                        match match_reserved(&shared.reserved.borrow(), &input) {
                            KeyRoute::Page => {}
                            KeyRoute::Swallow => args.SetHandled(true)?,
                            KeyRoute::Run(i) => {
                                args.SetHandled(true)?;
                                Self::send(&tx, NativeEvent::Key(i));
                            }
                        }
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        }
        Ok(())
    }

    fn on_download(
        args: &ICoreWebView2DownloadStartingEventArgs,
        shared: &Rc<Shared>,
        tx: &Tx,
    ) -> windows::core::Result<()> {
        // SAFETY: COM calls on the event's own arguments, on the UI thread.
        unsafe {
            let op = args.DownloadOperation()?;
            let mut p = PWSTR::null();
            op.Uri(&mut p)?;
            let url = take_pwstr(p);
            let mut p = PWSTR::null();
            op.MimeType(&mut p)?;
            let mime_type = take_pwstr(p);
            let mut p = PWSTR::null();
            args.ResultFilePath(&mut p)?;
            let path = take_pwstr(p);
            let suggested_name =
                Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let user_initiated = shared.take_user_navigation(&url);
            let request = DownloadRequest { url, suggested_name, mime_type, user_initiated };
            let behavior = shared.settings.borrow().downloads.clone();
            let outcome = match policy::download_plan(&behavior, &request.suggested_name, user_initiated) {
                DownloadPlan::Refuse => {
                    args.SetCancel(true)?;
                    DownloadOutcome::Refused
                }
                DownloadPlan::Save(dir) => match save_download(args, &op, &dir, &request.suggested_name, shared) {
                    Ok(target) => DownloadOutcome::Saving(target),
                    Err(e) => {
                        args.SetCancel(true)?;
                        DownloadOutcome::Failed(e)
                    }
                },
                DownloadPlan::Ask => {
                    let deferral = args.GetDeferral()?;
                    let id = shared.next();
                    shared.pending.borrow_mut().insert(id, Pending::Download(args.clone(), deferral));
                    DownloadOutcome::Asking(id)
                }
            };
            Self::send(tx, NativeEvent::Download { request, outcome });
        }
        Ok(())
    }

    fn on_permission(
        args: &ICoreWebView2PermissionRequestedEventArgs,
        shared: &Rc<Shared>,
        tx: &Tx,
    ) -> windows::core::Result<()> {
        // SAFETY: COM calls on the event's own arguments, on the UI thread.
        unsafe {
            let mut k = COREWEBVIEW2_PERMISSION_KIND::default();
            args.PermissionKind(&mut k)?;
            let mut p = PWSTR::null();
            args.Uri(&mut p)?;
            let uri = take_pwstr(p);
            let mut user = Default::default();
            args.IsUserInitiated(&mut user)?;
            // The host answers each time; nothing is remembered in the profile.
            if let Ok(a3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                let _ = a3.SetSavesInProfile(false);
            }
            let kind = permission_kind(k);
            let origin = url::Url::parse(&uri).map(|u| u.origin().ascii_serialization()).unwrap_or(uri);
            let policy = shared.settings.borrow().permission(kind);
            let id = shared.next();
            let asking = policy == PermissionPolicy::Ask;
            if asking {
                let deferral = args.GetDeferral()?;
                shared.pending.borrow_mut().insert(id, Pending::Permission(args.clone(), deferral));
            } else {
                args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
            }
            let request = policy::PermissionRequest { id, kind, origin, user_initiated: user.as_bool() };
            Self::send(tx, NativeEvent::Permission { request, asking });
        }
        Ok(())
    }

    /// Answer a download that waits for the host. Unknown ids are ignored.
    /// Returns the new file, or why none was made.
    pub fn answer_download(
        &self,
        id: u64,
        decision: &DownloadDecision,
        suggested: &str,
    ) -> Option<Result<PathBuf, String>> {
        let Some(Pending::Download(args, deferral)) = self.take_pending(id, true) else { return None };
        // SAFETY: the deferred event's arguments, completed exactly once.
        unsafe {
            let result = match decision {
                DownloadDecision::Refuse => Err("refused".to_string()),
                DownloadDecision::SaveInto(dir) => args
                    .DownloadOperation()
                    .map_err(|e| e.message().to_string())
                    .and_then(|op| save_download(&args, &op, dir, suggested, &self.shared)),
            };
            if result.is_err() {
                let _ = args.SetCancel(true);
            }
            let _ = deferral.Complete();
            Some(result)
        }
    }

    pub fn answer_permission(&self, id: u64, allow: bool) -> bool {
        let Some(Pending::Permission(args, deferral)) = self.take_pending(id, false) else { return false };
        let state = if allow { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY };
        // SAFETY: the deferred event's arguments, completed exactly once.
        unsafe {
            let _ = args.SetState(state);
            let _ = deferral.Complete();
        }
        true
    }

    fn take_pending(&self, id: u64, download: bool) -> Option<Pending> {
        let mut pending = self.shared.pending.borrow_mut();
        let matches = match pending.get(&id) {
            Some(Pending::Download(..)) => download,
            Some(Pending::Permission(..)) => !download,
            None => false,
        };
        if matches { pending.remove(&id) } else { None }
    }

    /// Refuse everything still waiting (the view is going away).
    pub fn refuse_all_pending(&self) {
        let ids: Vec<u64> = self.shared.pending.borrow().keys().copied().collect();
        for id in ids {
            if self.answer_download(id, &DownloadDecision::Refuse, "").is_none() {
                self.answer_permission(id, false);
            }
        }
    }

    // -------------------------------------------------------------- window

    /// Whether wry's host window still exists (a page's window.close() makes
    /// wry destroy it).
    pub fn alive(&self) -> bool {
        // SAFETY: IsWindow accepts any handle.
        unsafe { IsWindow(Some(self.host)).as_bool() }
    }

    pub fn is_shown(&self) -> bool {
        self.shown.get()
    }

    pub fn set_bounds(&self, doc: DevRect) {
        if self.bounds.get() == Some(doc) {
            return;
        }
        if let Err(e) = self.webview.set_bounds(wry_rect(doc)) {
            log::warn!("web view bounds: {e}");
        }
        self.bounds.set(Some(doc));
    }

    /// The only place that sets this view's window region.
    pub fn apply_region(&self, plan: &RegionPlan) {
        if self.region.borrow().as_ref() == Some(plan) {
            return;
        }
        // SAFETY: regions are local to wry's child window; on success the
        // system owns the region, on failure we delete it.
        unsafe {
            match plan {
                RegionPlan::Full | RegionPlan::Nothing => {
                    SetWindowRgn(self.host, None, true);
                }
                RegionPlan::Clipped { visible, holes } => {
                    let rgn = CreateRectRgn(visible.left, visible.top, visible.right, visible.bottom);
                    for h in holes {
                        let hole = CreateRectRgn(h.left, h.top, h.right, h.bottom);
                        CombineRgn(Some(rgn), Some(rgn), Some(hole), RGN_DIFF);
                        let _ = DeleteObject(hole.into());
                    }
                    if SetWindowRgn(self.host, Some(rgn), true) == 0 {
                        let _ = DeleteObject(rgn.into());
                    }
                }
            }
        }
        *self.region.borrow_mut() = Some(plan.clone());
    }

    pub fn set_shown(&self, on: bool) {
        if self.shown.get() == on {
            return;
        }
        if !on && self.shared.focused.get() {
            // Give keyboard focus back to the GPUI window before hiding.
            let _ = self.webview.focus_parent();
        }
        if let Err(e) = self.webview.set_visible(on) {
            log::warn!("web view visibility: {e}");
        }
        self.shown.set(on);
    }

    pub fn focus(&self) {
        let _ = self.webview.focus();
    }

    pub fn focus_parent(&self) {
        if self.shared.focused.get() {
            let _ = self.webview.focus_parent();
        }
    }

    // -------------------------------------------------------------- navigation

    pub fn load(&self, url: &str) -> Result<(), String> {
        self.webview.load_url(url).map_err(|e| e.to_string())
    }

    pub fn back(&self) {
        // SAFETY: plain COM call.
        let _ = unsafe { self.core.GoBack() };
    }

    pub fn forward(&self) {
        // SAFETY: plain COM call.
        let _ = unsafe { self.core.GoForward() };
    }

    pub fn reload(&self) {
        let _ = self.webview.reload();
    }

    pub fn stop(&self) {
        // SAFETY: plain COM call.
        let _ = unsafe { self.core.Stop() };
    }

    pub fn open_devtools(&self) {
        // SAFETY: plain COM call; refused by WebView2 when DevTools are off.
        let _ = unsafe { self.core.OpenDevToolsWindow() };
    }

    /// Run the fixed selection script; the result arrives as `Selection`.
    pub fn read_selection(&self) {
        let tx = self.tx.clone();
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |result, json| {
            Self::send(&tx, NativeEvent::Selection(result.map(|()| json).map_err(|e| e.message().to_string())));
            Ok(())
        }));
        let script = HSTRING::from(crate::clip::SELECTION_SCRIPT);
        // SAFETY: the script is a constant; the handler is reference counted.
        if let Err(e) = unsafe { self.core.ExecuteScript(&script, &handler) } {
            Self::send(&self.tx, NativeEvent::Selection(Err(e.message().to_string())));
        }
    }

    pub fn set_zoom(&self, zoom: f64) {
        self.shared.expected_zoom.set(zoom);
        let _ = self.webview.zoom(zoom);
    }

    /// The zoom WebView2 is really using.
    pub fn zoom_factor(&self) -> Option<f64> {
        let mut z = 0.0;
        // SAFETY: plain COM getter.
        unsafe { self.controller.ZoomFactor(&mut z) }.ok().map(|()| z)
    }

    // -------------------------------------------------------------- snapshot, suspend

    /// Ask for a PNG of the page; arrives as `Snapshot`.
    pub fn capture(&self) {
        let tx = self.tx.clone();
        // SAFETY: the stream lives in the handler until it completes.
        let started = unsafe {
            (|| -> windows::core::Result<()> {
                let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
                let st = stream.clone();
                let handler = CapturePreviewCompletedHandler::create(Box::new(move |r| {
                    let bytes = r.map_err(|e| e.message().to_string()).and_then(|()| read_stream(&st));
                    Self::send(&tx, NativeEvent::Snapshot(bytes));
                    Ok(())
                }));
                self.core.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler)
            })()
        };
        if let Err(e) = started {
            Self::send(&self.tx, NativeEvent::Snapshot(Err(e.message().to_string())));
        }
    }

    /// TrySuspend; the view must be hidden. Arrives as `Suspended`.
    pub fn try_suspend(&self) {
        let tx = self.tx.clone();
        let tx2 = self.tx.clone();
        // SAFETY: plain COM calls.
        let res = unsafe {
            self.core.cast::<ICoreWebView2_3>().and_then(|core3| {
                let handler = TrySuspendCompletedHandler::create(Box::new(move |r, ok| {
                    Self::send(&tx, NativeEvent::Suspended(r.map(|()| ok).map_err(|e| e.message().to_string())));
                    Ok(())
                }));
                core3.TrySuspend(&handler)
            })
        };
        if let Err(e) = res {
            Self::send(&tx2, NativeEvent::Suspended(Err(e.message().to_string())));
        }
    }

    pub fn is_suspended(&self) -> bool {
        // SAFETY: plain COM getter.
        unsafe {
            let mut b = Default::default();
            self.core.cast::<ICoreWebView2_3>().and_then(|c| c.IsSuspended(&mut b)).is_ok() && b.as_bool()
        }
    }

    pub fn resume(&self) {
        // SAFETY: plain COM call.
        let _ = unsafe { self.core.cast::<ICoreWebView2_3>().and_then(|c| c.Resume()) };
    }

    // -------------------------------------------------------------- profile data

    pub fn clear_data(&self, what: ClearData) {
        let kinds = match what {
            ClearData::Cookies => COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
            ClearData::Cache => COREWEBVIEW2_BROWSING_DATA_KINDS(
                COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0 | COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE.0,
            ),
            ClearData::Everything => COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_PROFILE,
        };
        let tx = self.tx.clone();
        let tx2 = self.tx.clone();
        // SAFETY: plain COM calls.
        let res = unsafe {
            (|| -> windows::core::Result<()> {
                let profile = self.core.cast::<ICoreWebView2_13>()?.Profile()?.cast::<ICoreWebView2Profile2>()?;
                let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |r| {
                    Self::send(&tx, NativeEvent::Cleared { what, result: r.map_err(|e| e.message().to_string()) });
                    Ok(())
                }));
                profile.ClearBrowsingData(kinds, &handler)
            })()
        };
        if let Err(e) = res {
            Self::send(&tx2, NativeEvent::Cleared { what, result: Err(e.message().to_string()) });
        }
    }

    pub fn user_data_folder(&self) -> Option<String> {
        user_data_folder(&self.webview.environment())
    }

    // -------------------------------------------------------------- settings

    /// Apply settings and report each one (`Err` = not available here).
    pub fn apply_settings(&self, s: &BrowserSettings) -> Vec<(&'static str, Result<(), String>)> {
        fn r(res: windows::core::Result<()>) -> Result<(), String> {
            res.map_err(|e| e.message().to_string())
        }
        let mut out = Vec::new();
        // SAFETY: setters on this view's own settings and profile objects.
        unsafe {
            match self.core.Settings() {
                Ok(st) => {
                    out.push(("status_bar", r(st.SetIsStatusBarEnabled(s.status_bar))));
                    out.push(("devtools", r(st.SetAreDevToolsEnabled(s.devtools))));
                    out.push(("zoom_keys", r(st.SetIsZoomControlEnabled(s.zoom_keys))));
                    out.push(("context_menus", r(st.SetAreDefaultContextMenusEnabled(s.context_menus))));
                    // Pages can never post messages to the app.
                    out.push(("web_messages_off", r(st.SetIsWebMessageEnabled(false))));
                    out.push(("builtin_error_page", r(st.SetIsBuiltInErrorPageEnabled(true))));
                    let st4 = st.cast::<ICoreWebView2Settings4>();
                    out.push(("password_autosave", r(st4.clone().and_then(|x| x.SetIsPasswordAutosaveEnabled(s.password_autosave)))));
                    out.push(("general_autofill", r(st4.and_then(|x| x.SetIsGeneralAutofillEnabled(s.general_autofill)))));
                    out.push(("pinch_zoom", r(st.cast::<ICoreWebView2Settings5>().and_then(|x| x.SetIsPinchZoomEnabled(s.pinch_zoom)))));
                    out.push((
                        "swipe_navigation",
                        r(st.cast::<ICoreWebView2Settings6>().and_then(|x| x.SetIsSwipeNavigationEnabled(s.swipe_navigation))),
                    ));
                    out.push((
                        "smartscreen",
                        r(st.cast::<ICoreWebView2Settings8>().and_then(|x| x.SetIsReputationCheckingRequired(s.smartscreen))),
                    ));
                }
                Err(e) => out.push(("settings", Err(e.message().to_string()))),
            }
            let profile = self.core.cast::<ICoreWebView2_13>().and_then(|c| c.Profile());
            let scheme = match s.color_scheme {
                ColorScheme::Auto => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
                ColorScheme::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                ColorScheme::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            };
            out.push(("color_scheme", r(profile.clone().and_then(|p| p.SetPreferredColorScheme(scheme)))));
            let level = match s.tracking_prevention {
                TrackingPrevention::None => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
                TrackingPrevention::Basic => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
                TrackingPrevention::Balanced => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
                TrackingPrevention::Strict => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
            };
            out.push((
                "tracking_prevention",
                r(profile.and_then(|p| p.cast::<ICoreWebView2Profile3>()).and_then(|p| p.SetPreferredTrackingPreventionLevel(level))),
            ));
            out.push(("muted", r(self.core.cast::<ICoreWebView2_8>().and_then(|c| c.SetIsMuted(s.muted)))));
        }
        out
    }
}

impl Drop for NativeWeb {
    fn drop(&mut self) {
        self.refuse_all_pending();
        self.set_shown(false);
        for path in self.shared.placeholders.borrow_mut().drain(..) {
            remove_placeholder(&path);
        }
    }
}

// ------------------------------------------------------------------ helpers

/// Delete a download's placeholder if WebView2 never wrote to it.
fn remove_placeholder(path: &Path) {
    if std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == 0) {
        let _ = std::fs::remove_file(path);
    }
}

/// Reserve a new file in `dir` and point the download at it. The empty
/// placeholder goes again if the download is interrupted, or, for a download
/// WebView2 never finishes or reports (seen with a connection that broke
/// off), when the view is dropped.
fn save_download(
    args: &ICoreWebView2DownloadStartingEventArgs,
    op: &ICoreWebView2DownloadOperation,
    dir: &Path,
    suggested: &str,
    shared: &Rc<Shared>,
) -> Result<PathBuf, String> {
    let target = policy::reserve_download_target(dir, suggested).map_err(|e| e.to_string())?;
    if let Err(e) = allow_download(args, &target) {
        remove_placeholder(&target);
        return Err(e.message().to_string());
    }
    shared.placeholders.borrow_mut().push(target.clone());
    let (placeholder, shared) = (target.clone(), shared.clone());
    let mut token = 0i64;
    // SAFETY: registration on the live download operation.
    let _ = unsafe {
        op.add_StateChanged(
            &StateChangedEventHandler::create(Box::new(move |op, _| {
                if let Some(op) = op {
                    let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                    op.State(&mut state)?;
                    if state != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                        shared.placeholders.borrow_mut().retain(|p| *p != placeholder);
                    }
                    if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                        remove_placeholder(&placeholder);
                    }
                }
                Ok(())
            })),
            &mut token,
        )
    };
    Ok(target)
}

fn allow_download(args: &ICoreWebView2DownloadStartingEventArgs, target: &Path) -> windows::core::Result<()> {
    // SAFETY: setters on the event's own arguments.
    unsafe {
        args.SetCancel(false)?;
        args.SetResultFilePath(&HSTRING::from(target.as_os_str()))?;
        // No WebView2 download bubble; the host shows downloads its own way.
        args.SetHandled(true)
    }
}

fn key_input(args: &ICoreWebView2AcceleratorKeyPressedEventArgs) -> windows::core::Result<KeyInput> {
    // SAFETY: getters on the event's arguments; GetKeyState reads this
    // thread's input state, which WebView2 shares through its child window.
    unsafe {
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
        args.KeyEventKind(&mut kind)?;
        let mut vk = 0u32;
        args.VirtualKey(&mut vk)?;
        let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
        args.PhysicalKeyStatus(&mut status)?;
        let phase = if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
            KeyPhase::Down
        } else {
            KeyPhase::Up
        };
        let held = |k: u16| GetKeyState(i32::from(k)) < 0;
        Ok(KeyInput {
            vk,
            phase,
            repeat: phase == KeyPhase::Down && status.WasKeyDown.as_bool(),
            ctrl: held(VK_CONTROL.0),
            alt: status.IsMenuKeyDown.as_bool() || held(VK_MENU.0),
            shift: held(VK_SHIFT.0),
            win: held(VK_LWIN.0) || held(VK_RWIN.0),
        })
    }
}

fn permission_kind(k: COREWEBVIEW2_PERMISSION_KIND) -> PermissionKind {
    match k {
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => PermissionKind::Microphone,
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => PermissionKind::Camera,
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => PermissionKind::Geolocation,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => PermissionKind::Notifications,
        COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => PermissionKind::OtherSensors,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => PermissionKind::ClipboardRead,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => PermissionKind::MultipleDownloads,
        COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => PermissionKind::FileReadWrite,
        COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => PermissionKind::Autoplay,
        COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => PermissionKind::LocalFonts,
        COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => PermissionKind::MidiSysex,
        COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => PermissionKind::WindowManagement,
        _ => PermissionKind::Unknown,
    }
}

fn read_stream(stream: &IStream) -> Result<Vec<u8>, String> {
    // SAFETY: the stream is HGLOBAL backed (CreateStreamOnHGlobal); locked
    // only while copying.
    unsafe {
        let hg: HGLOBAL = GetHGlobalFromStream(stream).map_err(|e| e.message().to_string())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out").join("test-tmp").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn every_spelling_of_a_folder_has_one_key() {
        let root = scratch("identity");
        let folder = root.join("Prof");
        let key = prepare_data_dir(&folder).expect("create the folder");
        assert!(key.starts_with("id:"), "{key}");
        let text = folder.display().to_string();
        let spellings = [
            format!(r"\\?\{text}"),
            format!("{text}."),
            format!("{text} "),
            format!("{text}\\"),
            text.to_uppercase(),
            text.replace('\\', "/"),
            format!("{}\\x\\..\\Prof", root.display()),
        ];
        for spelling in &spellings {
            assert_eq!(lookup_key(Path::new(spelling)), key, "{spelling}");
        }
        assert_ne!(lookup_key(&root), key);
        // The admin share is a different path to the same folder; only when
        // this machine lets us open it.
        if let Some(rest) = text.strip_prefix("C:\\") {
            let unc = PathBuf::from(format!(r"\\localhost\C$\{rest}"));
            if unc.is_dir() {
                assert_eq!(lookup_key(&unc), key, "{}", unc.display());
            } else {
                eprintln!("skipped: {} is not reachable here", unc.display());
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_is_not_a_data_folder() {
        let root = scratch("not-a-folder");
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("file");
        std::fs::write(&file, b"x").unwrap();
        assert!(prepare_data_dir(&file).is_err());
        assert!(prepare_data_dir(&file.join("below")).is_err());
        // A missing folder is made.
        let fresh = root.join("a").join("b");
        assert!(prepare_data_dir(&fresh).is_ok() && fresh.is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }
}
