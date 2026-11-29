//! Local media: a view that shows files from one folder and nothing else.
//!
//! The host names a folder and a virtual host; the native layer maps the
//! folder to `https://<host>/` (WebView2's SetVirtualHostNameToFolderMapping)
//! and locks the view to it. This module holds the pure rules: which host
//! names may be used, how a relative path becomes a URL, and which URLs a
//! locked view may open. The same check runs for top-level navigations and
//! for every request the page makes.
//!
//! Only passive media types open. Types a browser can run script in (HTML,
//! SVG, XML, JavaScript and friends) never do, so no file from the folder
//! can run script that sees the rest of the folder.

use std::fmt;
use std::path::{Path, PathBuf};

use url::Url;

/// One folder shown through a virtual https host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalFolder {
    /// The virtual host, for example `media.example`: lowercase, ending in a
    /// reserved top-level domain (`.example`, `.test`, `.invalid`) so it can
    /// never stand for a real site. Use one host per folder.
    pub host: String,
    /// Absolute path of the folder.
    pub folder: PathBuf,
}

impl LocalFolder {
    pub fn new(host: impl Into<String>, folder: impl Into<PathBuf>) -> Self {
        Self { host: host.into(), folder: folder.into() }
    }

    /// Check the host name and the folder (the folder must exist).
    pub fn validate(&self) -> Result<(), LocalFolderError> {
        if !valid_host(&self.host) {
            return Err(LocalFolderError::BadHost(self.host.clone()));
        }
        check_folder_path(&self.folder)?;
        if !self.folder.is_dir() {
            return Err(LocalFolderError::NotAFolder(self.folder.clone()));
        }
        Ok(())
    }

    /// The URL of a file in this folder; see [`local_url`].
    pub fn url_of(&self, relative_path: &str) -> Result<String, LocalRefusal> {
        local_url(&self.host, relative_path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LocalFolderError {
    #[error("the virtual host {0:?} must be a lowercase name ending in .example, .test or .invalid")]
    BadHost(String),
    #[error("the local folder {0} is not an absolute path")]
    RelativeFolder(PathBuf),
    /// WebView2 takes at most MAX_PATH (260) characters for the folder.
    #[error("the local folder {0} is longer than 259 characters")]
    TooLong(PathBuf),
    #[error("the local folder {0} does not exist or is not a folder")]
    NotAFolder(PathBuf),
}

/// Top-level domains reserved by RFC 2606 / 6761 that never resolve.
pub const RESERVED_TLDS: &[&str] = &["example", "test", "invalid"];

/// A lowercase DNS name ending in a reserved top-level domain.
pub fn valid_host(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    host.len() <= 253
        && labels.len() >= 2
        && labels.last().is_some_and(|tld| RESERVED_TLDS.contains(tld))
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

fn check_folder_path(folder: &Path) -> Result<(), LocalFolderError> {
    // WebView2 would resolve a relative folder against the exe's folder.
    if !folder.is_absolute() {
        return Err(LocalFolderError::RelativeFolder(folder.to_path_buf()));
    }
    if folder.as_os_str().to_string_lossy().encode_utf16().count() >= 260 {
        return Err(LocalFolderError::TooLong(folder.to_path_buf()));
    }
    Ok(())
}

/// What a local file is shown as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
    Pdf,
}

/// File types that open in a locked view, by kind. Each one is shown by a
/// built-in player or viewer that runs no script from the file, and each
/// played in WebView2 158 (mkv too). Not here: `mov` and `aac`, whose type
/// WebView2's virtual host takes from the Windows registry (none for .mov,
/// audio/vnd.dlna.adts for .aac on the test machine), so they became
/// downloads; and every type a page can run script in (html, svg, xml, js).
pub const VIDEO_TYPES: &[&str] = &["mp4", "webm", "m4v", "mkv"];
pub const AUDIO_TYPES: &[&str] = &["mp3", "wav", "m4a", "flac", "ogg", "opus"];
pub const IMAGE_TYPES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "avif"];
pub const DOCUMENT_TYPES: &[&str] = &["pdf"];

/// The lowercase extension of a file name ("" without one).
pub fn extension(file_name: &str) -> String {
    file_name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default()
}

/// The kind of a file, from its extension; `None` for anything that is not
/// passive media.
pub fn media_kind(file_name: &str) -> Option<MediaKind> {
    let ext = extension(file_name);
    let ext = ext.as_str();
    if VIDEO_TYPES.contains(&ext) {
        Some(MediaKind::Video)
    } else if AUDIO_TYPES.contains(&ext) {
        Some(MediaKind::Audio)
    } else if IMAGE_TYPES.contains(&ext) {
        Some(MediaKind::Image)
    } else if DOCUMENT_TYPES.contains(&ext) {
        Some(MediaKind::Pdf)
    } else {
        None
    }
}

/// Why a locked view did not open something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalRefusal {
    /// The view has no local folder.
    NoFolder,
    /// Not under `https://<host>/`: another site, http, a port, a user name.
    OtherSite,
    /// Not a plain path inside the folder: `..`, an absolute path, a drive,
    /// a share, a stream (`:`), a device name, control characters, a query.
    BadPath,
    /// Not passive media (for example html or svg); holds the extension.
    NotMedia(String),
    /// A locked view opens no new windows.
    NewWindow,
}

impl fmt::Display for LocalRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocalRefusal::NoFolder => write!(f, "This view shows no local folder."),
            LocalRefusal::OtherSite => write!(f, "Blocked: only files from the local folder open here."),
            LocalRefusal::BadPath => write!(f, "Blocked a path that is not a plain file inside the local folder."),
            LocalRefusal::NotMedia(ext) if ext.is_empty() => {
                write!(f, "Blocked a file without a type: only video, audio, images and PDF open here.")
            }
            LocalRefusal::NotMedia(ext) => {
                write!(f, "Blocked a .{ext} file: only video, audio, images and PDF open here.")
            }
            LocalRefusal::NewWindow => write!(f, "Blocked a new window: this view shows local files only."),
        }
    }
}

/// One folder or file name of a path, as Windows would open it. Refused:
/// empty, `.` and `..`, a trailing dot or space (Windows drops them, so the
/// name would mean another file), separators, `:` (drives and alternate
/// streams), control characters, and device names (CON, NUL, COM1...).
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.ends_with(['.', ' '])
        && !name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
        && !crate::policy::is_reserved_device(name)
}

/// Percent-encode everything but RFC 3986's unreserved characters, so every
/// byte of a name (space, `#`, `?`, `%`, any Unicode) stays part of it.
fn encode_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decode `%XX` escapes; `None` for a broken escape or bytes that are not
/// UTF-8.
fn decode_name(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The URL of a file in the folder mapped to `host`. `relative_path` is a
/// file path with `/` or `\` between folders, never absolute. Each name is
/// percent-encoded; the result passes [`check_local_url`].
pub fn local_url(host: &str, relative_path: &str) -> Result<String, LocalRefusal> {
    if !valid_host(host) {
        return Err(LocalRefusal::NoFolder);
    }
    // A leading separator is a root or a share (\\server\share).
    if relative_path.starts_with(['/', '\\']) {
        return Err(LocalRefusal::BadPath);
    }
    let names: Vec<&str> = relative_path.split(['/', '\\']).collect();
    if !names.iter().all(|n| plain_name(n)) {
        return Err(LocalRefusal::BadPath);
    }
    let file = names.last().copied().unwrap_or_default();
    if media_kind(file).is_none() {
        return Err(LocalRefusal::NotMedia(extension(file)));
    }
    let path: Vec<String> = names.iter().map(|n| encode_name(n)).collect();
    let url = format!("https://{host}/{}", path.join("/"));
    check_local_url(host, &url)?;
    Ok(url)
}

/// Whether a locked view may open or load `url`: https on `host` exactly (no
/// port, no user name, no query), a path of plain names after decoding, and
/// a passive media file at the end. A fragment (`#t=10`, `#page=2`) is fine.
pub fn check_local_url(host: &str, url: &str) -> Result<MediaKind, LocalRefusal> {
    let u = Url::parse(url).map_err(|_| LocalRefusal::OtherSite)?;
    let same_host = u.host_str().is_some_and(|h| h.eq_ignore_ascii_case(host));
    if u.scheme() != "https" || !same_host || u.port().is_some() || !u.username().is_empty() || u.password().is_some()
    {
        return Err(LocalRefusal::OtherSite);
    }
    if u.query().is_some() {
        return Err(LocalRefusal::BadPath);
    }
    let raw = u.path().strip_prefix('/').unwrap_or(u.path());
    let mut file = String::new();
    for part in raw.split('/') {
        let name = decode_name(part).ok_or(LocalRefusal::BadPath)?;
        if !plain_name(&name) {
            return Err(LocalRefusal::BadPath);
        }
        file = name;
    }
    media_kind(&file).ok_or_else(|| LocalRefusal::NotMedia(extension(&file)))
}

/// The decoded file name of a URL a locked view may show (its title: video
/// and audio pages have none of their own).
pub fn file_name_of(host: &str, url: &str) -> Option<String> {
    check_local_url(host, url).ok()?;
    let u = Url::parse(url).ok()?;
    decode_name(u.path().rsplit('/').next()?)
}

/// The top-level navigation rule of a locked view: [`check_local_url`], plus
/// `about:blank` (an empty document WebView2 uses itself).
pub fn check_local_navigation(host: &str, url: &str) -> Result<(), LocalRefusal> {
    if url == "about:blank" {
        return Ok(());
    }
    check_local_url(host, url).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "media.example";

    #[test]
    fn hosts_must_be_reserved_and_plain() {
        for good in ["media.example", "a-1.media.test", "x.invalid"] {
            assert!(valid_host(good), "{good}");
        }
        for bad in [
            "", "example", "media.com", "Media.example", "media.example.", ".media.example", "me..dia.example",
            "-x.example", "x-.example", "media.local", "localhost", "127.0.0.1", "media.example:8080", "mé.example",
            "a b.example", "media.examples",
        ] {
            assert!(!valid_host(bad), "{bad}");
        }
        assert!(!valid_host(&format!("{}.example", "a".repeat(64))));
    }

    #[test]
    fn folders_must_be_absolute_short_and_real() {
        let relative = LocalFolder::new(HOST, "media");
        assert_eq!(relative.validate(), Err(LocalFolderError::RelativeFolder(PathBuf::from("media"))));
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        assert_eq!(LocalFolder::new(HOST, here.clone()).validate(), Ok(()));
        assert!(matches!(LocalFolder::new("bad.com", here.clone()).validate(), Err(LocalFolderError::BadHost(_))));
        let missing = here.join("no-such-folder-here");
        assert_eq!(LocalFolder::new(HOST, missing.clone()).validate(), Err(LocalFolderError::NotAFolder(missing)));
        let file = here.join("Cargo.toml");
        assert_eq!(LocalFolder::new(HOST, file.clone()).validate(), Err(LocalFolderError::NotAFolder(file)));
        let long = here.join("x".repeat(260));
        assert_eq!(LocalFolder::new(HOST, long.clone()).validate(), Err(LocalFolderError::TooLong(long)));
    }

    #[test]
    fn only_passive_media_types() {
        for (name, kind) in [
            ("a.mp4", MediaKind::Video),
            ("A.MKV", MediaKind::Video),
            ("clip.webm", MediaKind::Video),
            ("clip.m4v", MediaKind::Video),
            ("tone.wav", MediaKind::Audio),
            ("x.mp3", MediaKind::Audio),
            ("x.m4a", MediaKind::Audio),
            ("x.flac", MediaKind::Audio),
            ("x.ogg", MediaKind::Audio),
            ("x.opus", MediaKind::Audio),
            ("p.png", MediaKind::Image),
            ("p.jpg", MediaKind::Image),
            ("p.JPEG", MediaKind::Image),
            ("p.gif", MediaKind::Image),
            ("p.webp", MediaKind::Image),
            ("p.bmp", MediaKind::Image),
            ("p.avif", MediaKind::Image),
            ("doc.pdf", MediaKind::Pdf),
        ] {
            assert_eq!(media_kind(name), Some(kind), "{name}");
        }
        for name in [
            "page.html", "page.htm", "page.xhtml", "page.shtml", "page.mht", "page.mhtml", "pic.svg", "pic.svgz",
            "feed.xml", "x.xsl", "x.xslt", "app.js", "app.mjs", "x.wasm", "x.css", "notes.txt", "notes.md",
            "data.json", "README", "clip.mov", "tone.aac", "x.mp4.html", "x.html.", "archive.zip", "setup.exe",
        ] {
            assert_eq!(media_kind(name), None, "{name}");
        }
    }

    #[test]
    fn names_are_encoded_whole() {
        let url = local_url(HOST, "テスト 動画 #1 100%.mp4").unwrap();
        assert_eq!(
            url,
            "https://media.example/%E3%83%86%E3%82%B9%E3%83%88%20%E5%8B%95%E7%94%BB%20%231%20100%25.mp4"
        );
        assert_eq!(check_local_url(HOST, &url), Ok(MediaKind::Video));
        // `?` and `#` stay in the name; `+`, `&`, `;` and `'` too.
        assert_eq!(local_url(HOST, "what?.png").unwrap(), "https://media.example/what%3F.png");
        assert_eq!(local_url(HOST, "a+b&c;d'e.jpg").unwrap(), "https://media.example/a%2Bb%26c%3Bd%27e.jpg");
        // A literal "%2F" in a name is a name, not a separator.
        assert_eq!(local_url(HOST, "..%2F..%2Fx.png").unwrap(), "https://media.example/..%252F..%252Fx.png");
        // Both separators make folders.
        assert_eq!(local_url(HOST, "clips\\day 1/shot.webm").unwrap(), "https://media.example/clips/day%201/shot.webm");
        // The URL a view gets back decodes to the same names.
        assert_eq!(decode_name("%E3%83%86%20%231").as_deref(), Some("テ #1"));
    }

    #[test]
    fn hostile_relative_paths_are_refused() {
        for path in [
            "",
            "..\\outside.png",
            "../outside.png",
            "clips/../../outside.png",
            "clips/./a.png",
            "C:\\Windows\\Web\\Wallpaper\\img0.jpg",
            "C:/x.png",
            "C:x.png",
            "D:\\x.png",
            "\\\\server\\share\\x.png",
            "//server/share/x.png",
            "\\\\?\\C:\\x.png",
            "\\\\.\\C:\\x.png",
            "/x.png",
            "\\x.png",
            "clips//a.png",
            "clips/",
            "a.png:secret.png",
            "a.png::$DATA",
            "a\u{0}.png",
            "a\n.png",
            "a.png.",
            "a.png ",
            "dir./a.png",
            "CON.mp4",
            "nul.png",
            "COM1.wav",
            "clips/LPT1.png",
            "https://evil.example/a.png",
            "file:///C:/x.png",
        ] {
            assert_eq!(local_url(HOST, path), Err(LocalRefusal::BadPath), "{path:?}");
        }
        assert_eq!(local_url(HOST, "page.html"), Err(LocalRefusal::NotMedia("html".into())));
        assert_eq!(local_url(HOST, "pic.svg"), Err(LocalRefusal::NotMedia("svg".into())));
        assert_eq!(local_url(HOST, "README"), Err(LocalRefusal::NotMedia(String::new())));
        assert_eq!(local_url("evil.com", "a.png"), Err(LocalRefusal::NoFolder));
    }

    #[test]
    fn locked_views_load_only_media_on_their_host() {
        let ok = |u: &str| check_local_url(HOST, u);
        assert_eq!(ok("https://media.example/a.mp4"), Ok(MediaKind::Video));
        assert_eq!(ok("https://MEDIA.example/a.mp4"), Ok(MediaKind::Video));
        assert_eq!(ok("https://media.example:443/clips/a.png#frag"), Ok(MediaKind::Image));
        assert_eq!(ok("https://media.example/doc.pdf#page=2"), Ok(MediaKind::Pdf));
        // The URL parser resolves dot segments, also encoded ones, before
        // the check sees the path: these stay inside the folder.
        assert_eq!(ok("https://media.example/clips/../a.png"), Ok(MediaKind::Image));
        assert_eq!(ok("https://media.example/%2e%2e/%2E%2E/a.png"), Ok(MediaKind::Image));
        for (url, why) in [
            ("http://media.example/a.mp4", LocalRefusal::OtherSite),
            ("https://media.example:8443/a.mp4", LocalRefusal::OtherSite),
            ("https://user@media.example/a.mp4", LocalRefusal::OtherSite),
            ("https://media.example./a.mp4", LocalRefusal::OtherSite),
            ("https://evil.example/a.mp4", LocalRefusal::OtherSite),
            ("https://media.example.evil.com/a.mp4", LocalRefusal::OtherSite),
            ("https://example.com/", LocalRefusal::OtherSite),
            ("file:///C:/x.png", LocalRefusal::OtherSite),
            ("data:image/png;base64,AAAA", LocalRefusal::OtherSite),
            ("blob:https://media.example/1234", LocalRefusal::OtherSite),
            ("javascript:alert(1)", LocalRefusal::OtherSite),
            ("not a url", LocalRefusal::OtherSite),
            ("https://media.example/", LocalRefusal::BadPath),
            ("https://media.example/clips/", LocalRefusal::BadPath),
            ("https://media.example/a.mp4?x=1", LocalRefusal::BadPath),
            ("https://media.example/..%2Foutside.png", LocalRefusal::BadPath),
            ("https://media.example/..%5Coutside.png", LocalRefusal::BadPath),
            ("https://media.example/%2E%2E%5C%2E%2E%5Coutside.png", LocalRefusal::BadPath),
            ("https://media.example/C%3A%5CWindows%5Cx.png", LocalRefusal::BadPath),
            ("https://media.example/a.png%3A%24DATA", LocalRefusal::BadPath),
            ("https://media.example/a%00.png", LocalRefusal::BadPath),
            ("https://media.example/a.png%20", LocalRefusal::BadPath),
            ("https://media.example/a.png.", LocalRefusal::BadPath),
            ("https://media.example/a%zz.png", LocalRefusal::BadPath),
            ("https://media.example/%FF.png", LocalRefusal::BadPath),
            ("https://media.example/con.png", LocalRefusal::BadPath),
            ("https://media.example//a.png", LocalRefusal::BadPath),
            ("https://media.example/page.html", LocalRefusal::NotMedia("html".into())),
            ("https://media.example/pic.svg", LocalRefusal::NotMedia("svg".into())),
            ("https://media.example/sw.js", LocalRefusal::NotMedia("js".into())),
            ("https://media.example/favicon.ico", LocalRefusal::NotMedia("ico".into())),
            ("https://media.example/x.mp4%2Ehtml", LocalRefusal::NotMedia("html".into())),
        ] {
            assert_eq!(ok(url), Err(why), "{url}");
        }
        assert_eq!(
            file_name_of(HOST, "https://media.example/clips/%E3%83%86%20%231%20100%25.mp4#t=3").as_deref(),
            Some("テ #1 100%.mp4")
        );
        assert_eq!(file_name_of(HOST, "https://media.example/page.html"), None);
        assert_eq!(file_name_of(HOST, "https://example.com/a.mp4"), None);
        assert_eq!(check_local_navigation(HOST, "about:blank"), Ok(()));
        assert_eq!(check_local_navigation(HOST, "about:blank#blocked"), Err(LocalRefusal::OtherSite));
        assert_eq!(check_local_navigation(HOST, "https://www.wikipedia.org/"), Err(LocalRefusal::OtherSite));
    }
}
