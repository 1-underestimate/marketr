//! Browser settings the host persists (JSON through serde). Every field has a
//! default, so an older or partial file still loads.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::address::validate_search_template;
use crate::policy::{PermissionKind, PermissionPolicy};

pub const MIN_ZOOM: f64 = 0.25;
pub const MAX_ZOOM: f64 = 5.0;

/// Tracking prevention level (WebView2 profile setting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackingPrevention {
    None,
    Basic,
    #[default]
    Balanced,
    Strict,
}

/// The colour scheme pages see in `prefers-color-scheme`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColorScheme {
    #[default]
    Auto,
    Light,
    Dark,
}

/// What happens when a page starts a download.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadBehavior {
    /// Refuse every download and report it (the default: nothing is saved
    /// silently).
    #[default]
    Refuse,
    /// Ask the host for each download; no answer in time means refuse.
    Ask,
    /// Save into this folder (absolute) without asking, under a name that
    /// does not exist yet. Only downloads the user or the host started, and
    /// no runnable file types; the rest is asked like [`Self::Ask`].
    SaveInto(PathBuf),
}

/// Settings for browser views. Profile-level choices that WebView2 fixes when
/// the browser process starts (proxy, language) live on [`crate::Profile`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    /// Page zoom for sites without their own (1.0 = 100%).
    pub default_zoom: f64,
    /// Zoom per site, keyed by host (see [`site_key`]).
    pub site_zoom: BTreeMap<String, f64>,
    /// Remember Ctrl+wheel / Ctrl+plus zoom per site.
    pub remember_site_zoom: bool,
    /// Ctrl+wheel and Ctrl+plus/minus zoom inside the page.
    pub zoom_keys: bool,
    pub pinch_zoom: bool,
    /// Offer to save passwords (WebView2's own store, per profile).
    pub password_autosave: bool,
    /// Autofill of addresses and other form fields.
    pub general_autofill: bool,
    pub devtools: bool,
    /// The link preview at the bottom left when hovering a link.
    pub status_bar: bool,
    /// The page's right-click menu.
    pub context_menus: bool,
    /// Back/forward with a two-finger swipe.
    pub swipe_navigation: bool,
    /// SmartScreen reputation checks (sends visited URLs to Microsoft).
    pub smartscreen: bool,
    pub tracking_prevention: TrackingPrevention,
    pub color_scheme: ColorScheme,
    /// Block pop-ups a page opens without a click.
    pub block_popups: bool,
    pub downloads: DownloadBehavior,
    /// Default answer per permission; kinds not listed are denied.
    pub permissions: BTreeMap<PermissionKind, PermissionPolicy>,
    /// Search URL with `{query}`.
    pub search_template: String,
    pub home_page: String,
    /// Mute all audio in the view.
    pub muted: bool,
    /// Suspend a view that has been hidden this long (seconds; 0 = never).
    pub suspend_after_secs: u64,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            default_zoom: 1.0,
            site_zoom: BTreeMap::new(),
            remember_site_zoom: true,
            zoom_keys: true,
            pinch_zoom: true,
            password_autosave: false,
            general_autofill: true,
            devtools: false,
            status_bar: true,
            context_menus: true,
            swipe_navigation: true,
            smartscreen: true,
            tracking_prevention: TrackingPrevention::Balanced,
            color_scheme: ColorScheme::Auto,
            block_popups: true,
            downloads: DownloadBehavior::Refuse,
            permissions: BTreeMap::new(),
            search_template: "https://www.google.com/search?q={query}".into(),
            home_page: "https://www.wikipedia.org/".into(),
            muted: false,
            suspend_after_secs: 300,
        }
    }
}

impl BrowserSettings {
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<Self>(text).map(Self::sanitized)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Clamp numbers and drop values that would break the view.
    pub fn sanitized(mut self) -> Self {
        let defaults = Self::default();
        self.default_zoom = clamp_zoom(self.default_zoom);
        self.site_zoom = std::mem::take(&mut self.site_zoom)
            .into_iter()
            .filter(|(k, _)| !k.is_empty())
            .map(|(k, v)| (k.to_ascii_lowercase(), clamp_zoom(v)))
            .collect();
        if validate_search_template(&self.search_template).is_err() {
            self.search_template = defaults.search_template;
        }
        if crate::policy::check_navigation(&self.home_page).is_err() {
            self.home_page = defaults.home_page;
        }
        // A relative folder would depend on the process's working directory.
        if matches!(&self.downloads, DownloadBehavior::SaveInto(dir) if !dir.is_absolute()) {
            self.downloads = defaults.downloads;
        }
        self
    }

    /// The zoom to use for `url`.
    pub fn zoom_for(&self, url: &str) -> f64 {
        site_key(url)
            .and_then(|k| self.site_zoom.get(&k).copied())
            .unwrap_or(self.default_zoom)
    }

    /// Record a zoom the user chose on a page. Returns whether anything changed.
    pub fn remember_zoom(&mut self, url: &str, zoom: f64) -> bool {
        if !self.remember_site_zoom {
            return false;
        }
        let Some(key) = site_key(url) else { return false };
        let zoom = clamp_zoom(zoom);
        if (zoom - self.default_zoom).abs() < 0.001 {
            return self.site_zoom.remove(&key).is_some();
        }
        let old = self.site_zoom.insert(key, zoom);
        old.is_none_or(|o| (o - zoom).abs() >= 0.001)
    }

    pub fn permission(&self, kind: PermissionKind) -> PermissionPolicy {
        self.permissions.get(&kind).copied().unwrap_or(PermissionPolicy::Deny)
    }
}

pub fn clamp_zoom(z: f64) -> f64 {
    if z.is_finite() { z.clamp(MIN_ZOOM, MAX_ZOOM) } else { 1.0 }
}

/// The per-site zoom key: the host without a leading "www.".
pub fn site_key(url: &str) -> Option<String> {
    let u = Url::parse(url).ok()?;
    if !crate::policy::is_web_scheme(u.scheme()) {
        return None;
    }
    let host = u.host_str()?.to_ascii_lowercase();
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_json() {
        let mut s = BrowserSettings { default_zoom: 1.25, devtools: true, ..Default::default() };
        s.site_zoom.insert("example.com".into(), 1.5);
        s.permissions.insert(PermissionKind::Camera, PermissionPolicy::Ask);
        s.downloads = DownloadBehavior::SaveInto(PathBuf::from("C:/Downloads"));
        s.color_scheme = ColorScheme::Dark;
        let back = BrowserSettings::from_json(&s.to_json()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn partial_and_bad_files_still_load() {
        let s = BrowserSettings::from_json(r#"{ "devtools": true }"#).unwrap();
        assert!(s.devtools);
        assert_eq!(s.default_zoom, 1.0);
        assert!(s.block_popups);
        let bad = BrowserSettings::from_json(
            r#"{ "default_zoom": 99, "search_template": "javascript:{query}", "home_page": "file:///c:/" ,
                 "site_zoom": { "Example.COM": 0.01 } }"#,
        )
        .unwrap();
        assert_eq!(bad.default_zoom, MAX_ZOOM);
        assert_eq!(bad.search_template, BrowserSettings::default().search_template);
        assert_eq!(bad.home_page, BrowserSettings::default().home_page);
        assert_eq!(bad.site_zoom.get("example.com"), Some(&MIN_ZOOM));
        assert!(BrowserSettings::from_json("not json").is_err());
    }

    #[test]
    fn download_folders_must_be_absolute() {
        for relative in ["downloads", "", "..\\x", "\\no-drive"] {
            let s = BrowserSettings { downloads: DownloadBehavior::SaveInto(PathBuf::from(relative)), ..Default::default() };
            assert_eq!(s.sanitized().downloads, DownloadBehavior::Refuse, "{relative:?}");
        }
        let json = r#"{ "downloads": { "SaveInto": "relative/dir" } }"#;
        assert_eq!(BrowserSettings::from_json(json).unwrap().downloads, DownloadBehavior::Refuse);
        let abs = if cfg!(windows) { "C:\\Users\\me\\Downloads" } else { "/home/me/Downloads" };
        let s = BrowserSettings { downloads: DownloadBehavior::SaveInto(PathBuf::from(abs)), ..Default::default() };
        assert_eq!(s.sanitized().downloads, DownloadBehavior::SaveInto(PathBuf::from(abs)));
    }

    #[test]
    fn per_site_zoom() {
        let mut s = BrowserSettings::default();
        assert_eq!(s.zoom_for("https://www.example.com/a"), 1.0);
        assert!(s.remember_zoom("https://www.example.com/a", 1.5));
        assert!(!s.remember_zoom("https://example.com/b", 1.5));
        assert_eq!(s.zoom_for("https://example.com/other"), 1.5);
        assert_eq!(s.zoom_for("https://news.example.com/"), 1.0);
        // Back to the default removes the entry.
        assert!(s.remember_zoom("https://example.com/", 1.0));
        assert!(s.site_zoom.is_empty());
        assert!(!s.remember_zoom("about:blank", 2.0));
        s.remember_site_zoom = false;
        assert!(!s.remember_zoom("https://example.com/", 2.0));
    }

    #[test]
    fn permissions_default_to_deny() {
        let mut s = BrowserSettings::default();
        assert_eq!(s.permission(PermissionKind::Microphone), PermissionPolicy::Deny);
        s.permissions.insert(PermissionKind::Notifications, PermissionPolicy::Ask);
        assert_eq!(s.permission(PermissionKind::Notifications), PermissionPolicy::Ask);
    }

    #[test]
    fn site_keys() {
        assert_eq!(site_key("https://www.YouTube.com/watch"), Some("youtube.com".into()));
        assert_eq!(site_key("http://localhost:3000/"), Some("localhost".into()));
        assert_eq!(site_key("file:///c:/x"), None);
        assert_eq!(site_key("garbage"), None);
    }
}
