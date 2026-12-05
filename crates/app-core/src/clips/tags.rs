//! Labels on clip notes: the `tags` key of the note's frontmatter, in the
//! forms Obsidian reads, written back in the form the note had.
//!
//! The forms: a list on one line (`tags: [idea, competitor]`, the form a
//! new key gets), a list on several lines (`tags:` then `  - idea` lines,
//! with or without the indent), a single string (`tags: idea` or
//! `tags: idea, competitor`), and no value (`tags:`). A `#` before a tag
//! is read past. [`set_tags`] changes the lines of that one key and
//! nothing else of the file: every other key, line and byte stays as it
//! was. A note whose frontmatter is not one of these (no closing line, two
//! `tags` keys, a tag that is not one, a mapping, a YAML anchor) is
//! refused, so it is never written.
//!
//! [`Workspace::set_clip_tags`] applies a change to one note on disk,
//! refusing to write over a change made meanwhile.

use std::fmt;
use std::ops::Range;

use crate::error::{FsError, Result};
use crate::notes::frontmatter;
use crate::path::RelPath;
use crate::workspace::Workspace;

/// Longest label taken, in characters.
pub const MAX_LABEL_CHARS: usize = 60;
/// Most labels on one note.
pub const MAX_LABELS: usize = 50;

/// Why a note's labels can not be read, so it is not written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagsError {
    /// The note has no frontmatter (or one without its closing line).
    NoFrontmatter,
    /// The `tags` key is not in a form read here; the reason.
    Unreadable(&'static str),
}

impl TagsError {
    /// Why the note was not written, as a sentence part.
    pub fn reason(&self) -> &'static str {
        match self {
            TagsError::NoFrontmatter => "the note has no frontmatter to keep labels in",
            TagsError::Unreadable(_) => "its tags are written in a way this app does not change, so it was left as it is",
        }
    }
}

impl fmt::Display for TagsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TagsError::NoFrontmatter => f.write_str("the note has no frontmatter to keep labels in"),
            TagsError::Unreadable(why) => write!(f, "its tags could not be read ({why}), so the note was left as it is"),
        }
    }
}

/// How the note writes its `tags`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Form {
    /// `tags: [a, b]`.
    Inline,
    /// `tags:` and one `- a` line per tag, each after `indent`.
    Block { indent: String },
    /// `tags: a` or `tags: a, b`.
    Scalar,
    /// No `tags` key.
    Absent,
}

/// The labels of a note and where its `tags` key is.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Found {
    tags: Vec<String>,
    form: Form,
    /// The bytes of the key's lines (through the last line break), or the
    /// place to add the key (the start of the closing line).
    span: Range<usize>,
    /// The line break the note uses.
    newline: &'static str,
}

/// A label as Obsidian takes a tag: letters, digits, `_`, `-` and `/`, at
/// least one that is not a digit.
pub fn is_label(label: &str) -> bool {
    !label.is_empty()
        && label.chars().count() <= MAX_LABEL_CHARS
        && label.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
        && label.chars().any(|c| !c.is_numeric())
}

/// What the user typed as a new label, made one: trimmed, without a
/// leading `#`, spaces as `-`. `Err` says why it is not one.
pub fn clean_label(typed: &str) -> std::result::Result<String, &'static str> {
    let label = typed.trim().trim_start_matches('#').trim();
    let label: String = label.split_whitespace().collect::<Vec<_>>().join("-");
    if label.is_empty() {
        return Err("Type a label.");
    }
    if label.chars().count() > MAX_LABEL_CHARS {
        return Err("A label is at most 60 characters.");
    }
    if label.chars().all(|c| c.is_numeric() || matches!(c, '_' | '-' | '/')) {
        return Err("A label needs a letter.");
    }
    if !is_label(&label) {
        return Err("A label holds letters, digits, -, _ and / only.");
    }
    Ok(label)
}

/// The labels of a note, as its `tags` key holds them, in order, each
/// once. A note without the key has none.
pub fn read_tags(text: &str) -> std::result::Result<Vec<String>, TagsError> {
    find(text).map(|found| found.tags)
}

/// The note with `tags` as its labels, written in the form the note had
/// (a new key as `tags: [a, b]` at the end of the frontmatter); the rest
/// of the text is not changed. The same text when nothing changes.
pub fn set_tags(text: &str, tags: &[String]) -> std::result::Result<String, TagsError> {
    let found = find(text)?;
    if found.tags == tags {
        return Ok(text.to_owned());
    }
    if tags.iter().any(|tag| !is_label(tag)) || tags.len() > MAX_LABELS {
        return Err(TagsError::Unreadable("a label that is not one"));
    }
    let nl = found.newline;
    let inline = || format!("tags: [{}]{nl}", tags.join(", "));
    let entry = match &found.form {
        Form::Absent if tags.is_empty() => return Ok(text.to_owned()),
        Form::Absent | Form::Inline => inline(),
        _ if tags.is_empty() => format!("tags: []{nl}"),
        Form::Scalar => format!("tags: {}{nl}", tags.join(", ")),
        Form::Block { indent } => {
            let mut out = format!("tags:{nl}");
            for tag in tags {
                out.push_str(&format!("{indent}- {tag}{nl}"));
            }
            out
        }
    };
    let mut out = String::with_capacity(text.len() + entry.len());
    out.push_str(&text[..found.span.start]);
    out.push_str(&entry);
    out.push_str(&text[found.span.end..]);
    Ok(out)
}

/// The line (from 0) where the note's frontmatter closes (its `---`), or
/// `None` without one.
pub fn frontmatter_close_line(text: &str) -> Option<usize> {
    let start = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    let block = frontmatter::find(text, start)?;
    Some(text[..block.inner.end].matches('\n').count())
}

fn find(text: &str) -> std::result::Result<Found, TagsError> {
    let start = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    let block = frontmatter::find(text, start).ok_or(TagsError::NoFrontmatter)?;
    let newline = if text[block.range.clone()].contains("\r\n") { "\r\n" } else { "\n" };
    // The lines of the frontmatter, with where each starts and ends
    // (through its line break).
    let mut lines: Vec<(usize, usize)> = Vec::new();
    let mut at = block.inner.start;
    while at < block.inner.end {
        let end = text[at..block.inner.end].find('\n').map_or(block.inner.end, |i| at + i + 1);
        lines.push((at, end));
        at = end;
    }
    let content = |(from, to): (usize, usize)| text[from..to].trim_end_matches(['\n', '\r']);
    let mut found: Option<Found> = None;
    let mut i = 0;
    while i < lines.len() {
        let line = content(lines[i]);
        i += 1;
        if line.is_empty() || line.starts_with([' ', '\t', '#', '-']) {
            continue;
        }
        let Some(rest) = tags_value(line) else {
            continue;
        };
        if found.is_some() {
            return Err(TagsError::Unreadable("two tags keys"));
        }
        let from = lines[i - 1].0;
        // `tags: #a #b` is a comment to YAML: what it means is not known.
        if rest.trim_start().starts_with('#') {
            return Err(TagsError::Unreadable("a value YAML reads as a comment"));
        }
        let value = strip_comment(rest).trim();
        let (tags, form, to) = if value.is_empty() {
            // A list on the lines below, or no value.
            let mut items = Vec::new();
            let mut indent: Option<String> = None;
            let mut to = lines[i - 1].1;
            while i < lines.len() {
                let item_line = content(lines[i]);
                let trimmed = item_line.trim_start();
                let Some(item) = trimmed.strip_prefix("- ").or_else(|| (trimmed == "-").then_some("")) else {
                    break;
                };
                let own = &item_line[..item_line.len() - trimmed.len()];
                if indent.as_deref().is_some_and(|indent| indent != own) {
                    return Err(TagsError::Unreadable("list items at different indents"));
                }
                indent.get_or_insert_with(|| own.to_owned());
                items.push(unquote(strip_comment(item).trim())?);
                to = lines[i].1;
                i += 1;
            }
            let form = Form::Block { indent: indent.unwrap_or_else(|| "  ".to_owned()) };
            (labels(items.iter().map(String::as_str))?, form, to)
        } else if let Some(inner) = value.strip_prefix('[') {
            let inner = inner.strip_suffix(']').ok_or(TagsError::Unreadable("a list without its ]"))?;
            if inner.contains(['[', ']', '{', '}']) {
                return Err(TagsError::Unreadable("a list inside the list"));
            }
            let items: Vec<String> = inner
                .split(',')
                .map(|item| unquote(item.trim()))
                .collect::<std::result::Result<_, _>>()?;
            let items: Vec<&str> = items.iter().map(String::as_str).filter(|item| !item.is_empty()).collect();
            (labels(items)?, Form::Inline, lines[i - 1].1)
        } else if value.starts_with(['{', '|', '>', '&', '*', '!', '%', '@', '`']) {
            return Err(TagsError::Unreadable("a value of another kind"));
        } else {
            let value = unquote(value)?;
            let words: Vec<&str> = value.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| !w.is_empty()).collect();
            (labels(words)?, Form::Scalar, lines[i - 1].1)
        };
        found = Some(Found { tags, form, span: from..to, newline });
    }
    Ok(found.unwrap_or(Found {
        tags: Vec::new(),
        form: Form::Absent,
        span: block.inner.end..block.inner.end,
        newline,
    }))
}

/// The value after `tags:` on a key line (`tags`, quoted or not), or
/// `None` for another key.
fn tags_value(line: &str) -> Option<&str> {
    for key in ["tags", "\"tags\"", "'tags'"] {
        if let Some(rest) = line.strip_prefix(key) {
            let rest = rest.trim_start_matches([' ', '\t']);
            if let Some(value) = rest.strip_prefix(':')
                && (value.is_empty() || value.starts_with([' ', '\t']))
            {
                return Some(value);
            }
        }
    }
    None
}

/// A value without a ` #comment` after it (a `#` after a space, outside
/// quotes).
fn strip_comment(value: &str) -> &str {
    let bytes = value.as_bytes();
    let mut quote = None;
    for (i, &b) in bytes.iter().enumerate() {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if b == q => quote = None,
            (None, b'#') if i > 0 && matches!(bytes[i - 1], b' ' | b'\t') => return &value[..i],
            _ => {}
        }
    }
    value
}

/// A scalar without its quotes. A quote that does not close is refused.
fn unquote(value: &str) -> std::result::Result<String, TagsError> {
    for q in ['"', '\''] {
        if let Some(inner) = value.strip_prefix(q) {
            let inner = inner.strip_suffix(q).ok_or(TagsError::Unreadable("a quote that does not close"))?;
            return Ok(inner.to_owned());
        }
    }
    Ok(value.to_owned())
}

/// The labels of a list's items: each without a leading `#`, each once,
/// each one Obsidian takes as a tag.
fn labels<'a>(items: impl IntoIterator<Item = &'a str>) -> std::result::Result<Vec<String>, TagsError> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let label = item.trim().trim_start_matches('#');
        if label.is_empty() {
            continue;
        }
        if !is_label(label) {
            return Err(TagsError::Unreadable("a tag that is not one"));
        }
        if !out.iter().any(|known| known == label) {
            out.push(label.to_owned());
        }
        if out.len() > MAX_LABELS {
            return Err(TagsError::Unreadable("too many tags"));
        }
    }
    Ok(out)
}

impl Workspace {
    /// Sets the labels of the note at `path` to what `change` makes of the
    /// ones it has, in the form the note writes them; nothing else of the
    /// file changes. Returns the labels written. Refused, with nothing
    /// written: a note that can not be read, whose frontmatter or tags
    /// are not in a form read here, or that changed on disk meanwhile.
    pub fn set_clip_tags(&self, path: &RelPath, change: impl FnOnce(&[String]) -> Vec<String>) -> Result<Vec<String>> {
        let mut file = self.read_text(path)?;
        let label = path.label();
        let unreadable = |error: TagsError| FsError::invalid(label.clone(), error.reason());
        let now = read_tags(&file.text).map_err(unreadable)?;
        let wanted = change(&now);
        if wanted == now {
            return Ok(now);
        }
        file.text = set_tags(&file.text, &wanted).map_err(unreadable)?;
        let expected = file.stamp.clone();
        self.write_text(path, &file, Some(&expected))?;
        Ok(wanted)
    }
}

#[cfg(test)]
mod tests;
