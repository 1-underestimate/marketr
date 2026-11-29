//! What a browser pane lets pages do: which URLs open, what happens to new
//! windows, downloads and permission requests, and what the lock shows. Pure
//! rules (plus the one file call that reserves a download name); the native
//! layer calls them from WebView2 events.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::local::LocalRefusal;
use crate::settings::DownloadBehavior;

/// Why something was not opened. Shown to the user as is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Only http and https open in a browser pane.
    Scheme(String),
    /// The text is not a URL.
    Malformed,
    /// The search template in the settings is broken.
    BadSearchTemplate,
    /// A page opened a pop-up without a click.
    Popup,
    /// A page asked for a new window without an address (`window.open()`).
    BlankWindow,
    /// A view locked to a local folder refused it.
    Local(LocalRefusal),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Scheme(s) => write!(f, "Blocked a {s}: link. Only http and https pages open here."),
            Refusal::Malformed => write!(f, "That is not a valid web address."),
            Refusal::BadSearchTemplate => write!(f, "The search engine setting is not a valid http(s) URL with {{query}}."),
            Refusal::Popup => write!(f, "Blocked a pop-up the page opened by itself."),
            Refusal::BlankWindow => write!(f, "Ignored a new window the page opened without an address."),
            Refusal::Local(r) => r.fmt(f),
        }
    }
}

pub fn is_web_scheme(scheme: &str) -> bool {
    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
}

/// Top-level navigation rule: http and https only. `about:blank` passes
/// because WebView2 uses it internally for empty documents.
pub fn check_navigation(url: &str) -> Result<(), Refusal> {
    if url == "about:blank" {
        return Ok(());
    }
    match Url::parse(url) {
        Ok(u) if is_web_scheme(u.scheme()) && u.host_str().is_some_and(|h| !h.is_empty()) => Ok(()),
        Ok(u) if is_web_scheme(u.scheme()) => Err(Refusal::Malformed),
        Ok(u) => Err(Refusal::Scheme(u.scheme().to_ascii_lowercase())),
        Err(_) => match url.split_once(':') {
            Some((scheme, _))
                if !scheme.is_empty()
                    && !is_web_scheme(scheme)
                    && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) =>
            {
                Err(Refusal::Scheme(scheme.to_ascii_lowercase()))
            }
            _ => Err(Refusal::Malformed),
        },
    }
}

/// What the lock area of the toolbar shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// https without a certificate problem seen.
    Secure,
    /// A certificate error was seen for this page (its error page, or a
    /// request it made). Shown as "Not secure".
    CertificateError,
    /// http to this machine (localhost, 127.0.0.1).
    Local,
    /// http to anywhere else.
    NotSecure,
    /// A page of the extension the view was opened for.
    Extension,
    /// Nothing loaded.
    None,
}

/// The lock for `url`. The scheme alone is not enough: `cert_error` says
/// whether WebView2 reported a certificate problem for the page shown.
pub fn security_of(url: &str, cert_error: bool) -> Security {
    let Ok(u) = Url::parse(url) else { return Security::None };
    if !is_web_scheme(u.scheme()) {
        return Security::None;
    }
    if cert_error {
        return Security::CertificateError;
    }
    if u.scheme() == "https" {
        return Security::Secure;
    }
    let local = match u.host() {
        Some(url::Host::Domain(d)) => d == "localhost" || d.ends_with(".localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    if local { Security::Local } else { Security::NotSecure }
}

/// Whether a navigation failed for a certificate reason
/// (`COREWEBVIEW2_WEB_ERROR_STATUS` 1 to 5).
pub fn is_certificate_status(status: i32) -> bool {
    (1..=5).contains(&status)
}

/// Tracks whether the page on screen had a certificate problem, from
/// WebView2's events in the order they arrive.
///
/// A certificate error is reported while a navigation is under way, before
/// the (error) page commits, so the flag is kept per navigation and handed to
/// the page when it commits. Origins that had an error stay marked for the
/// life of the view, so a page reached by continuing past WebView2's warning
/// never shows the lock.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageSecurity {
    navigation: bool,
    page: bool,
    bad_origins: std::collections::BTreeSet<String>,
}

fn origin_of(url: &str) -> Option<String> {
    Url::parse(url).ok().map(|u| u.origin().ascii_serialization()).filter(|o| o != "null")
}

impl PageSecurity {
    /// A new top-level navigation started (redirects keep the flag).
    pub fn navigation_started(&mut self, redirected: bool) {
        if !redirected {
            self.navigation = false;
        }
    }

    /// WebView2 could not verify a server certificate for `url` (any request).
    pub fn certificate_error(&mut self, url: &str) {
        self.navigation = true;
        self.page = true;
        self.bad_origins.extend(origin_of(url));
    }

    /// A new document committed at `url`: it carries what its navigation saw.
    pub fn committed(&mut self, url: &str) {
        let bad = origin_of(url).is_some_and(|o| self.bad_origins.contains(&o));
        self.page = self.navigation || bad;
    }

    /// The navigation to `url` finished with this WebView2 error status.
    pub fn completed(&mut self, url: &str, status: i32) {
        if is_certificate_status(status) {
            self.navigation = true;
            self.page = true;
            self.bad_origins.extend(origin_of(url));
        }
    }

    pub fn has_certificate_error(&self) -> bool {
        self.page
    }
}

/// What to do when a page asks for a new window (target=_blank, window.open).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NewWindowAction {
    /// Open the URL in this same view (the default).
    OpenHere,
    /// Do nothing; the host opens it elsewhere (for example a new pane) from
    /// the [`crate::BrowserEvent::NewWindowRequested`] event.
    HostOpens,
    /// Drop the request.
    Ignore,
}

/// The pop-up rule applied before the host is asked: a window without an
/// address is never opened (it would replace the page with an empty one);
/// pop-ups a page opens without a click are blocked when blocking is on;
/// non-web URLs always are.
pub fn screen_new_window(url: &str, user_initiated: bool, block_popups: bool) -> Result<(), Refusal> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("about:blank") {
        return Err(Refusal::BlankWindow);
    }
    check_navigation(url)?;
    if block_popups && !user_initiated {
        return Err(Refusal::Popup);
    }
    Ok(())
}

/// A download a page started. The view never saves silently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadRequest {
    pub url: String,
    /// File name WebView2 suggests (from Content-Disposition or the URL).
    pub suggested_name: String,
    pub mime_type: String,
    /// The navigation that turned into this download came from the user or
    /// the host, not from a page script. Unknown counts as false.
    pub user_initiated: bool,
}

/// The host's answer to a download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadDecision {
    Refuse,
    /// Save into this folder (absolute) under the cleaned suggested name;
    /// an existing file is never replaced (`name (1).ext`).
    SaveInto(PathBuf),
}

/// What happens to one download under the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadPlan {
    Refuse,
    Ask,
    Save(PathBuf),
}

/// "Save into a folder" saves only what the user (or the host) started and
/// only files that cannot run; everything else goes to the host to ask.
pub fn download_plan(behavior: &DownloadBehavior, file_name: &str, user_initiated: bool) -> DownloadPlan {
    match behavior {
        DownloadBehavior::Refuse => DownloadPlan::Refuse,
        DownloadBehavior::Ask => DownloadPlan::Ask,
        DownloadBehavior::SaveInto(dir) if !dir.is_absolute() => DownloadPlan::Refuse,
        DownloadBehavior::SaveInto(_) if !user_initiated || is_runnable_file(file_name) => DownloadPlan::Ask,
        DownloadBehavior::SaveInto(dir) => DownloadPlan::Save(dir.clone()),
    }
}

/// File types Windows can run or that change how Explorer or the shell
/// behaves. Never saved without asking.
pub fn is_runnable_file(name: &str) -> bool {
    const RUNNABLE: &[&str] = &[
        "exe", "com", "scr", "pif", "msi", "msp", "mst", "msix", "msixbundle", "appx", "appxbundle", "appinstaller",
        "application", "bat", "cmd", "cpl", "dll", "sys", "drv", "ocx", "hta", "js", "jse", "vbs", "vbe", "vb", "wsf",
        "wsh", "ws", "wsc", "ps1", "ps1xml", "ps2", "psc1", "psd1", "psm1", "msh", "msh1", "mshxml", "reg", "lnk", "url",
        "inf", "scf", "jar", "msc", "gadget", "chm", "iso", "img", "vhd", "vhdx", "library-ms", "search-ms",
        "searchconnector-ms", "settingcontent-ms", "diagcab", "xll", "xbap", "website",
    ];
    let lower = name.trim_end_matches([' ', '.']).to_ascii_lowercase();
    // ".exe" alone still has the extension .exe for the shell.
    lower.rsplit_once('.').is_some_and(|(_, ext)| RUNNABLE.contains(&ext))
}

/// Characters that make a name look like something else (bidi overrides,
/// marks, zero-width and other invisible formatting characters).
fn is_disguising(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}'
    )
}

/// Windows device names: CON, PRN, AUX, NUL, CONIN$, CONOUT$, COM0-9 and
/// LPT0-9 (also with superscript 1, 2, 3), with or without an extension and
/// with trailing spaces or dots.
pub(crate) fn is_reserved_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end_matches([' ', '.']).to_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str()) {
        return true;
    }
    let mut chars = stem.chars();
    let prefix: String = chars.by_ref().take(3).collect();
    let rest: Vec<char> = chars.collect();
    (prefix == "COM" || prefix == "LPT") && matches!(rest.as_slice(), [d] if d.is_ascii_digit() || "¹²³".contains(*d))
}

/// A file name that cannot escape its folder, name a device, or disguise its
/// type.
pub fn safe_file_name(suggested: &str) -> String {
    let base = suggested.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = base
        .chars()
        .map(|c| if c.is_control() || is_disguising(c) || "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    name = name.trim_matches([' ', '.']).to_string();
    if name.is_empty() || is_reserved_device(&name) {
        name = format!("download{}", if name.is_empty() { String::new() } else { format!("-{name}") });
    }
    // Files Explorer reads from any folder.
    if ["desktop.ini", "autorun.inf"].contains(&name.to_ascii_lowercase().as_str()) {
        name = format!("_{name}");
    }
    shorten(&name, MAX_NAME_CHARS)
}

/// Cut a name to `max` characters, keeping a short extension.
fn shorten(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_string();
    }
    let (stem, ext) = split_extension(name);
    let ext_len = ext.chars().count();
    if ext_len == 0 || ext_len > 20 {
        return name.chars().take(max).collect();
    }
    format!("{}{ext}", stem.chars().take(max - ext_len).collect::<String>())
}

const MAX_NAME_CHARS: usize = 150;

/// Split `name` into stem and extension (with its dot), keeping `.tar.gz`
/// style double extensions together.
fn split_extension(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    for double in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst"] {
        if lower.ends_with(double) && name.len() > double.len() {
            return name.split_at(name.len() - double.len());
        }
    }
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// The names to try for a download, in order: the cleaned name, then
/// `stem (1).ext` up to `stem (999).ext`.
pub fn download_candidates(suggested: &str) -> impl Iterator<Item = String> {
    let name = safe_file_name(suggested);
    (0..1000u32).map(move |n| {
        if n == 0 {
            return name.clone();
        }
        let (stem, ext) = split_extension(&name);
        let suffix = format!(" ({n}){ext}");
        let keep = MAX_NAME_CHARS.saturating_sub(suffix.chars().count()).max(1);
        format!("{}{suffix}", stem.chars().take(keep).collect::<String>())
    })
}

/// Pick a name in `folder` that does not exist yet and create it empty, so
/// no other download (or program) can take it before WebView2 writes there.
/// `folder` must be absolute; it is created if missing.
pub fn reserve_download_target(folder: &Path, suggested: &str) -> std::io::Result<PathBuf> {
    use std::io::{Error, ErrorKind};
    if !folder.is_absolute() {
        return Err(Error::new(ErrorKind::InvalidInput, "the download folder is not an absolute path"));
    }
    std::fs::create_dir_all(folder)?;
    for candidate in download_candidates(suggested) {
        let path = folder.join(&candidate);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(Error::new(ErrorKind::AlreadyExists, "no free file name left in the download folder"))
}

/// Kinds of permission a page can ask for (WebView2's list).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub enum PermissionKind {
    Microphone,
    Camera,
    Geolocation,
    Notifications,
    OtherSensors,
    ClipboardRead,
    MultipleDownloads,
    FileReadWrite,
    Autoplay,
    LocalFonts,
    MidiSysex,
    WindowManagement,
    Unknown,
}

/// The default answer for one kind of permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PermissionPolicy {
    /// Refuse without asking (the default for everything).
    Deny,
    /// Ask the host, which may ask the user. No answer in time means deny.
    Ask,
}

/// A permission request waiting for the host's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionRequest {
    pub id: u64,
    pub kind: PermissionKind,
    /// The page origin that asks.
    pub origin: String,
    pub user_initiated: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_and_https_navigate() {
        assert!(check_navigation("https://example.com/").is_ok());
        assert!(check_navigation("http://127.0.0.1:8080/x").is_ok());
        assert!(check_navigation("about:blank").is_ok());
        assert_eq!(check_navigation("file:///C:/x"), Err(Refusal::Scheme("file".into())));
        assert_eq!(check_navigation("javascript:alert(1)"), Err(Refusal::Scheme("javascript".into())));
        assert_eq!(check_navigation("mailto:a@b.c"), Err(Refusal::Scheme("mailto".into())));
        assert_eq!(check_navigation("data:text/html,hi"), Err(Refusal::Scheme("data".into())));
        assert_eq!(check_navigation("about:config"), Err(Refusal::Scheme("about".into())));
        assert_eq!(check_navigation("ms-settings:privacy"), Err(Refusal::Scheme("ms-settings".into())));
        assert_eq!(check_navigation("not a url"), Err(Refusal::Malformed));
        assert_eq!(check_navigation("https://"), Err(Refusal::Malformed));
    }

    #[test]
    fn security_hint() {
        assert_eq!(security_of("https://example.com/", false), Security::Secure);
        assert_eq!(security_of("http://example.com/", false), Security::NotSecure);
        assert_eq!(security_of("http://localhost:3000/", false), Security::Local);
        assert_eq!(security_of("http://127.0.0.1/", false), Security::Local);
        assert_eq!(security_of("about:blank", false), Security::None);
        assert_eq!(security_of("", false), Security::None);
        // A certificate error wins over the scheme.
        assert_eq!(security_of("https://self-signed.badssl.com/", true), Security::CertificateError);
        assert_eq!(security_of("about:blank", true), Security::None);
    }

    #[test]
    fn certificate_errors_follow_the_page() {
        let (bad, good, other) = ("https://self-signed.example/", "https://example.com/", "https://other.example/");
        let mut s = PageSecurity::default();
        // Error page: the error arrives before the page commits.
        s.navigation_started(false);
        s.certificate_error(bad);
        s.committed(bad);
        s.completed(bad, 5);
        assert!(s.has_certificate_error());
        // Leaving for a good page: the old page keeps its flag until the new
        // one commits.
        s.navigation_started(false);
        assert!(s.has_certificate_error());
        s.committed(good);
        assert!(!s.has_certificate_error());
        s.completed(good, 0);
        assert!(!s.has_certificate_error());
        // Only the completion status reports it (no event seen).
        s.navigation_started(false);
        s.committed(other);
        s.completed(other, 2);
        assert!(s.has_certificate_error());
        // A good page commits: clear.
        s.navigation_started(false);
        s.committed(good);
        s.completed(good, 0);
        assert!(!s.has_certificate_error());
        // A request of a loaded page fails its certificate.
        s.certificate_error("https://cdn.bad.example/x.js");
        assert!(s.has_certificate_error());
        // Continuing past the warning: a new navigation to the same origin
        // without a new error event still is not secure.
        s.navigation_started(false);
        s.committed("https://self-signed.example/after-proceed");
        s.completed("https://self-signed.example/after-proceed", 0);
        assert!(s.has_certificate_error());
        // A redirect keeps what the first hop saw.
        let mut r = PageSecurity::default();
        r.navigation_started(false);
        r.certificate_error(bad);
        r.navigation_started(true);
        r.committed(good);
        assert!(r.has_certificate_error());
        assert!(!is_certificate_status(0) && !is_certificate_status(6) && is_certificate_status(1));
    }

    #[test]
    fn popups_need_a_click_and_a_web_url() {
        assert!(screen_new_window("https://example.com/", true, true).is_ok());
        assert_eq!(screen_new_window("https://ads.example/", false, true), Err(Refusal::Popup));
        assert!(screen_new_window("https://ads.example/", false, false).is_ok());
        assert_eq!(screen_new_window("javascript:x", true, false), Err(Refusal::Scheme("javascript".into())));
    }

    #[test]
    fn windows_without_an_address_never_open() {
        // window.open() with no URL arrives as about:blank; with OpenHere it
        // would replace the page with an empty one.
        for blocking in [true, false] {
            for click in [true, false] {
                assert_eq!(screen_new_window("about:blank", click, blocking), Err(Refusal::BlankWindow));
                assert_eq!(screen_new_window("", click, blocking), Err(Refusal::BlankWindow));
                assert_eq!(screen_new_window("ABOUT:BLANK", click, blocking), Err(Refusal::BlankWindow));
            }
        }
    }

    #[test]
    fn file_names_stay_in_their_folder() {
        assert_eq!(safe_file_name("report.pdf"), "report.pdf");
        assert_eq!(safe_file_name("..\\..\\Windows\\evil.exe"), "evil.exe");
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name("a:b*c?.txt"), "a_b_c_.txt");
        assert_eq!(safe_file_name(""), "download");
        assert_eq!(safe_file_name(" . "), "download");
        assert_eq!(safe_file_name(&"x".repeat(400)).len(), 150);
        // A long name keeps its type.
        let long = safe_file_name(&format!("{}.pdf", "y".repeat(400)));
        assert!(long.len() == 150 && long.ends_with("y.pdf"), "{long}");
        assert_eq!(safe_file_name("invoice\u{202E}txt.exe"), "invoice_txt.exe");
        assert_eq!(safe_file_name("a\u{200B}b.txt"), "a_b.txt");
        assert_eq!(safe_file_name("desktop.ini"), "_desktop.ini");
        assert_eq!(safe_file_name("Autorun.INF"), "_Autorun.INF");
    }

    #[test]
    fn device_names_are_renamed() {
        for device in [
            "CON.txt", "con", "PRN.log", "aux.tar.gz", "NUL", "com1", "COM9.txt", "LPT0", "CON .txt", "con..txt",
            "COM¹.txt", "lpt³", "CONIN$", "conout$.txt",
        ] {
            assert_eq!(safe_file_name(device), format!("download-{}", device.trim_matches([' ', '.'])), "{device}");
        }
        for fine in ["COMA.txt", "com10.txt", "console.txt", "LPT.txt", "nullable.md", "CONINx"] {
            assert_eq!(safe_file_name(fine), fine, "{fine}");
        }
    }

    #[test]
    fn candidates_never_reuse_a_name() {
        let names: Vec<String> = download_candidates("report.txt").take(3).collect();
        assert_eq!(names, ["report.txt", "report (1).txt", "report (2).txt"]);
        let names: Vec<String> = download_candidates("site.tar.gz").take(2).collect();
        assert_eq!(names, ["site.tar.gz", "site (1).tar.gz"]);
        let names: Vec<String> = download_candidates("README").take(2).collect();
        assert_eq!(names, ["README", "README (1)"]);
        // Leading dots are dropped by the name cleaning.
        let names: Vec<String> = download_candidates(".bashrc").take(2).collect();
        assert_eq!(names, ["bashrc", "bashrc (1)"]);
        let long = format!("{}.zip", "x".repeat(300));
        assert!(download_candidates(&long).take(1000).all(|n| n.chars().count() <= 150));
        let last = download_candidates(&long).nth(999).unwrap();
        assert!(last.ends_with(" (999).zip"), "{last}");
    }

    #[test]
    fn reserving_keeps_existing_files() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out").join("test-tmp").join("reserve");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.md"), "USER FILE").unwrap();
        let first = reserve_download_target(&dir, "notes.md").unwrap();
        assert_eq!(first, dir.join("notes (1).md"));
        let second = reserve_download_target(&dir, "..\\notes.md").unwrap();
        assert_eq!(second, dir.join("notes (2).md"));
        assert_eq!(std::fs::read_to_string(dir.join("notes.md")).unwrap(), "USER FILE");
        assert_eq!(std::fs::metadata(&first).unwrap().len(), 0, "an empty placeholder");
        // A folder that does not exist yet is created.
        let fresh = dir.join("new");
        assert_eq!(reserve_download_target(&fresh, "a.txt").unwrap(), fresh.join("a.txt"));
        assert!(reserve_download_target(Path::new("relative"), "a.txt").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_needs_a_click_and_a_harmless_file() {
        let dir = if cfg!(windows) { PathBuf::from("C:\\Downloads") } else { PathBuf::from("/downloads") };
        let save = DownloadBehavior::SaveInto(dir.clone());
        assert_eq!(download_plan(&save, "report.pdf", true), DownloadPlan::Save(dir.clone()));
        // A page script started it: ask.
        assert_eq!(download_plan(&save, "report.pdf", false), DownloadPlan::Ask);
        // Runnable files: ask even after a click.
        for name in ["setup.exe", "run.BAT", "x.ps1", "a.lnk", "disk.iso", "b.js", "c.msi", "d.exe. "] {
            assert_eq!(download_plan(&save, name, true), DownloadPlan::Ask, "{name}");
        }
        assert!(!is_runnable_file("exe") && !is_runnable_file("notes.md") && is_runnable_file(".exe"));
        // A relative folder is not trusted.
        let relative = DownloadBehavior::SaveInto(PathBuf::from("downloads"));
        assert_eq!(download_plan(&relative, "report.pdf", true), DownloadPlan::Refuse);
        assert_eq!(download_plan(&DownloadBehavior::Refuse, "a.pdf", true), DownloadPlan::Refuse);
        assert_eq!(download_plan(&DownloadBehavior::Ask, "a.pdf", true), DownloadPlan::Ask);
    }
}
