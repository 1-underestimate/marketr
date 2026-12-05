//! Web clips as Markdown notes in the workspace's `clips/` folder.
//!
//! A clip is an ordinary note: YAML frontmatter (`type: clip`, `url`,
//! `title`, `clipped`), a `# title` heading, the selected text as a quote
//! and a link to the page. So it shows in the notes index, takes `[[...]]`
//! links and opens in Obsidian. [`Clip::to_markdown`] and
//! [`Clip::from_markdown`] are pure; [`Workspace::save_clip`] writes one.
//!
//! A clip is safe to keep in Git and to open anywhere: its address loses
//! the parts that carry sign-ins and tracking ([`clean_url`]), and the
//! page's text is written as text ([`quote_markdown`]), so it can not add
//! an image, a link, HTML, a tag or a table to the note.

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::{FsError, Result};
use crate::name::{copy_name, name_len, validate_name};
use crate::notes::frontmatter;
use crate::path::RelPath;
use crate::text_file::TextFile;
use crate::workspace::{MAX_COPY_ATTEMPTS, Workspace};

mod post;
mod score;
mod tags;
pub use tags::{MAX_LABELS, MAX_LABEL_CHARS, TagsError, clean_label, frontmatter_close_line, is_label, read_tags, set_tags};
pub use score::{EngagementScore, ScoreInput, engagement_score, js_length};
pub use post::{
    MAX_POST_PAGE_BYTES, MAX_POST_TEXT_CHARS, PostAuthor, PostClip, PostClipError, PostCounts, QuotedPost,
    SavedPost, x_post,
};

/// The folder clips are saved in, relative to the workspace root.
pub const CLIPS_DIR: &str = "clips";

/// Most characters of the title kept in a file name.
const MAX_NAME_TITLE_CHARS: usize = 80;
/// Most [`name_len`] units of the title in a file name: leaves room for the
/// date, `.md` and a `copy 10000` suffix on every file system.
const MAX_NAME_TITLE_UNITS: usize = 255 - "YYYY-MM-DD ".len() - ".md".len() - " copy 10000".len();

/// Seconds from the epoch to 0000-01-01T00:00:00Z and to
/// 9999-12-31T23:59:59Z, the range RFC 3339 can write.
const MIN_SECS: i64 = -62_167_219_200;
const MAX_SECS: i64 = 253_402_300_799;
/// The largest UTC offset RFC 3339 can write (`+23:59`), in minutes.
const MAX_OFFSET_MINUTES: i32 = 23 * 60 + 59;

/// The last line of the quote when the selection was cut short. The page's
/// own lines can not look like it: their `[` is always escaped.
const CUT_LINE: &str = "[The selection was cut here.]";

/// Characters escaped in each quoted line of the page's text: with them,
/// a line could start an image or a link (`[`, `]`), a wikilink or an
/// embed, raw HTML (`<`), a tag (`#`) or a table (`|`). The backslash
/// itself, so the page can not undo an escape.
pub(crate) const QUOTE_ESCAPES: [char; 6] = ['\\', '[', ']', '<', '#', '|'];
/// Characters escaped in the heading and in a link's text.
pub(crate) const TITLE_ESCAPES: [char; 5] = ['\\', '[', ']', '<', '#'];

/// Query parameters dropped from a clipped address, by name, ignoring case:
/// the ones that carry sign-ins, keys and signatures.
const SECRET_PARAMS: [&str; 14] = [
    "token",
    "access_token",
    "id_token",
    "code",
    "auth",
    "key",
    "apikey",
    "api_key",
    "sig",
    "signature",
    "session",
    "sessionid",
    "password",
    "pwd",
];
/// Every parameter whose name starts with one of these goes too: cloud
/// storage signatures (`X-Amz-Signature`, `X-Goog-Credential`).
const SECRET_PARAM_PREFIXES: [&str; 2] = ["x-amz-", "x-goog-"];
/// And campaign tracking (`utm_source`).
const TRACKING_PARAM_PREFIXES: [&str; 1] = ["utm_"];
/// Tracking parameters dropped by name.
const TRACKING_PARAMS: [&str; 3] = ["fbclid", "gclid", "igshid"];
/// Longest fragment kept as an anchor.
const MAX_ANCHOR_CHARS: usize = 64;
/// A run of this many letters and digits in a fragment looks like a key.
const KEY_RUN_CHARS: usize = 32;

/// One clipped web page.
///
/// Build it with [`Clip::new`], which normalises the text the way it is
/// written to disk, so a saved clip reads back equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    /// The page address; only `http` and `https` are saved.
    pub url: String,
    /// The page title; may be empty.
    pub title: String,
    /// The selected text, quoted in the note; may be empty.
    pub selection: String,
    /// When the clip was made. Whole seconds: that is what the file keeps.
    pub clipped: SystemTime,
    /// The UTC offset of the user's zone at that time, in minutes (east of
    /// UTC is positive, 0 is UTC). The file shows local time and is named
    /// with the local date, so a morning clip is not filed under yesterday.
    pub offset_minutes: i32,
    /// The selection was cut short when the page was clipped: the quote
    /// ends with a line that says so.
    pub truncated: bool,
}

impl Clip {
    /// A clip with normalised text: the address cleaned ([`clean_url`]),
    /// line breaks become `\n`, control characters other than `\n` and tab
    /// go, the title is trimmed, blank lines around the selection go (a
    /// blank selection is empty), the offset is clamped to what RFC 3339
    /// can write (`-23:59` to `+23:59`), and the time is cut to whole
    /// seconds (clamped so the local time is in the years 0000 to 9999).
    /// Not cut short; see [`Clip::with_truncated`].
    ///
    /// The time and the offset come from the caller, so this stays pure.
    pub fn new(
        url: impl Into<String>,
        title: impl Into<String>,
        selection: impl Into<String>,
        clipped: SystemTime,
        offset_minutes: i32,
    ) -> Self {
        let offset_minutes = offset_minutes.clamp(-MAX_OFFSET_MINUTES, MAX_OFFSET_MINUTES);
        let shift = i64::from(offset_minutes) * 60;
        let secs = to_secs(clipped).clamp(MIN_SECS - shift, MAX_SECS - shift);
        Clip {
            url: clean_url(url.into().trim()).0,
            title: clean_text(&title.into()).trim().to_owned(),
            selection: clean_selection(&selection.into()),
            clipped: from_secs(secs).unwrap_or(clipped),
            offset_minutes,
            truncated: false,
        }
    }

    /// This clip, marked as cut short (or not).
    pub fn with_truncated(mut self, truncated: bool) -> Self {
        self.truncated = truncated;
        self
    }

    /// The page's host without `www.`, a user name or a port; `None` when
    /// the address is not a web page.
    pub fn host(&self) -> Option<&str> {
        host(&self.url)
    }

    /// The day the user's clock showed when the page was clipped,
    /// `YYYY-MM-DD`: the day in the file's name.
    pub fn local_date(&self) -> String {
        format_rfc3339(self.clipped, self.offset_minutes)[..10].to_owned()
    }

    /// The note text: frontmatter, `# title`, the selection as a quote
    /// (none when it is empty) and a link to the page. `\n` line endings,
    /// one trailing newline. A clip cut short ends its quote with a line
    /// that says so.
    ///
    /// Frontmatter strings are always double-quoted, since titles hold `:`,
    /// `#`, quotes and leading dashes that would change plain YAML.
    pub fn to_markdown(&self) -> String {
        let c = self.normalized();
        let mut out = c.head_markdown(None);
        if !c.selection.is_empty() {
            out.push_str(&quote_markdown(&c.selection));
            out.push('\n');
        }
        if c.truncated {
            out.push_str(&format!("> {CUT_LINE}\n"));
        }
        if !c.selection.is_empty() || c.truncated {
            out.push('\n');
        }
        out.push_str(&markdown_link(&c.title, &c.url));
        out.push('\n');
        out
    }

    /// Reads a clip note back. `None` unless the frontmatter has
    /// `type: clip`, an `http`/`https` `url` and a `clipped` time as
    /// [`Clip::to_markdown`] writes it.
    ///
    /// The title is the frontmatter `title`, else (no such key) the `# `
    /// heading at the top of the body.
    /// The selection is the quote right after the heading, so text the
    /// user adds further down is not taken for it.
    pub fn from_markdown(text: &str) -> Option<Clip> {
        let text = text.replace("\r\n", "\n");
        let start = if text.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        };
        let block = frontmatter::find(&text, start)?;
        let fields = frontmatter::scalar_fields(&text[block.inner.clone()]);
        let field = |key: &str| {
            fields
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        if field("type")? != "clip" {
            return None;
        }
        let url = field("url")?.trim();
        if !is_web_url(url) {
            return None;
        }
        let (clipped, offset) = parse_rfc3339(field("clipped")?.trim())?;
        let body: Vec<&str> = text[block.range.end..].split('\n').collect();
        let mut i = 0;
        let skip_blank = |i: &mut usize| {
            while body.get(*i).is_some_and(|l| l.trim().is_empty()) {
                *i += 1;
            }
        };
        skip_blank(&mut i);
        let mut heading = None;
        if let Some(h) = body.get(i).and_then(|l| l.strip_prefix("# ")) {
            heading = Some(unescape(h.trim()));
            i += 1;
            skip_blank(&mut i);
        }
        let mut quote = Vec::new();
        while let Some(line) = body.get(i).and_then(|l| l.strip_prefix('>')) {
            quote.push(line.strip_prefix(' ').unwrap_or(line));
            i += 1;
        }
        // The cut line is written unescaped, which no line of the page's
        // text can be. A post's note has a cut line of its own.
        let truncated = quote
            .last()
            .is_some_and(|line| *line == CUT_LINE || *line == post::POST_CUT_LINE);
        if truncated {
            quote.pop();
        }
        let selection: Vec<String> = quote.iter().map(|line| unescape(line)).collect();
        // An empty `title` stays empty: the heading then shows the host.
        let title = match field("title") {
            Some(t) => t.to_owned(),
            None => heading.unwrap_or_default(),
        };
        Some(Clip::new(url, title, selection.join("\n"), clipped, offset).with_truncated(truncated))
    }

    /// The file name for this clip: `YYYY-MM-DD <title>.md`, the date the
    /// user's clock showed (the instant plus the offset). The title is
    /// cleaned until [`validate_name`] accepts the name; when nothing is
    /// left, the page's host is used instead.
    pub fn file_name(&self) -> String {
        let date = &format_rfc3339(self.clipped, self.offset_minutes)[..10];
        let mut part = name_part(&self.title);
        if part.is_empty() {
            part = name_part(host(&self.url).unwrap_or_default());
        }
        if part.is_empty() {
            part = "clip".to_owned();
        }
        let name = format!("{date} {part}.md");
        // The date prefix rules out device names and leading dots; this
        // only guards against a rule added to `validate_name` later.
        if validate_name(&name).is_ok() {
            name
        } else {
            format!("{date} clip.md")
        }
    }

    /// The start of every clip note: the frontmatter, with `extract: <kind>`
    /// last for a page extract, and the `# title` heading (the host when
    /// there is no title). Ends with a blank line. Expects a clip made by
    /// [`Clip::new`].
    pub(crate) fn head_markdown(&self, extract: Option<&str>) -> String {
        match extract {
            Some(kind) => self.head_with(&[("extract", kind.to_owned())]),
            None => self.head_with(&[]),
        }
    }

    /// [`Clip::head_markdown`] with `keys` after `clipped`, in that order,
    /// each written as `key: value` (the value as given: quoted by the
    /// caller where YAML needs it).
    pub(crate) fn head_with(&self, keys: &[(&str, String)]) -> String {
        let mut out = String::with_capacity(self.title.len() * 3 + self.url.len() + 200);
        out.push_str("---\ntype: clip\n");
        out.push_str(&format!("url: {}\n", yaml_quote(&self.url)));
        out.push_str(&format!("title: {}\n", yaml_quote(&self.title)));
        out.push_str(&format!(
            "clipped: {}\n",
            format_rfc3339(self.clipped, self.offset_minutes)
        ));
        for (key, value) in keys {
            out.push_str(&format!("{key}: {value}\n"));
        }
        out.push_str("---\n\n");
        let heading = one_line(&self.title);
        let heading = if heading.is_empty() {
            host(&self.url).unwrap_or_default().to_owned()
        } else {
            heading
        };
        if !heading.is_empty() {
            // Escaped so a title can not add `#tags`, `[[links]]` or HTML
            // to the note.
            out.push_str(&format!("# {}\n\n", escape(&heading, &TITLE_ESCAPES)));
        }
        out
    }

    fn normalized(&self) -> Clip {
        Clip::new(
            self.url.clone(),
            self.title.clone(),
            self.selection.clone(),
            self.clipped,
            self.offset_minutes,
        )
        .with_truncated(self.truncated)
    }
}

impl Workspace {
    /// Saves `clip` as a new note in [`CLIPS_DIR`] (created when missing)
    /// and returns its path.
    ///
    /// A taken name gets the suffix [`crate::copy_name`] uses for copies
    /// (`... copy.md`, `... copy 2.md`), as everywhere else in the tree.
    /// The name is reserved by creating an empty file, which is then
    /// replaced atomically with the text, so an existing file is never
    /// overwritten and no half-written clip is ever on disk. A URL that is
    /// not `http`/`https` is refused before anything is written.
    pub fn save_clip(&self, clip: &Clip) -> Result<RelPath> {
        if !is_web_url(clip.url.trim()) {
            return Err(FsError::invalid(
                CLIPS_DIR,
                "only http and https pages can be clipped",
            ));
        }
        self.save_in_clips(&clip.file_name(), clip.to_markdown())
    }

    /// Writes `text` as a new note named `base` in [`CLIPS_DIR`] (created
    /// when missing), the way [`Workspace::save_clip`] does: a taken name
    /// gets a copy suffix, nothing is overwritten and no half-written note
    /// is left on disk.
    pub(crate) fn save_in_clips(&self, base: &str, text: String) -> Result<RelPath> {
        let file = TextFile::new(text);
        match self.create_dir("", CLIPS_DIR) {
            Ok(_) | Err(FsError::AlreadyExists(_)) => {}
            Err(e) => return Err(e),
        }
        let mut reserved = None;
        for n in 0..MAX_COPY_ATTEMPTS {
            let name = if n == 0 {
                base.to_owned()
            } else {
                copy_name(base, n, false)
            };
            match self.create_file(CLIPS_DIR, &name) {
                Ok(rel) => {
                    reserved = Some(rel);
                    break;
                }
                Err(FsError::AlreadyExists(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        let rel = reserved.ok_or_else(|| {
            FsError::AlreadyExists(format!(
                "{CLIPS_DIR}/{}",
                copy_name(base, MAX_COPY_ATTEMPTS, false)
            ))
        })?;
        let empty = TextFile::new("").stamp;
        if let Err(e) = self.write_text(&rel, &file, Some(&empty)) {
            // Remove the placeholder, but only while it is still the empty
            // file this call made.
            if let Ok(Some(now)) = self.stamp(&rel)
                && now.same_content(&empty)
                && let Ok(abs) = self.resolve(rel.as_str())
            {
                let _ = fs::remove_file(abs);
            }
            return Err(e);
        }
        Ok(rel)
    }
}

/// True for an `http://` or `https://` address with a host and without
/// whitespace or control characters.
pub(crate) fn is_web_url(url: &str) -> bool {
    !url.chars().any(|c| c.is_whitespace() || c.is_control()) && host(url).is_some()
}

/// The host of an `http`/`https` address, without `www.`, a user name or
/// a port. `None` for anything else.
pub(crate) fn host(url: &str) -> Option<&str> {
    let scheme = |s: &str| {
        url.as_bytes()
            .get(..s.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(s.as_bytes()))
    };
    // The prefixes are ASCII, so slicing after them is on a char boundary.
    let rest = if scheme("https://") {
        &url[8..]
    } else if scheme("http://") {
        &url[7..]
    } else {
        return None;
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    let hostport = authority.rsplit('@').next()?;
    let host = if hostport.starts_with('[') {
        &hostport[..=hostport.find(']')?]
    } else {
        hostport.split(':').next()?
    };
    let host = host.strip_prefix("www.").unwrap_or(host);
    (!host.is_empty()).then_some(host)
}

/// Unified line breaks; control characters other than `\n` and tab, and
/// bidi overrides (which can disguise text), removed.
pub(crate) fn clean_text(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|&c| (c == '\n' || c == '\t' || !c.is_control()) && !is_bidi_control(c))
        .collect()
}

fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// [`clean_text`] without blank lines at the start and whitespace at the
/// end; empty if it is all whitespace. Indentation of the first line stays.
fn clean_selection(s: &str) -> String {
    let s = clean_text(s);
    let end = s.trim_end().len();
    let mut start = 0;
    // Whole blank lines only; the last piece is not blank (trimmed above).
    for line in s[..end].split_inclusive('\n') {
        if !line.ends_with('\n') || !line.trim().is_empty() {
            break;
        }
        start += line.len();
    }
    s[start..end].to_owned()
}

/// Whitespace runs (line breaks and tabs too) as one space, trimmed.
pub(crate) fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A YAML double-quoted string that the frontmatter reader unquotes back.
fn yaml_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `[title](url)`, as the note and the clipboard form write it: the title
/// on one line with brackets, `<` and `#` escaped; the URL stands in for an
/// empty title. Parentheses, angle brackets and spaces in the URL are
/// percent-encoded so they can not end the link early.
pub fn markdown_link(title: &str, url: &str) -> String {
    let title = one_line(title);
    let label = if title.is_empty() { url } else { &title };
    let text = escape(label, &TITLE_ESCAPES);
    let dest = url
        .replace('(', "%28")
        .replace(')', "%29")
        .replace('<', "%3C")
        .replace('>', "%3E")
        .replace(' ', "%20");
    format!("[{text}]({dest})")
}

/// `text` as a Markdown quote, one `> ` line per line (an empty line is a
/// bare `>`), no trailing newline. The text is data: each line has the
/// characters escaped that could start an image, a link, a wikilink, raw
/// HTML, a tag or a table. Obsidian and other readers show the escaped
/// characters as they were.
pub fn quote_markdown(text: &str) -> String {
    text.split('\n').map(quote_line).collect::<Vec<_>>().join("\n")
}

fn quote_line(line: &str) -> String {
    if line.is_empty() {
        ">".to_owned()
    } else {
        format!("> {}", escape(line, &QUOTE_ESCAPES))
    }
}

/// A web address without what should not be kept in a note: the user name
/// and password, the fragment unless it is a plain anchor (`#usage`) or a
/// media time (`#t=1m30s`), and the query parameters that carry sign-ins,
/// keys or signatures (`token`, `code`, `X-Amz-Signature`, ...) or
/// tracking (`utm_*`, `fbclid`, `gclid`, `igshid`), by name, ignoring case.
/// The rest is kept as it was. The second value says whether anything was
/// removed.
///
/// Anything that is not an `http` or `https` address comes back as it is.
pub fn clean_url(url: &str) -> (String, bool) {
    let Some(UrlParts {
        scheme,
        authority,
        path,
        query,
        fragment,
    }) = split_url(url)
    else {
        return (url.to_owned(), false);
    };
    let mut removed = false;
    let host = match authority.rsplit_once('@') {
        Some((_, host)) => {
            removed = true;
            host
        }
        None => authority,
    };
    let mut out = format!("{scheme}://{host}{path}");
    if let Some(query) = query {
        let kept: Vec<&str> = query.split('&').filter(|param| !is_dropped_param(param)).collect();
        if kept.len() < query.split('&').count() {
            removed = true;
        }
        if !kept.is_empty() {
            out.push('?');
            out.push_str(&kept.join("&"));
        }
    }
    if let Some(fragment) = fragment {
        if is_plain_anchor(fragment) || is_media_time(fragment) {
            out.push('#');
            out.push_str(fragment);
        } else {
            removed = true;
        }
    }
    (out, removed)
}

/// The parts of an `http` or `https` address, as written: `scheme://`
/// `authority` `path` `?query` `#fragment`. Joined back in that order they
/// are the address again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UrlParts<'a> {
    pub scheme: &'a str,
    /// The user name and password with their `@`, the host and the port.
    pub authority: &'a str,
    /// From the first `/` after the authority, or empty.
    pub path: &'a str,
    /// After the `?`; `Some("")` for an address that ends with `?`.
    pub query: Option<&'a str>,
    /// After the `#`.
    pub fragment: Option<&'a str>,
}

impl UrlParts<'_> {
    /// The address with `query` in place of its own.
    pub(crate) fn with_query(&self, query: Option<&str>) -> String {
        let mut out = format!("{}://{}{}", self.scheme, self.authority, self.path);
        if let Some(query) = query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = self.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }
}

/// An `http` or `https` address cut into its parts; `None` for anything
/// else.
pub(crate) fn split_url(url: &str) -> Option<UrlParts<'_>> {
    let scheme_end = url.find("://")?;
    let scheme = &url[..scheme_end];
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let rest = &url[scheme_end + 3..];
    let (rest, fragment) = match rest.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (rest, None),
    };
    let (before_query, query) = match rest.split_once('?') {
        Some((before, query)) => (before, Some(query)),
        None => (rest, None),
    };
    let (authority, path) = match before_query.find('/') {
        Some(at) => before_query.split_at(at),
        None => (before_query, ""),
    };
    Some(UrlParts {
        scheme,
        authority,
        path,
        query,
        fragment,
    })
}

/// The name of a query parameter (`name=value`), percent-decoded and in
/// lower case, as the rules here compare it.
pub(crate) fn param_name(param: &str) -> String {
    let name = param.split('=').next().unwrap_or_default();
    percent_decode(name).to_ascii_lowercase()
}

/// Whether a parameter name (as [`param_name`] gives it) carries a sign-in,
/// a key or a signature.
pub(crate) fn is_secret_param(name: &str) -> bool {
    SECRET_PARAMS.contains(&name) || SECRET_PARAM_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// Whether an `http` or `https` address carries what [`clean_url`] would
/// take out to keep a sign-in safe: a user name and password, a parameter
/// that carries a sign-in, a key or a signature, or a fragment that holds
/// one (`#access_token=...`, a signed token, a long key). Tracking alone
/// does not count.
pub(crate) fn carries_secret(url: &str) -> bool {
    let Some(parts) = split_url(url) else {
        return false;
    };
    if parts.authority.contains('@') {
        return true;
    }
    let secret_query = |query: &str| {
        query
            .split('&')
            .any(|param| param.contains('=') && is_secret_param(&param_name(param)))
    };
    if parts.query.is_some_and(secret_query) {
        return true;
    }
    parts.fragment.is_some_and(|fragment| {
        let decoded = percent_decode(fragment);
        secret_query(fragment)
            || decoded.starts_with("eyJ")
            || longest_alphanumeric_run(&decoded) >= KEY_RUN_CHARS
    })
}

/// Whether a query parameter (`name=value`) is one [`clean_url`] drops.
/// The name is compared percent-decoded, so `access%5Ftoken` goes too.
fn is_dropped_param(param: &str) -> bool {
    let name = param_name(param);
    is_secret_param(&name)
        || TRACKING_PARAMS.contains(&name.as_str())
        || TRACKING_PARAM_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// A fragment that only names a place in the page: short, letters, digits
/// and `-_.~%:` (non-ASCII letters too), and no long run that looks like a
/// key or a token (`eyJ...` is how a signed token starts).
fn is_plain_anchor(fragment: &str) -> bool {
    let decoded = percent_decode(fragment);
    !fragment.is_empty()
        && fragment.chars().count() <= MAX_ANCHOR_CHARS
        && fragment
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '%' | ':'))
        && !decoded.starts_with("eyJ")
        && longest_alphanumeric_run(&decoded) < KEY_RUN_CHARS
}

/// `t=` and a time as media fragments write it: `t=90`, `t=1m30s`,
/// `t=10,20`, `t=npt:1:30`.
fn is_media_time(fragment: &str) -> bool {
    let Some(time) = fragment.strip_prefix("t=") else {
        return false;
    };
    let time = time.strip_prefix("npt:").unwrap_or(time);
    !time.is_empty()
        && time.len() <= 24
        && time
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ':' | 'h' | 'm' | 's'))
}

fn longest_alphanumeric_run(s: &str) -> usize {
    let (mut longest, mut run) = (0, 0);
    for c in s.chars() {
        run = if c.is_ascii_alphanumeric() { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    longest
}

/// `%XX` escapes decoded; anything that is not one, or does not make
/// UTF-8, is kept as written.
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(hi), Some(lo)) = (
                bytes.get(i + 1).copied().and_then(hex),
                bytes.get(i + 2).copied().and_then(hex),
            )
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// `s` with a backslash before each of `chars`.
pub(crate) fn escape(s: &str, chars: &[char]) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if chars.contains(&c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Markdown backslash escapes (`\` before ASCII punctuation) removed.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&next) = chars.peek()
            && next.is_ascii_punctuation()
        {
            out.push(next);
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// The title part of a file name: characters Windows forbids, control
/// characters, and `# ^ [ ]` (they break `[[...]]` links) removed,
/// whitespace collapsed, at most about 80 characters, no trailing dots or
/// spaces.
fn name_part(title: &str) -> String {
    let kept: String = title
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|&c| {
            !c.is_control()
                && !is_bidi_control(c)
                && !matches!(
                    c,
                    '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*' | '#' | '^' | '[' | ']'
                )
        })
        .collect();
    let mut out = String::new();
    let mut used = 0;
    for (n, c) in one_line(&kept).chars().enumerate() {
        let len = name_len(c.encode_utf8(&mut [0; 4]));
        if n == MAX_NAME_TITLE_CHARS || used + len > MAX_NAME_TITLE_UNITS {
            break;
        }
        out.push(c);
        used += len;
    }
    out.trim_end_matches(['.', ' ']).to_owned()
}

/// Whole seconds since the epoch (rounded down), clamped to what RFC 3339
/// can write.
fn to_secs(t: SystemTime) -> i64 {
    let secs = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        Err(e) => {
            let d = e.duration();
            let whole = i64::try_from(d.as_secs()).unwrap_or(i64::MAX);
            -whole.saturating_add(i64::from(d.subsec_nanos() > 0))
        }
    };
    secs.clamp(MIN_SECS, MAX_SECS)
}

/// `None` when the platform can not hold the time (Windows starts in 1601).
fn from_secs(secs: i64) -> Option<SystemTime> {
    if secs >= 0 {
        UNIX_EPOCH.checked_add(Duration::from_secs(secs.unsigned_abs()))
    } else {
        UNIX_EPOCH.checked_sub(Duration::from_secs(secs.unsigned_abs()))
    }
}

/// Local time with its offset, whole seconds: `2026-11-29T17:42:00+10:30`,
/// or `2026-11-29T07:12:00Z` for offset 0.
fn format_rfc3339(t: SystemTime, offset_minutes: i32) -> String {
    let offset = offset_minutes.clamp(-MAX_OFFSET_MINUTES, MAX_OFFSET_MINUTES);
    let secs = (to_secs(t) + i64::from(offset) * 60).clamp(MIN_SECS, MAX_SECS);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    let zone = if offset == 0 {
        "Z".to_owned()
    } else {
        let sign = if offset < 0 { '-' } else { '+' };
        let abs = offset.unsigned_abs();
        format!("{sign}{:02}:{:02}", abs / 60, abs % 60)
    };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}{zone}",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

/// Reads exactly the forms [`format_rfc3339`] writes: the instant and the
/// offset in minutes. `+00:00` and `-00:00` read as offset 0.
fn parse_rfc3339(s: &str) -> Option<(SystemTime, i32)> {
    let b = s.as_bytes();
    if !(b.len() == 20 || b.len() == 25)
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let part = s.get(r)?;
        if part.bytes().all(|c| c.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hh, mm, ss) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    let offset = match (b.len(), b[19]) {
        (20, b'Z') => 0,
        (25, sign @ (b'+' | b'-')) if b[22] == b':' => {
            let (oh, om) = (num(20..22)?, num(23..25)?);
            if oh > 23 || om > 59 {
                return None;
            }
            let minutes = oh * 60 + om;
            if sign == b'-' { -minutes } else { minutes }
        }
        _ => return None,
    };
    let local = days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss;
    let instant = from_secs(local - offset * 60)?;
    Some((instant, i32::try_from(offset).ok()?))
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Year, month and day of a day count since 1970-01-01 (proleptic
/// Gregorian; Howard Hinnant's `civil_from_days`).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// The inverse of [`civil_from_days`].
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests;
