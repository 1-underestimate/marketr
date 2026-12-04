//! The user's own browser extensions: the pure rules.
//!
//! WebView2 loads an extension from an unpacked folder that stays where it
//! is: the profile remembers the path and reads the files from there. Only
//! a profile whose browser started with extensions on ([`crate::Profile`]'s
//! `extensions`) can load one, and that is fixed until the browser restarts.
//! This module reads and checks a folder's `manifest.json` before WebView2
//! is asked, names WebView2's refusals in plain words, builds the address of
//! an extension's own pages (its popup has no toolbar button here, so it is
//! opened as a page) and decides which views may show them. Nothing here
//! touches a WebView2 object; the native side is `native.rs` and
//! `registry.rs`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use url::Url;

use crate::policy::{self, Refusal};
use crate::profile::dir_key;

/// The scheme of extension pages in WebView2 (as in Chromium).
pub const EXTENSION_SCHEME: &str = "chrome-extension";

/// Manifest files larger than this are refused (real ones are a few KB).
const MAX_MANIFEST_BYTES: u64 = 1 << 20;
const MAX_MESSAGES_BYTES: u64 = 4 << 20;
/// A name or version longer than this is cut for the list.
const MAX_SHOWN_CHARS: usize = 80;

/// Extensions WebView2 puts in every profile that runs extensions (the
/// clipboard helper and the PDF viewer, seen in WebView2 158). They are the
/// runtime's: never switched off or removed from here, never listed.
pub const BUILTIN_IDS: &[&str] = &["dgiklkfkllikcanfonkcabmbdfmgleag", "mhjfbmdgcfjbbpaeojofohoefgiehjai"];

pub fn is_builtin(id: &str) -> bool {
    BUILTIN_IDS.contains(&id)
}

/// Why a folder is not running as an extension, in words for the list.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ExtensionError {
    #[error("The folder is not a full path.")]
    RelativeFolder,
    #[error("The folder is missing.")]
    Missing,
    #[error("This is a file, not a folder.")]
    NotAFolder,
    #[error("The folder cannot be read: {0}")]
    Unreadable(String),
    #[error("The folder has no manifest.json.")]
    NoManifest,
    #[error("manifest.json cannot be used: {0}")]
    BadManifest(String),
    /// Only Manifest V2 and V3 exist.
    #[error("Manifest version {0} is not one the browser runs (2 or 3).")]
    UnsupportedManifestVersion(u64),
    /// A top-level file or folder starts with `_` (only `_locales` and
    /// `_metadata` may). WebView2 answers E_ACCESSDENIED.
    #[error("The folder holds \"{0}\"; the browser refuses names that start with \"_\".")]
    ReservedName(String),
    /// The manifest's `minimum_chrome_version` is newer than the runtime.
    #[error("It needs browser version {needs} or newer; this machine's WebView2 is version {have}.")]
    RuntimeTooOld { needs: u32, have: u32 },
    /// The runtime has no extension calls at all (older than about 118).
    #[error("This machine's WebView2 is too old to run extensions. Updating Microsoft Edge WebView2 Runtime fixes it.")]
    NoExtensionSupport,
    /// The profile's browser started with extensions off.
    #[error("Extensions are off in the app's browser until the app restarts.")]
    NotEnabled,
    /// WebView2 refused; its code and message.
    #[error("WebView2 refused it (0x{code:08X}): {message}")]
    Platform { code: u32, message: String },
    /// A WebView2 call did not answer in time, or its answer was lost.
    #[error("The browser did not answer.")]
    NoAnswer,
    /// The profile still has it the other way after switching it (on is
    /// `true`).
    #[error("The browser did not switch it {}.", if *.0 { "on" } else { "off" })]
    NotSwitched(bool),
}

/// HRESULTs WebView2 documents for AddBrowserExtension and the profile calls.
pub mod hresult {
    /// HRESULT_FROM_WIN32(ERROR_NOT_SUPPORTED): extensions are off.
    pub const NOT_SUPPORTED: u32 = 0x8007_0032;
    /// HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND): no or invalid manifest.
    pub const FILE_NOT_FOUND: u32 = 0x8007_0002;
    pub const ACCESS_DENIED: u32 = 0x8007_0005;
}

/// The typed error for a WebView2 HRESULT of an extension call. `folder`
/// is the folder being added, when there is one.
pub fn error_of_hresult(code: u32, message: &str, folder: Option<&Path>) -> ExtensionError {
    match code {
        hresult::NOT_SUPPORTED => ExtensionError::NotEnabled,
        hresult::FILE_NOT_FOUND if folder.is_some() => {
            ExtensionError::BadManifest("WebView2 found no manifest it could use".into())
        }
        hresult::ACCESS_DENIED if folder.is_some() => {
            ExtensionError::ReservedName(folder.and_then(reserved_entry).unwrap_or_else(|| "_".to_string()))
        }
        _ => ExtensionError::Platform { code, message: message.trim().to_string() },
    }
}

/// The parts of `manifest.json` the list shows or the app needs.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ExtensionManifest {
    pub manifest_version: u64,
    /// `__MSG_..__` names resolved with `_locales/<default_locale>`; control
    /// characters dropped, cut at 80 characters.
    pub name: String,
    pub version: String,
    /// The toolbar button's page (`action.default_popup`; MV2's
    /// `browser_action` / `page_action`), relative to the folder.
    pub popup: Option<String>,
    /// The settings page (`options_ui.page` or `options_page`).
    pub options: Option<String>,
    /// `minimum_chrome_version`, its first number.
    pub minimum_browser: Option<u32>,
}

impl ExtensionManifest {
    /// Refuses a manifest that asks for a newer browser than the runtime
    /// (`runtime`: its version string, `None` when unknown).
    pub fn check_runtime(&self, runtime: Option<&str>) -> Result<(), ExtensionError> {
        match (self.minimum_browser, runtime.and_then(runtime_major)) {
            (Some(needs), Some(have)) if needs > have => Err(ExtensionError::RuntimeTooOld { needs, have }),
            _ => Ok(()),
        }
    }
}

/// The major number of a WebView2 runtime version (`131.0.2903.70` is 131).
pub fn runtime_major(version: &str) -> Option<u32> {
    let digits: String = version.trim().chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Reads and checks an unpacked extension folder. Refuses what WebView2
/// would refuse or report only as "unspecified error": a missing folder, a
/// file, no manifest, broken JSON, no name or version, a version Chromium
/// does not accept, a manifest version other than 2 or 3, a top-level name
/// starting with `_` other than `_locales` and `_metadata`. Touches the
/// disk: call it off the UI thread.
pub fn read_manifest(folder: &Path) -> Result<ExtensionManifest, ExtensionError> {
    if !folder.is_absolute() {
        return Err(ExtensionError::RelativeFolder);
    }
    match fs::metadata(folder) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => return Err(ExtensionError::NotAFolder),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(ExtensionError::Missing),
        Err(e) => return Err(ExtensionError::Unreadable(e.to_string())),
    }
    if let Some(name) = reserved_entry(folder) {
        return Err(ExtensionError::ReservedName(name));
    }
    let text = read_limited(&folder.join("manifest.json"), MAX_MANIFEST_BYTES).map_err(|e| match e {
        ReadError::Missing => ExtensionError::NoManifest,
        ReadError::TooBig => ExtensionError::BadManifest("it is larger than 1 MB".into()),
        ReadError::Other(m) => ExtensionError::BadManifest(m),
    })?;
    let messages = |locale: &str| -> Option<Value> {
        let dir = folder.join("_locales");
        [locale.to_string(), locale.replace('-', "_")]
            .iter()
            .find_map(|l| read_limited(&dir.join(l).join("messages.json"), MAX_MESSAGES_BYTES).ok())
            .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
    };
    parse_manifest(&text, messages)
}

/// A top-level entry the browser reserves: a name starting with `_` other
/// than `_locales` and `_metadata`.
fn reserved_entry(folder: &Path) -> Option<String> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .find(|n| n.starts_with('_') && n != "_locales" && n != "_metadata")
}

enum ReadError {
    Missing,
    TooBig,
    Other(String),
}

fn read_limited(path: &Path, max: u64) -> Result<String, ReadError> {
    let meta = fs::metadata(path).map_err(|_| ReadError::Missing)?;
    if !meta.is_file() {
        return Err(ReadError::Missing);
    }
    if meta.len() > max {
        return Err(ReadError::TooBig);
    }
    let bytes = fs::read(path).map_err(|e| ReadError::Other(e.to_string()))?;
    String::from_utf8(bytes).map_err(|_| ReadError::Other("it is not UTF-8 text".into()))
}

/// Parses manifest text. `messages(locale)` gives that locale's
/// `messages.json`, for `__MSG_name__` names.
pub fn parse_manifest(text: &str, messages: impl Fn(&str) -> Option<Value>) -> Result<ExtensionManifest, ExtensionError> {
    let bad = |m: &str| ExtensionError::BadManifest(m.to_string());
    // Chromium accepts a byte order mark.
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| ExtensionError::BadManifest(format!("it is not valid JSON ({e})")))?;
    let obj = v.as_object().ok_or_else(|| bad("it is not a JSON object"))?;
    let str_of = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
    let manifest_version = obj.get("manifest_version").and_then(Value::as_u64).ok_or_else(|| bad("it has no manifest_version"))?;
    if !(2..=3).contains(&manifest_version) {
        return Err(ExtensionError::UnsupportedManifestVersion(manifest_version));
    }
    let version = str_of("version").ok_or_else(|| bad("it has no version"))?;
    if !valid_version(&version) {
        return Err(ExtensionError::BadManifest(format!(
            "its version {:?} is not one to four numbers",
            shown(&version)
        )));
    }
    let locale_messages = str_of("default_locale").and_then(|l| messages(&l));
    let localize = |s: String| -> String {
        let Some(key) = s.strip_prefix("__MSG_").and_then(|r| r.strip_suffix("__")) else { return s };
        locale_messages
            .as_ref()
            .and_then(Value::as_object)
            .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
            .and_then(|(_, v)| v.get("message").and_then(Value::as_str))
            .map(str::to_string)
            .unwrap_or(s)
    };
    let name = str_of("name").map(localize).map(|n| shown(&n)).filter(|n| !n.is_empty()).ok_or_else(|| bad("it has no name"))?;
    // A page that is not a plain path inside the folder is not offered.
    let page_at = |section: &str, key: &str| {
        obj.get(section).and_then(|s| s.get(key)).and_then(Value::as_str).map(str::to_string).filter(|s| plain_page(s))
    };
    let popup = page_at("action", "default_popup")
        .or_else(|| page_at("browser_action", "default_popup"))
        .or_else(|| page_at("page_action", "default_popup"));
    let options = page_at("options_ui", "page").or_else(|| str_of("options_page").filter(|s| plain_page(s)));
    let minimum_browser = str_of("minimum_chrome_version").as_deref().and_then(runtime_major);
    Ok(ExtensionManifest { manifest_version, name, version, popup, options, minimum_browser })
}

/// Text from a manifest as the list shows it: control characters and line
/// breaks become spaces, runs of spaces one, direction overrides go (they
/// would turn the rest of the row around), cut at 80 characters.
pub fn shown(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in text.chars() {
        if matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            continue;
        }
        if c.is_control() || c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    if out.chars().count() > MAX_SHOWN_CHARS {
        out = out.chars().take(MAX_SHOWN_CHARS - 1).collect::<String>() + "…";
    }
    out
}

/// Chromium's extension version: one to four dot-separated integers of at
/// most 65535, without leading zeros or signs.
pub fn valid_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    (1..=4).contains(&parts.len())
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 5
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
                && p.parse::<u32>().is_ok_and(|n| n <= 65535)
        })
}

/// An extension id: 32 lowercase letters `a` to `p`.
pub fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// Whether a page path from a manifest is a plain relative path: letters,
/// digits, `-`, `_`, `.`, `~` and `/` between names; no `.` or `..` names,
/// no empty names, no query or fragment, no scheme.
pub fn plain_page(page: &str) -> bool {
    let path = page.strip_prefix('/').unwrap_or(page);
    !path.is_empty()
        && path.len() <= 512
        && path.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/'))
        && path.split('/').all(|n| !n.is_empty() && n != "." && n != "..")
}

/// The address of a page inside an extension, from a path in its manifest
/// (`popup.html`, `/ui/options.html`); `None` unless it is a
/// [`plain_page`].
pub fn extension_page_url(id: &str, page: &str) -> Option<String> {
    if !valid_id(id) || !plain_page(page) {
        return None;
    }
    let path = page.strip_prefix('/').unwrap_or(page);
    Some(format!("{EXTENSION_SCHEME}://{id}/{path}"))
}

/// The extension id of a `chrome-extension://<id>/...` address in canonical
/// form (no user, password or port).
pub fn extension_of_url(url: &str) -> Option<String> {
    let u = Url::parse(url).ok()?;
    if u.scheme() != EXTENSION_SCHEME || !u.username().is_empty() || u.password().is_some() || u.port().is_some() {
        return None;
    }
    let host = u.host_str()?;
    valid_id(host).then(|| host.to_string())
}

/// The top-level navigation rule of a view that is not locked. `scope` is
/// the extension a view was opened for (`BrowserOptions::extension_page`):
/// its own pages open there as well as http(s). Every other view, and every
/// other extension's page, `edge://` and the rest are refused as before.
pub fn check_scoped_navigation(scope: Option<&str>, url: &str) -> Result<(), Refusal> {
    if let Some(scope) = scope
        && extension_of_url(url).is_some_and(|id| id == scope)
    {
        return Ok(());
    }
    policy::check_navigation(url)
}

// ------------------------------------------------------------------ the set

/// A folder the host wants loaded into a profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WantedExtension {
    pub folder: PathBuf,
    /// Switched on; a switched-off folder stays known to the profile (so it
    /// keeps its own settings) but does not run.
    pub enabled: bool,
}

/// What WebView2 reports for an extension in a profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionInfo {
    /// The id its pages and `chrome.runtime.id` see.
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

/// What became of one wanted folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedExtension {
    pub folder: PathBuf,
    pub result: Result<ExtensionInfo, ExtensionError>,
}

/// What the profile's browser did with the wanted folders. `error` is set
/// when nothing could be done at all (no extension support).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtensionReport {
    pub folders: Vec<LoadedExtension>,
    pub error: Option<ExtensionError>,
}

impl ExtensionReport {
    /// What became of `folder` (any spelling of it), if it was wanted.
    pub fn of(&self, folder: &Path) -> Option<&Result<ExtensionInfo, ExtensionError>> {
        let key = dir_key(folder);
        self.folders.iter().find(|l| dir_key(&l.folder) == key).map(|l| &l.result)
    }

    /// The ids of the folders that loaded.
    pub fn ids(&self) -> HashSet<String> {
        self.folders.iter().filter_map(|l| l.result.as_ref().ok()).map(|i| i.id.clone()).collect()
    }
}

/// What a change to the wanted set asks of a profile whose browser already
/// runs extensions, from what the last report says is loaded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LivePlan {
    /// Folders to add (new, or not loaded before); added switched on.
    pub add: Vec<PathBuf>,
    /// Loaded extensions to switch on or off: (folder, id, on).
    pub switch: Vec<(PathBuf, String, bool)>,
    /// Loaded extensions no longer wanted: (folder, id).
    pub remove: Vec<(PathBuf, String)>,
    /// Folders wanted switched off that never loaded: nothing to do, they
    /// stay as they are in the report.
    pub keep: Vec<PathBuf>,
}

/// Plans a live change. A switched-off folder that is not loaded is not
/// added; a loaded one is switched; one that is gone from `wanted` is
/// removed from the profile (its folder stays on disk).
pub fn plan_live(wanted: &[WantedExtension], before: &ExtensionReport) -> LivePlan {
    let mut plan = LivePlan::default();
    let wanted_keys: HashSet<String> = wanted.iter().map(|w| dir_key(&w.folder)).collect();
    for w in wanted {
        match before.of(&w.folder) {
            Some(Ok(info)) if info.enabled != w.enabled => {
                plan.switch.push((w.folder.clone(), info.id.clone(), w.enabled));
            }
            Some(Ok(_)) => plan.keep.push(w.folder.clone()),
            _ if w.enabled => plan.add.push(w.folder.clone()),
            _ => plan.keep.push(w.folder.clone()),
        }
    }
    for loaded in &before.folders {
        if let Ok(info) = &loaded.result
            && !wanted_keys.contains(&dir_key(&loaded.folder))
        {
            plan.remove.push((loaded.folder.clone(), info.id.clone()));
        }
    }
    plan
}

/// The installed extensions that nothing wanted claims and that still run:
/// switched off so that only the user's current list runs (the runtime's
/// own ones are left alone).
pub fn unclaimed_running(installed: &[ExtensionInfo], claimed: &HashSet<String>) -> Vec<String> {
    installed
        .iter()
        .filter(|i| i.enabled && !is_builtin(&i.id) && !claimed.contains(&i.id))
        .map(|i| i.id.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "abcdefghijklmnopabcdefghijklmnop";
    const OTHER: &str = "ponmlkjihgfedcbaponmlkjihgfedcba";

    fn scratch(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out").join("test-tmp").join("ext").join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn no_messages(_: &str) -> Option<Value> {
        None
    }

    fn mv3(extra: &str) -> String {
        format!(r#"{{"manifest_version": 3, "name": "Test", "version": "1.2.3"{extra}}}"#)
    }

    #[test]
    fn a_manifest_is_read() {
        let m = parse_manifest(
            &mv3(r#", "action": {"default_popup": "popup.html"}, "options_ui": {"page": "ui/options.html"},
                   "minimum_chrome_version": "111.0.5563""#),
            no_messages,
        )
        .unwrap();
        assert_eq!(m.name, "Test");
        assert_eq!(m.version, "1.2.3");
        assert_eq!(m.popup.as_deref(), Some("popup.html"));
        assert_eq!(m.options.as_deref(), Some("ui/options.html"));
        assert_eq!(m.minimum_browser, Some(111));
        // Manifest V2's button and the old options key.
        let v2 = parse_manifest(
            r#"{"manifest_version": 2, "name": "Old", "version": "1", "browser_action": {"default_popup": "p.html"},
                "options_page": "o.html"}"#,
            no_messages,
        )
        .unwrap();
        assert_eq!((v2.popup.as_deref(), v2.options.as_deref()), (Some("p.html"), Some("o.html")));
        // A byte order mark is fine.
        assert!(parse_manifest(&format!("\u{feff}{}", mv3("")), no_messages).is_ok());
        // No popup and no options page.
        let bare = parse_manifest(&mv3(r#", "action": {"default_popup": ""}"#), no_messages).unwrap();
        assert_eq!((bare.popup, bare.options), (None, None));
        // A page that is not a plain path is not offered.
        let odd = parse_manifest(&mv3(r#", "action": {"default_popup": "../x.html"}, "options_page": "o.html?a=1""#), no_messages).unwrap();
        assert_eq!((odd.popup, odd.options), (None, None));
    }

    #[test]
    fn the_owners_kind_of_manifest_is_read() {
        // The shape of the owner's X Score manifest (Manifest V3, a main
        // world content script at document start, a stylesheet, storage, a
        // popup), with a Japanese description.
        let text = r#"{
          "manifest_version": 3,
          "name": "X Score - Tweet Engagement Predictor",
          "version": "1.3.1",
          "description": "ツイートのスコアを予測します",
          "permissions": ["storage"],
          "host_permissions": ["https://x.com/*"],
          "action": {"default_popup": "popup.html", "default_title": "X Score フィルター"},
          "content_scripts": [
            {"matches": ["https://x.com/*"], "js": ["network.js"], "run_at": "document_start", "world": "MAIN"},
            {"matches": ["https://x.com/*"], "js": ["content.js"], "css": ["styles.css"], "run_at": "document_start"}
          ]
        }"#;
        let m = parse_manifest(text, no_messages).unwrap();
        assert_eq!(m.name, "X Score - Tweet Engagement Predictor");
        assert_eq!(m.version, "1.3.1");
        assert_eq!(m.popup.as_deref(), Some("popup.html"));
        assert_eq!(m.minimum_browser, None);
    }

    #[test]
    fn names_with_odd_characters() {
        let odd = parse_manifest(
            &r#"{"manifest_version": 3, "name": "  Ünïcode\t名前\n\u0007 \"quoted\" <b>x</b> 🙂  ", "version": "1"}"#,
            no_messages,
        )
        .unwrap();
        assert_eq!(odd.name, "Ünïcode 名前 \"quoted\" <b>x</b> 🙂");
        assert_eq!(shown("abc\u{202e}fed"), "abcfed");
        let long = "x".repeat(300);
        let cut = parse_manifest(&format!(r#"{{"manifest_version": 3, "name": "{long}", "version": "1"}}"#), no_messages).unwrap();
        assert_eq!(cut.name.chars().count(), MAX_SHOWN_CHARS);
        assert!(cut.name.ends_with('…'));
        // Only spaces is no name.
        assert!(matches!(
            parse_manifest(r#"{"manifest_version": 3, "name": " \n ", "version": "1"}"#, no_messages),
            Err(ExtensionError::BadManifest(_))
        ));
    }

    #[test]
    fn localized_names() {
        let messages = |locale: &str| -> Option<Value> {
            (locale == "en").then(|| serde_json::json!({"appName": {"message": "Localized Name"}}))
        };
        let m = parse_manifest(
            r#"{"manifest_version": 3, "name": "__MSG_appname__", "version": "1", "default_locale": "en"}"#,
            messages,
        )
        .unwrap();
        assert_eq!(m.name, "Localized Name");
        // Without the message the key itself shows.
        let m = parse_manifest(r#"{"manifest_version": 3, "name": "__MSG_x__", "version": "1"}"#, messages).unwrap();
        assert_eq!(m.name, "__MSG_x__");
    }

    #[test]
    fn broken_manifests_are_refused() {
        for (text, what) in [
            ("not json", "JSON"),
            ("[]", "object"),
            (r#"{"name": "x", "version": "1"}"#, "manifest_version"),
            (r#"{"manifest_version": 3, "version": "1"}"#, "no name"),
            (r#"{"manifest_version": 3, "name": "x"}"#, "no version"),
            (r#"{"manifest_version": 3, "name": "x", "version": "1.02"}"#, "four numbers"),
            (r#"{"manifest_version": 3, "name": "x", "version": "1.2.3.4.5"}"#, "four numbers"),
            (r#"{"manifest_version": 3, "name": "x", "version": "70000"}"#, "four numbers"),
        ] {
            match parse_manifest(text, no_messages) {
                Err(ExtensionError::BadManifest(m)) => assert!(m.contains(what), "{text}: {m}"),
                other => panic!("{text}: {other:?}"),
            }
        }
        assert_eq!(
            parse_manifest(r#"{"manifest_version": 4, "name": "x", "version": "1"}"#, no_messages),
            Err(ExtensionError::UnsupportedManifestVersion(4))
        );
    }

    #[test]
    fn folders_are_checked() {
        assert_eq!(read_manifest(Path::new("relative/ext")), Err(ExtensionError::RelativeFolder));
        let root = scratch("folders");
        assert_eq!(read_manifest(&root.join("gone")), Err(ExtensionError::Missing));
        let file = root.join("file.txt");
        fs::write(&file, "x").unwrap();
        assert_eq!(read_manifest(&file), Err(ExtensionError::NotAFolder));

        let empty = root.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(read_manifest(&empty), Err(ExtensionError::NoManifest));

        let broken = root.join("broken");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join("manifest.json"), "{ \"manifest_version\": 3, ").unwrap();
        assert!(matches!(read_manifest(&broken), Err(ExtensionError::BadManifest(_))));
        fs::write(broken.join("manifest.json"), [0xff, 0xfe, 0x00]).unwrap();
        assert!(matches!(read_manifest(&broken), Err(ExtensionError::BadManifest(m)) if m.contains("UTF-8")));

        let good = root.join("good ext (1) 名前");
        fs::create_dir_all(good.join("_locales").join("ja")).unwrap();
        fs::write(good.join("manifest.json"), mv3(r#", "action": {"default_popup": "popup.html"}"#)).unwrap();
        // A folder named manifest.json is not a manifest.
        let odd = root.join("odd");
        fs::create_dir_all(odd.join("manifest.json")).unwrap();
        assert_eq!(read_manifest(&odd), Err(ExtensionError::NoManifest));
        let m = read_manifest(&good).unwrap();
        assert_eq!((m.name.as_str(), m.popup.as_deref()), ("Test", Some("popup.html")));

        // A reserved top-level name.
        fs::write(good.join("_helper.js"), "").unwrap();
        assert_eq!(read_manifest(&good), Err(ExtensionError::ReservedName("_helper.js".into())));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn versions_and_runtimes() {
        for ok in ["1", "1.0", "0.0.0.1", "65535.1.2.3", "1.3.1"] {
            assert!(valid_version(ok), "{ok}");
        }
        for bad in ["", "1.", ".1", "01", "1.2.3.4.5", "65536", "-1", "1a", "1 .2"] {
            assert!(!valid_version(bad), "{bad}");
        }
        assert_eq!(runtime_major("131.0.2903.70"), Some(131));
        assert_eq!(runtime_major(" 158.0.1 beta"), Some(158));
        assert_eq!(runtime_major("unknown"), None);
        let m = ExtensionManifest { minimum_browser: Some(140), ..Default::default() };
        assert_eq!(m.check_runtime(Some("131.0.1.2")), Err(ExtensionError::RuntimeTooOld { needs: 140, have: 131 }));
        assert!(m.check_runtime(Some("140.0.0.0")).is_ok());
        // Unknown either way is not a refusal.
        assert!(m.check_runtime(None).is_ok());
        assert!(ExtensionManifest::default().check_runtime(Some("100")).is_ok());
    }

    #[test]
    fn ids_and_pages() {
        assert!(valid_id(ID));
        for bad in ["", "abc", &ID.to_uppercase(), &format!("{}q", &ID[..31]), &format!("{ID}a")] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert_eq!(extension_page_url(ID, "popup.html").unwrap(), format!("chrome-extension://{ID}/popup.html"));
        assert_eq!(extension_page_url(ID, "/ui/options.html").unwrap(), format!("chrome-extension://{ID}/ui/options.html"));
        for bad in ["", "../x.html", "a/../b.html", "a//b.html", "p.html?x=1", "p.html#x", "javascript:alert(1)", "a b.html", "./p.html"] {
            assert_eq!(extension_page_url(ID, bad), None, "{bad}");
        }
        assert_eq!(extension_page_url("nope", "popup.html"), None);
        assert_eq!(extension_of_url(&format!("chrome-extension://{ID}/popup.html")), Some(ID.to_string()));
        assert_eq!(extension_of_url(&format!("chrome-extension://user@{ID}/popup.html")), None);
        assert_eq!(extension_of_url("https://example.com/"), None);
    }

    #[test]
    fn only_the_scoped_extension_opens() {
        let page = format!("chrome-extension://{ID}/popup.html");
        assert!(check_scoped_navigation(Some(ID), &page).is_ok());
        assert!(check_scoped_navigation(Some(ID), "https://example.com/").is_ok());
        // Another extension, or no scope: refused like any other scheme.
        assert!(matches!(check_scoped_navigation(Some(OTHER), &page), Err(Refusal::Scheme(_))));
        assert!(matches!(check_scoped_navigation(None, &page), Err(Refusal::Scheme(_))));
        for refused in ["edge://settings", "file:///C:/Windows/win.ini", "javascript:alert(1)", &format!("chrome-extension:///{ID}/p.html")] {
            assert!(check_scoped_navigation(Some(ID), refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn hresults_get_plain_words() {
        let f = Path::new("C:/ext");
        assert_eq!(error_of_hresult(hresult::NOT_SUPPORTED, "x", Some(f)), ExtensionError::NotEnabled);
        assert!(matches!(error_of_hresult(hresult::FILE_NOT_FOUND, "x", Some(f)), ExtensionError::BadManifest(_)));
        assert!(matches!(error_of_hresult(hresult::ACCESS_DENIED, "x", Some(f)), ExtensionError::ReservedName(_)));
        assert_eq!(
            error_of_hresult(0x8000_4005, " Unspecified error \r\n", None),
            ExtensionError::Platform { code: 0x8000_4005, message: "Unspecified error".into() }
        );
        assert_eq!(ExtensionError::NotSwitched(true).to_string(), "The browser did not switch it on.");
        // Every error reads as a sentence.
        for e in [ExtensionError::Missing, ExtensionError::NoExtensionSupport, ExtensionError::RuntimeTooOld { needs: 2, have: 1 }] {
            let text = e.to_string();
            assert!(text.ends_with('.') && text.chars().next().is_some_and(char::is_uppercase), "{text}");
        }
    }

    fn info(id: &str, enabled: bool) -> ExtensionInfo {
        ExtensionInfo { id: id.into(), name: "n".into(), enabled }
    }

    fn want(folder: &str, enabled: bool) -> WantedExtension {
        WantedExtension { folder: PathBuf::from(folder), enabled }
    }

    #[test]
    fn live_changes_are_planned_from_the_last_report() {
        let before = ExtensionReport {
            folders: vec![
                LoadedExtension { folder: "C:/a".into(), result: Ok(info(ID, true)) },
                LoadedExtension { folder: "C:/b".into(), result: Ok(info(OTHER, true)) },
                LoadedExtension { folder: "C:/broken".into(), result: Err(ExtensionError::NoManifest) },
            ],
            error: None,
        };
        // a switched off (another spelling), b removed, c new and on, d new and off.
        let plan = plan_live(&[want("c:\\A", false), want("C:/broken", true), want("C:/c", true), want("C:/d", false)], &before);
        assert_eq!(plan.switch, vec![(PathBuf::from("c:\\A"), ID.to_string(), false)]);
        assert_eq!(plan.remove, vec![(PathBuf::from("C:/b"), OTHER.to_string())]);
        assert_eq!(plan.add, vec![PathBuf::from("C:/broken"), PathBuf::from("C:/c")]);
        assert_eq!(plan.keep, vec![PathBuf::from("C:/d")]);
        // Nothing changed: nothing to do.
        let same = plan_live(&[want("C:/a", true), want("C:/b", true)], &before);
        assert!(same.add.is_empty() && same.switch.is_empty() && same.remove.is_empty());
        // Developer mode off: every folder wanted, all switched off.
        let off = plan_live(&[want("C:/a", false), want("C:/b", false)], &before);
        assert_eq!(off.switch.len(), 2);
        assert!(off.add.is_empty() && off.remove.is_empty());
    }

    #[test]
    fn only_unclaimed_extensions_are_switched_off() {
        let installed = vec![info(ID, true), info(OTHER, true), info(BUILTIN_IDS[0], true), info("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", false)];
        let claimed: HashSet<String> = [ID.to_string()].into();
        assert_eq!(unclaimed_running(&installed, &claimed), vec![OTHER.to_string()]);
    }
}
