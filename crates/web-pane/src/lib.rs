//! An embedded browser pane for GPUI.
//!
//! Windows only for now (WebView2 through lb-wry). The pure rules (address
//! parsing, navigation policy, profiles, visibility, shortcuts, settings,
//! clips, extracts, overlays) have no platform code and carry the tests.
//!
//! Host checklist:
//! 1. Call [`init`] once.
//! 2. Make one [`WebLayer`] per window and render [`WebLayer::tracker`] in the
//!    window root, so web views that a frame does not paint get hidden.
//! 3. Create a [`BrowserView`] per pane with a [`Profile`] whose data folder
//!    the host chooses, and subscribe to [`BrowserEvent`].
//! 4. Route every native overlay that can overlap a page (menus, dialogs, the
//!    command palette) through [`WebLayer::begin_overlay`] / `end_overlay`.
//!
//! Do not put a browser view inside a cached GPUI view (`AnyView::cached`):
//! a cached frame does not paint it, and the layer would hide it.
//!
//! On X, every post gets a Clip button inside the page ([`post_clip`]); a
//! press arrives as [`BrowserEvent::PostPressed`] and is answered with
//! [`BrowserView::answer_post`]. The host turns it on per view, with the
//! posts' engagement score and the hiding of promoted posts
//! ([`BrowserOptions::post_page`]).
//!
//! A view can also be locked to one local folder ([`BrowserOptions::local`])
//! to preview the user's video, audio, images and PDFs; see [`local`].
//!
//! A profile can run the user's own unpacked extensions
//! ([`Profile::extensions`], [`set_profile_extensions`]); see [`extension`].

pub mod address;
pub mod clip;
pub mod extension;
pub mod extract;
pub mod keys;
pub mod lifecycle;
pub mod local;
pub mod overlay;
pub mod policy;
pub mod post_clip;
pub mod profile;
pub mod settings;

#[cfg(windows)]
mod element;
#[cfg(windows)]
mod ext_native;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod layer;
#[cfg(windows)]
mod native;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod view;

pub use address::{AddressAction, parse_address};
pub use clip::Clip;
pub use extension::{ExtensionError, ExtensionInfo, ExtensionManifest, ExtensionReport, WantedExtension};
pub use extract::{ExtractKind, Extracted};
pub use keys::Shortcut;
pub use local::{LocalFolder, LocalFolderError, LocalRefusal, MediaKind};
pub use overlay::{OverlayKind, OverlayToken};
pub use policy::{
    DownloadDecision, DownloadRequest, NewWindowAction, PermissionKind, PermissionPolicy, PermissionRequest, Refusal,
    Security,
};
pub use post_clip::{PostPage, PostPress, PressOutcome};
pub use profile::{Profile, ProfileError, Proxy, ProxyKind};
pub use settings::{BrowserSettings, ColorScheme, DownloadBehavior, TrackingPrevention};

#[cfg(windows)]
pub use layer::WebLayer;
#[cfg(windows)]
pub use native::{ClearData, DownloadOutcome};
#[cfg(windows)]
pub use registry::{
    ExtensionChange, check_profile, extension_report, is_profile_open, profile_runs_extensions, profile_views,
    release_profile, set_profile_extensions,
};
#[cfg(windows)]
pub use view::{
    BrowserEvent, BrowserOptions, BrowserView, CancelPick, ClipPage, FocusAddress, GoBack, GoForward, KEY_CONTEXT, Reload,
    ReservedShortcut, StopLoading, ViewState, init,
};

/// The installed WebView2 runtime version, if any.
#[cfg(windows)]
pub fn runtime_version() -> Result<String, String> {
    wry::webview_version().map_err(|e| e.to_string())
}
