//! An embedded browser pane for GPUI.
//!
//! Windows only for now (WebView2 through lb-wry). The pure rules (address
//! parsing, navigation policy, profiles, visibility, shortcuts, settings,
//! clips, overlays) have no platform code and carry the tests.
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
//! A view can also be locked to one local folder ([`BrowserOptions::local`])
//! to preview the user's video, audio, images and PDFs; see [`local`].
//!
//! A profile can run browser extensions ([`Profile::extensions`], off by
//! default); see [`extension`]. Never for a locked view's profile.

pub mod address;
pub mod clip;
pub mod extension;
pub mod keys;
pub mod lifecycle;
pub mod local;
pub mod overlay;
pub mod policy;
pub mod profile;
pub mod settings;

#[cfg(windows)]
mod element;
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
pub use extension::{
    ExtensionError, ExtensionInfo, ExtensionManifest, ExtensionWarning, InstalledExtension, UnpackError, UnpackLimits,
    read_manifest, unpack_archive,
};
pub use keys::Shortcut;
pub use local::{LocalFolder, LocalFolderError, LocalRefusal, MediaKind};
pub use overlay::{OverlayKind, OverlayToken};
pub use policy::{
    DownloadDecision, DownloadRequest, NewWindowAction, PermissionKind, PermissionPolicy, PermissionRequest, Refusal,
    Security,
};
pub use profile::{Profile, ProfileError, Proxy, ProxyKind, check_locked_profile};
pub use settings::{BrowserSettings, ColorScheme, DownloadBehavior, TrackingPrevention};

#[cfg(windows)]
pub use layer::WebLayer;
#[cfg(windows)]
pub use native::{ClearData, DownloadOutcome};
#[cfg(windows)]
pub use registry::{check_profile, is_profile_open, profile_views, release_profile};
#[cfg(windows)]
pub use view::{
    BrowserEvent, BrowserOptions, BrowserView, ClipPage, FocusAddress, GoBack, GoForward, KEY_CONTEXT, Reload,
    ReservedShortcut, StopLoading, ViewState, init,
};

/// The installed WebView2 runtime version, if any.
#[cfg(windows)]
pub fn runtime_version() -> Result<String, String> {
    wry::webview_version().map_err(|e| e.to_string())
}
