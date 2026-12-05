//! One post from a social site's timeline as a clip note: what the page's
//! Clip button on that post read (the post's address, its author, its text
//! as shown, its time, its pictures, a quoted post, who reposted it and the
//! counts the page showed).
//!
//! The page sends JSON, and all of it is data: the site's own scripts write
//! the page it was read from. [`PostClip::from_page`] reads it strictly
//! where it matters (the post's address must be a post on X, or nothing is
//! saved) and leniently elsewhere (a field of the wrong shape is left out),
//! with a size limit on the whole and on every field. Every address goes
//! through [`clean_url`]; the text is written the way clips write text, so
//! it can not add an image, a link, HTML, a tag or a table to the note.
//!
//! The note is a clip like any other (`type: clip`, the clip's file name,
//! listed by the Clips view): the address is the post's, the title names
//! the author, the text is the quote, and more frontmatter keys say who
//! wrote it and when (`author`, `posted`) and the post's engagement score
//! from the counts it showed (`score`, X Score's formula, see
//! [`super::score`]). Pure;
//! [`Workspace::save_post_clip`] writes one, unless the folder already
//! holds a clip of that post.

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

use super::score::{EngagementScore, ScoreInput, engagement_score, js_length};
use super::{
    CLIPS_DIR, Clip, QUOTE_ESCAPES, TITLE_ESCAPES, clean_text, clean_url, escape, format_rfc3339,
    is_web_url, markdown_link, one_line, parse_rfc3339, quote_markdown, split_url, yaml_quote,
};
use crate::error::{FsError, Result};
use crate::notes::frontmatter;
use crate::path::RelPath;
use crate::workspace::{EntryKind, Workspace};

/// Longest answer of the page that is read at all, in bytes. The page's
/// script keeps far below it (its text is cut at 25,000 characters, which
/// JSON writes in at most six bytes each, twice with a quoted post).
pub const MAX_POST_PAGE_BYTES: usize = 400_000;
/// Most characters of a post's text, and of a quoted post's, kept. More is
/// cut, and the note says the post was cut.
pub const MAX_POST_TEXT_CHARS: usize = 30_000;
/// Most characters of a name kept.
const MAX_NAME_CHARS: usize = 100;
/// Most pictures kept (a post on X holds four).
const MAX_PICTURES: usize = 8;
/// Longest address of a picture kept.
const MAX_URL_CHARS: usize = 2048;
/// A count above this is not one a page shows.
const MAX_COUNT: u64 = 10_000_000_000_000;
/// The longest text length a page may say its post has (the score reads
/// it); a larger one is not taken.
const MAX_TEXT_UNITS: u64 = 1_000_000;
/// Most characters of the text in the note's title.
const TITLE_TEXT_CHARS: usize = 60;
/// Longest handle on X, and longest status number.
const MAX_HANDLE_CHARS: usize = 15;
const MAX_STATUS_DIGITS: usize = 20;
/// Largest note read when looking for a clip of the same post.
const MAX_NOTE_BYTES: u64 = 1024 * 1024;
/// X's post numbers from 2010-11-04 on carry the time they were made: the
/// number shifted right by 22 bits is milliseconds since
/// [`SNOWFLAKE_EPOCH_MS`]. The first such number, and that moment.
const SNOWFLAKE_FIRST: u64 = 29_700_859_247;
const SNOWFLAKE_EPOCH_MS: u64 = 1_288_834_974_657;

/// The last line of a post's quote when the timeline showed only part of
/// it ("Show more"). The page's own lines can not look like it: their `[`
/// is always escaped.
pub(crate) const POST_CUT_LINE: &str = "[The timeline showed only this much of the post.]";

/// The hosts a post's address may have.
const X_HOSTS: [&str; 6] = [
    "x.com",
    "www.x.com",
    "mobile.x.com",
    "twitter.com",
    "www.twitter.com",
    "mobile.twitter.com",
];

/// Who wrote a post (or reposted it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PostAuthor {
    /// The name the page shows; may be empty.
    pub name: String,
    /// The handle without `@`; may be empty only for a reposter whose
    /// handle the page did not show.
    pub handle: String,
}

impl PostAuthor {
    /// `Name (@handle)`, `@handle` without a name, or the name alone.
    pub fn label(&self) -> String {
        match (self.name.is_empty(), self.handle.is_empty()) {
            (false, false) => format!("{} (@{})", self.name, self.handle),
            (true, false) => format!("@{}", self.handle),
            _ => self.name.clone(),
        }
    }
}

/// The post a post quotes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuotedPost {
    /// Its address (`https://x.com/<handle>/status/<id>`), when the page
    /// showed one.
    pub url: Option<String>,
    pub author: PostAuthor,
    pub text: String,
    /// The page showed only part of its text.
    pub cut: bool,
}

/// The counts the page showed under the post when it was clipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PostCounts {
    pub replies: Option<u64>,
    pub reposts: Option<u64>,
    pub likes: Option<u64>,
    pub views: Option<u64>,
    pub bookmarks: Option<u64>,
}

impl PostCounts {
    /// `Counts when clipped: 12 replies, 3 reposts, 1 like.`; `None`
    /// without any count.
    fn line(&self) -> Option<String> {
        let parts: Vec<String> = [
            (self.replies, "reply", "replies"),
            (self.reposts, "repost", "reposts"),
            (self.likes, "like", "likes"),
            (self.bookmarks, "bookmark", "bookmarks"),
            (self.views, "view", "views"),
        ]
        .into_iter()
        .filter_map(|(count, one, many)| {
            let count = count?;
            Some(format!("{} {}", thousands(count), if count == 1 { one } else { many }))
        })
        .collect();
        (!parts.is_empty()).then(|| format!("Counts when clipped: {}.", parts.join(", ")))
    }
}

/// One post, ready to be written as a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostClip {
    /// The note as a clip: the post's address, the title that names the
    /// author, the post's text as the selection, when it was clipped, and
    /// whether the timeline cut the text.
    pub page: Clip,
    pub author: PostAuthor,
    /// The post's number on the site (the digits of its address).
    pub status: String,
    /// When it was posted: as the page said, else as the post's number
    /// says (X's numbers since 2010 hold the time).
    pub posted: Option<SystemTime>,
    /// The addresses of its pictures, cleaned.
    pub pictures: Vec<String>,
    /// It holds a video (not fetched).
    pub video: bool,
    pub quote: Option<QuotedPost>,
    /// Who reposted it into the timeline, when the timeline said so.
    pub reposted_by: Option<PostAuthor>,
    pub counts: PostCounts,
    /// The engagement score of the counts the page showed (X Score's
    /// formula); `None` when it showed no count, or the post holds no
    /// text, picture or video.
    pub score: Option<EngagementScore>,
}

/// Why what the page sent made no note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostClipError {
    /// Larger than [`MAX_POST_PAGE_BYTES`].
    TooBig,
    /// Not a JSON object.
    Unreadable,
    /// From a site this app does not read posts of.
    OtherSite,
    /// The post's address is not one of a post on X.
    NotAPost,
}

impl fmt::Display for PostClipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PostClipError::TooBig => "What the page sent was too big to be a post.",
            PostClipError::Unreadable => "What the page sent could not be read.",
            PostClipError::OtherSite => "Posts are only clipped from X for now.",
            PostClipError::NotAPost => "The page did not give the address of a post.",
        })
    }
}

/// What saving a post did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavedPost {
    /// A new note, at this path.
    New(RelPath),
    /// The folder already holds a clip of this post, at this path; nothing
    /// was written.
    Already(RelPath),
}

impl PostClip {
    /// Reads what a page's Clip button on a post sent (JSON) and makes the
    /// note. `clipped` and `offset_minutes` are as for [`Clip::new`].
    ///
    /// Refused: more than [`MAX_POST_PAGE_BYTES`], anything but a JSON
    /// object, a site other than X, and an address that is not `https` on
    /// x.com or twitter.com of the shape `/<handle>/status/<digits>`
    /// (written as `https://x.com/<handle>/status/<digits>`). Everything
    /// else is taken when it has the right shape and left out when not.
    pub fn from_page(
        json: &str,
        clipped: SystemTime,
        offset_minutes: i32,
    ) -> std::result::Result<PostClip, PostClipError> {
        if json.len() > MAX_POST_PAGE_BYTES {
            return Err(PostClipError::TooBig);
        }
        let value: Value = serde_json::from_str(json).map_err(|_| PostClipError::Unreadable)?;
        let object = value.as_object().ok_or(PostClipError::Unreadable)?;
        if object.get("site").and_then(Value::as_str) != Some("x") {
            return Err(PostClipError::OtherSite);
        }
        let (handle, status) = object
            .get("url")
            .and_then(Value::as_str)
            .and_then(x_post)
            .ok_or(PostClipError::NotAPost)?;
        let url = permalink(&handle, &status);
        let author = PostAuthor {
            name: name_field(object, "name"),
            handle,
        };
        let (text, text_cut) = text_field(object, "text");
        let cut = text_cut || bool_field(object, "cut");
        // The time the page carries; without one, the time the post's
        // number holds.
        let posted = object
            .get("time")
            .and_then(Value::as_str)
            .and_then(parse_page_time)
            .or_else(|| snowflake_time(&status));
        let mut pictures: Vec<String> = Vec::new();
        for raw in object.get("images").and_then(Value::as_array).into_iter().flatten() {
            if pictures.len() == MAX_PICTURES {
                break;
            }
            let Some(raw) = raw.as_str().map(str::trim) else {
                continue;
            };
            if raw.chars().count() > MAX_URL_CHARS || !is_https(raw) || !is_web_url(raw) {
                continue;
            }
            let cleaned = clean_url(raw).0;
            if !pictures.contains(&cleaned) {
                pictures.push(cleaned);
            }
        }
        let quote = object.get("quote").and_then(Value::as_object).and_then(quote_field);
        let reposted_by = object.get("repost").and_then(Value::as_object).and_then(|repost| {
            let who = PostAuthor {
                name: name_field(repost, "name"),
                handle: handle_field(repost, "handle"),
            };
            (!who.name.is_empty() || !who.handle.is_empty()).then_some(who)
        });
        let counts = object
            .get("counts")
            .and_then(Value::as_object)
            .map(|counts| PostCounts {
                replies: count_field(counts, "replies"),
                reposts: count_field(counts, "reposts"),
                likes: count_field(counts, "likes"),
                views: count_field(counts, "views"),
                bookmarks: count_field(counts, "bookmarks"),
            })
            .unwrap_or_default();
        let video = bool_field(object, "video");
        let score = post_score(object, &text, &counts, !pictures.is_empty(), video);
        let title = post_title(&author, &text);
        let page = Clip::new(url, title, text, clipped, offset_minutes).with_truncated(cut);
        Ok(PostClip {
            page,
            author,
            status,
            posted,
            pictures,
            video,
            quote,
            reposted_by,
            counts,
            score,
        })
    }

    /// `@handle`, as messages name the post's author.
    pub fn handle_label(&self) -> String {
        format!("@{}", self.author.handle)
    }

    /// The note: the clip's frontmatter with `author`, `posted` and `score`, the
    /// `# title` heading, the text as a quote (ending with a line that
    /// says so when the timeline cut it), who reposted it, the quoted post
    /// as a nested quote with its link, the pictures as a list of links,
    /// whether it has a video, one line of counts, and the link to the
    /// post. `\n` line endings, one trailing newline.
    pub fn to_markdown(&self) -> String {
        let page = &self.page;
        let mut keys = vec![("author", yaml_quote(&self.author.label()))];
        if let Some(posted) = self.posted {
            keys.push(("posted", format_rfc3339(posted, page.offset_minutes)));
        }
        if let Some(score) = self.score {
            keys.push(("score", score.to_string()));
        }
        let mut out = page.head_with(&keys);
        if !page.selection.is_empty() {
            out.push_str(&quote_markdown(&page.selection));
            out.push('\n');
        }
        if page.truncated {
            out.push_str(&format!("> {POST_CUT_LINE}\n"));
        }
        if !page.selection.is_empty() || page.truncated {
            out.push('\n');
        }
        if let Some(who) = &self.reposted_by {
            out.push_str(&format!("Reposted by {}.\n\n", escape(&one_line(&who.label()), &TITLE_ESCAPES)));
        }
        if let Some(quote) = &self.quote {
            out.push_str("Quoting:\n\n");
            let mut lines = Vec::new();
            let who = quote.author.label();
            if !who.is_empty() {
                lines.push(format!("> > {}", escape(&one_line(&who), &QUOTE_ESCAPES)));
            }
            for line in quote.text.split('\n') {
                if line.is_empty() {
                    lines.push("> >".to_owned());
                } else {
                    lines.push(format!("> > {}", escape(line, &QUOTE_ESCAPES)));
                }
            }
            if quote.text.is_empty() {
                lines.pop();
            }
            if quote.cut {
                lines.push(format!("> > {POST_CUT_LINE}"));
            }
            if let Some(url) = &quote.url {
                lines.push(format!("> > {}", markdown_link("The quoted post", url)));
            }
            out.push_str(&lines.join("\n"));
            out.push_str("\n\n");
        }
        if !self.pictures.is_empty() {
            out.push_str("Pictures:\n\n");
            for (i, url) in self.pictures.iter().enumerate() {
                out.push_str(&format!("- {}\n", markdown_link(&format!("Picture {}", i + 1), url)));
            }
            out.push('\n');
        }
        if self.video {
            out.push_str("The post has a video. The video itself was not saved.\n\n");
        }
        if let Some(line) = self.counts.line() {
            out.push_str(&line);
            if let Some(score) = self.score {
                out.push_str(&format!(" Engagement score: {score}."));
            }
            out.push_str("\n\n");
        }
        out.push_str(&markdown_link(&page.title, &page.url));
        out.push('\n');
        out
    }

    /// The note's file name: the clip's, `YYYY-MM-DD <title>.md`.
    pub fn file_name(&self) -> String {
        self.page.file_name()
    }

    /// The `author` and `posted` keys of a post's note, as written: the
    /// author's label and the time with its offset. `None` for a note that
    /// is not a clip of a post.
    pub fn note_keys(text: &str) -> Option<(String, Option<(SystemTime, i32)>)> {
        let fields = clip_fields(text)?;
        let field = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        let author = field("author")?.to_owned();
        let posted = field("posted").and_then(|time| parse_rfc3339(time.trim()));
        Some((author, posted))
    }

    /// The `score` of a post's note, as written; `None` for a note without
    /// one (an older clip, a clip of a page) or one that does not read as a
    /// score.
    pub fn note_score(text: &str) -> Option<EngagementScore> {
        let fields = clip_fields(text)?;
        let (_, value) = fields.iter().find(|(key, _)| key == "score")?;
        EngagementScore::parse(value.trim().trim_matches(|c| c == '"' || c == '\''))
    }

    /// The status number of the post a note clips, when it is a post's note
    /// (a clip with `author` whose address is a post on X).
    pub fn status_of_note(text: &str) -> Option<String> {
        let fields = clip_fields(text)?;
        let field = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        field("author")?;
        x_post(field("url")?.trim()).map(|(_, status)| status)
    }
}

impl Workspace {
    /// Saves `post` as a new note in [`CLIPS_DIR`], the way
    /// [`Workspace::save_clip`] saves a clip (a copy suffix when the name
    /// is taken, never an overwrite), unless a note there already clips
    /// the same post: then nothing is written and that note is named.
    pub fn save_post_clip(&self, post: &PostClip) -> Result<SavedPost> {
        if !is_web_url(post.page.url.trim()) {
            return Err(FsError::invalid(CLIPS_DIR, "only posts on the web can be clipped"));
        }
        if let Some(found) = self.find_post_clip(&post.status)? {
            return Ok(SavedPost::Already(found));
        }
        self.save_in_clips(&post.file_name(), post.to_markdown()).map(SavedPost::New)
    }

    /// The note in [`CLIPS_DIR`] (not in folders below it) that clips the
    /// post `status`, if one does. Notes that can not be read, hidden
    /// ones and ones too big to be a clip are passed over.
    pub fn find_post_clip(&self, status: &str) -> Result<Option<RelPath>> {
        let entries = match self.list_dir(CLIPS_DIR) {
            Ok(entries) => entries,
            Err(FsError::NotFound(_) | FsError::NotADirectory(_)) => return Ok(None),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let is_note = entry.name.to_lowercase().ends_with(".md");
            let small = entry.size.is_some_and(|size| size <= MAX_NOTE_BYTES);
            if entry.kind != EntryKind::File || entry.is_hidden || !is_note || !small {
                continue;
            }
            let Ok(file) = self.read_text(&entry.path) else {
                continue;
            };
            if PostClip::status_of_note(&file.text).as_deref() == Some(status) {
                return Ok(Some(entry.path));
            }
        }
        Ok(None)
    }
}

/// The handle and the status number of a post's address: `https`, on
/// x.com or twitter.com (or their `www.` and `mobile.` hosts), the path
/// `/<handle>/status/<digits>` and nothing after it. `None` otherwise.
pub fn x_post(url: &str) -> Option<(String, String)> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let parts = split_url(url)?;
    if !parts.scheme.eq_ignore_ascii_case("https") || parts.query.is_some() || parts.fragment.is_some() {
        return None;
    }
    let host = parts.authority.to_ascii_lowercase();
    if !X_HOSTS.contains(&host.as_str()) {
        return None;
    }
    let rest = parts.path.strip_prefix('/')?;
    let mut pieces = rest.split('/');
    let (handle, word, status) = (pieces.next()?, pieces.next()?, pieces.next()?);
    if pieces.next().is_some() || word != "status" || !is_handle(handle) {
        return None;
    }
    let digits = !status.is_empty()
        && status.len() <= MAX_STATUS_DIGITS
        && status.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| (handle.to_owned(), status.to_owned()))
}

/// The address a post's note keeps: `https://x.com/<handle>/status/<id>`.
fn permalink(handle: &str, status: &str) -> String {
    format!("https://x.com/{handle}/status/{status}")
}

/// A handle on X: 1 to 15 letters, digits and underscores.
fn is_handle(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_HANDLE_CHARS
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn is_https(url: &str) -> bool {
    url.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://"))
}

/// The note's title: who wrote it, and the start of the text.
fn post_title(author: &PostAuthor, text: &str) -> String {
    let who = author.label();
    let first = text.lines().map(one_line).find(|line| !line.is_empty()).unwrap_or_default();
    if first.is_empty() {
        return who;
    }
    let mut start: String = first.chars().take(TITLE_TEXT_CHARS).collect();
    if first.chars().count() > TITLE_TEXT_CHARS {
        start.truncate(start.trim_end().len());
        start.push('\u{2026}');
    }
    format!("{who}: {start}")
}

/// A name on one line, without control characters, at most
/// [`MAX_NAME_CHARS`]; empty when missing or not a string.
fn name_field(object: &Map<String, Value>, key: &str) -> String {
    let raw = object.get(key).and_then(Value::as_str).unwrap_or_default();
    one_line(&clean_text(raw)).chars().take(MAX_NAME_CHARS).collect()
}

/// A handle as the page gave it (with or without `@`); empty when it is
/// not one.
fn handle_field(object: &Map<String, Value>, key: &str) -> String {
    let raw = object.get(key).and_then(Value::as_str).unwrap_or_default().trim();
    let raw = raw.strip_prefix('@').unwrap_or(raw);
    if is_handle(raw) { raw.to_owned() } else { String::new() }
}

/// A text with its line breaks, without control characters, at most
/// [`MAX_POST_TEXT_CHARS`]; the second value says it was cut.
fn text_field(object: &Map<String, Value>, key: &str) -> (String, bool) {
    let raw = object.get(key).and_then(Value::as_str).unwrap_or_default();
    let cleaned = clean_text(raw);
    let (text, cut) = if cleaned.chars().count() <= MAX_POST_TEXT_CHARS {
        (cleaned, false)
    } else {
        (cleaned.chars().take(MAX_POST_TEXT_CHARS).collect(), true)
    };
    (clean_addresses(&text), cut)
}

/// `text` with every web address in it (a run without spaces that starts
/// with `http://` or `https://`) passed through [`clean_url`]; punctuation
/// that ends the sentence after an address is not part of it, and
/// Japanese punctuation ends it wherever it stands.
fn clean_addresses(text: &str) -> String {
    const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', ')', ']', '}', '"', '\''];
    const ENDS: &[char] = &[
        '\u{3001}', '\u{3002}', '\u{300c}', '\u{300d}', '\u{300e}', '\u{300f}', '\u{ff08}', '\u{ff09}',
        '\u{ff01}', '\u{ff1f}',
    ];
    // ASCII lower case keeps every byte where it was.
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    while let Some(found) = lower[pos..].find("http") {
        let at = pos + found;
        let rest = &lower[at..];
        if !rest.starts_with("http://") && !rest.starts_with("https://") {
            out.push_str(&text[pos..at + 4]);
            pos = at + 4;
            continue;
        }
        out.push_str(&text[pos..at]);
        let after = &text[at..];
        let end = after
            .find(|c: char| c.is_whitespace() || ENDS.contains(&c))
            .unwrap_or(after.len());
        let token = &after[..end];
        let core = token.trim_end_matches(TRAILING);
        out.push_str(&clean_url(core).0);
        out.push_str(&token[core.len()..]);
        pos = at + end;
    }
    out.push_str(&text[pos..]);
    out
}

/// The post's engagement score: from the counts the page showed (none
/// without any), the length of its text as the page measured it for the
/// score (`chars`; else the text's), its pictures (`media`, else the
/// pictures taken), its video and the verified mark (`verified`).
fn post_score(
    object: &Map<String, Value>,
    text: &str,
    counts: &PostCounts,
    pictures: bool,
    video: bool,
) -> Option<EngagementScore> {
    let shown = [counts.replies, counts.reposts, counts.likes, counts.views, counts.bookmarks];
    if shown.iter().all(Option::is_none) {
        return None;
    }
    let text_units = object
        .get("chars")
        .and_then(Value::as_u64)
        .filter(|units| *units <= MAX_TEXT_UNITS)
        .unwrap_or_else(|| js_length(text));
    engagement_score(&ScoreInput {
        text_units,
        likes: counts.likes.unwrap_or(0),
        replies: counts.replies.unwrap_or(0),
        reposts: counts.reposts.unwrap_or(0),
        views: counts.views.unwrap_or(0),
        has_media: pictures || bool_field(object, "media"),
        has_video: video,
        verified: bool_field(object, "verified"),
    })
}

fn bool_field(object: &Map<String, Value>, key: &str) -> bool {
    object.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// A whole, non-negative count no larger than [`MAX_COUNT`].
fn count_field(object: &Map<String, Value>, key: &str) -> Option<u64> {
    object.get(key).and_then(Value::as_u64).filter(|count| *count <= MAX_COUNT)
}

/// The quoted post, when the page gave its text or its address.
fn quote_field(object: &Map<String, Value>) -> Option<QuotedPost> {
    let found = object.get("url").and_then(Value::as_str).and_then(x_post);
    let mut author = PostAuthor {
        name: name_field(object, "name"),
        handle: handle_field(object, "handle"),
    };
    if let Some((handle, _)) = &found {
        author.handle = handle.clone();
    }
    let (text, text_cut) = text_field(object, "text");
    let text = super::clean_selection(&text);
    let url = found.map(|(handle, status)| permalink(&handle, &status));
    if text.is_empty() && url.is_none() {
        return None;
    }
    Some(QuotedPost {
        url,
        author,
        text,
        cut: text_cut || bool_field(object, "cut"),
    })
}

/// The time a page carries in `datetime` (`2026-12-04T01:23:45.000Z`):
/// RFC 3339 with whole seconds or a fraction (dropped).
fn parse_page_time(raw: &str) -> Option<SystemTime> {
    let raw = raw.trim();
    if raw.len() > 40 {
        return None;
    }
    let whole = match raw.get(19..20) {
        Some(".") => {
            let fraction = raw[20..].bytes().take_while(u8::is_ascii_digit).count();
            if fraction == 0 || fraction > 9 {
                return None;
            }
            format!("{}{}", &raw[..19], &raw[20 + fraction..])
        }
        _ => raw.to_owned(),
    };
    parse_rfc3339(&whole).map(|(at, _)| at)
}

/// When a post was made, from its number (see [`SNOWFLAKE_FIRST`]); `None`
/// for an older number.
fn snowflake_time(status: &str) -> Option<SystemTime> {
    let id: u64 = status.parse().ok()?;
    if id < SNOWFLAKE_FIRST {
        return None;
    }
    let ms = (id >> 22).checked_add(SNOWFLAKE_EPOCH_MS)?;
    // Whole seconds, as every time of a note.
    UNIX_EPOCH.checked_add(Duration::from_secs(ms / 1000))
}

/// The frontmatter fields of a clip note; `None` when it is not one.
fn clip_fields(text: &str) -> Option<Vec<(String, String)>> {
    let text = text.replace("\r\n", "\n");
    let start = if text.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let block = frontmatter::find(&text, start)?;
    let fields = frontmatter::scalar_fields(&text[block.inner.clone()]);
    let is_clip = fields.iter().any(|(k, v)| k == "type" && v.trim() == "clip");
    is_clip.then_some(fields)
}

/// `1234567` as `1,234,567`.
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests;
