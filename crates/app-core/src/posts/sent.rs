//! Where a post went: the time it is set to go out (`scheduled:`) and the
//! ids a scheduling service gave it (`postiz:`), written into its
//! frontmatter once the service accepted it, together with its status and
//! day.
//!
//! ```markdown
//! ---
//! type: post
//! title: Launch teaser
//! status: scheduled
//! date: 2026-12-05
//! platforms: [x, threads]
//! scheduled: 2026-12-05T10:00:00+09:00
//! postiz: [cm4ean69r0003w8w1cdomox9n, cm4eap2x10004w8w1cdomox9n]
//! ---
//! ```
//!
//! `scheduled` is the local time with its offset (RFC 3339): it reads as the
//! user's clock and still names one moment. A post sent at once keeps the
//! time it was sent. Both keys are plain frontmatter that the rest of the
//! post's reader does not know, so editing the post keeps them where they
//! are. Nothing here talks to a service: the app does, and records here only
//! what the service accepted.

use std::ops::Range;

use super::{Day, Post, PostFile, PostStatus, parse_list, yaml_list_item, yaml_quote};
use crate::error::{FsError, Result};
use crate::notes::frontmatter;
use crate::path::RelPath;
use crate::workspace::Workspace;

/// The key of the time the post goes (or went) out.
const SCHEDULED: &str = "scheduled";
/// The key of the ids the scheduling service gave the post.
const POSTIZ: &str = "postiz";
/// Longest id kept; a longer one is not an id.
const MAX_ID_CHARS: usize = 200;
/// Most ids kept: one per channel.
const MAX_IDS: usize = 64;

/// What a post file says about where the post went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    /// `scheduled:` as written: `2026-12-05T10:00:00+09:00`.
    pub scheduled: Option<String>,
    /// `postiz:` ids, in the order written.
    pub postiz: Vec<String>,
}

impl Sent {
    /// Whether the post went to the service at all.
    pub fn is_sent(&self) -> bool {
        !self.postiz.is_empty()
    }
}

/// The record in a post file's text; empty for a file without
/// frontmatter. Never panics.
pub fn read_sent(text: &str) -> Sent {
    let text = text.replace("\r\n", "\n");
    let start = if text.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let Some(block) = frontmatter::find(&text, start) else {
        return Sent::default();
    };
    let inner = block.inner;
    let scheduled = frontmatter::scalar_fields(&text[inner.clone()])
        .into_iter()
        .find(|(key, _)| key == SCHEDULED)
        .map(|(_, value)| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let postiz = key_span(&text, inner, POSTIZ)
        .map(|range| clean_ids(parse_list(&text[range])))
        .unwrap_or_default();
    Sent { scheduled, postiz }
}

impl PostFile {
    /// What the file says about where the post went.
    pub fn sent(&self) -> Sent {
        read_sent(&self.text)
    }

    /// The file's text with `post`'s values (as [`PostFile::render`]) and
    /// `sent` as its record: the two keys are rewritten in their place,
    /// added at the end of the frontmatter when missing, and taken out when
    /// `sent` leaves them empty. Nothing else changes.
    pub fn render_sent(&self, post: &Post, sent: &Sent, platforms: &[(&str, &str)]) -> String {
        with_sent(&self.render(post, platforms), sent)
    }
}

impl Workspace {
    /// Records where the post at `path` went: its status, its day (`None`
    /// leaves the day as it is) and `sent` (see [`PostFile::render_sent`]).
    /// Only those lines of the file change. Returns the post as saved.
    ///
    /// Refused (`InvalidOperation`) when the file is not a post; a change
    /// made on disk between the read and the save is not overwritten
    /// ([`FsError::Conflict`]). The file keeps its line ends and BOM.
    pub fn set_post_sent(
        &self,
        path: &RelPath,
        status: PostStatus,
        day: Option<Day>,
        sent: &Sent,
        platforms: &[(&str, &str)],
    ) -> Result<Post> {
        let file = self.read_text(path)?;
        let parsed = PostFile::parse(&file.text, platforms)
            .ok_or_else(|| FsError::invalid(path.label(), "the file is not a post"))?;
        let mut post = parsed.post().clone();
        post.status = status;
        if let Some(day) = day {
            post.date = Some(day);
        }
        let mut out = file.clone();
        out.text = parsed.render_sent(&post, sent, platforms);
        self.write_text(path, &out, Some(&file.stamp))?;
        Ok(post)
    }
}

/// `text` (with `\n` line breaks, starting with frontmatter) with the two
/// keys of `sent` set. A text without frontmatter is returned as it is.
fn with_sent(text: &str, sent: &Sent) -> String {
    let start = if text.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let Some(block) = frontmatter::find(text, start) else {
        return text.to_owned();
    };
    let ids = clean_ids(sent.postiz.clone());
    let scheduled = sent
        .scheduled
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("{SCHEDULED}: {}\n", time_scalar(value)));
    let postiz = (!ids.is_empty()).then(|| {
        let items: Vec<String> = ids.iter().map(|id| yaml_list_item(id)).collect();
        format!("{POSTIZ}: [{}]\n", items.join(", "))
    });

    let inner = block.inner.clone();
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut append = String::new();
    for (key, line) in [(SCHEDULED, scheduled), (POSTIZ, postiz)] {
        match (key_span(text, inner.clone(), key), line) {
            (Some(range), Some(line)) => {
                if text[range.clone()] != line {
                    edits.push((range, line));
                }
            }
            (Some(range), None) => edits.push((range, String::new())),
            (None, Some(line)) => append.push_str(&line),
            (None, None) => {}
        }
    }
    if !append.is_empty() {
        // The last line of the frontmatter may lack its line break only
        // when it is empty; keys go after it.
        edits.push((inner.end..inner.end, append));
    }
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = String::with_capacity(text.len() + 96);
    let mut at = 0;
    for (range, line) in edits {
        out.push_str(&text[at..range.start]);
        out.push_str(&line);
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}

/// The time as a YAML scalar: plain when it is a date-time made of digits
/// and `-:T+.Z` (YAML reads it as a timestamp, Obsidian as a date-time),
/// else double-quoted.
fn time_scalar(value: &str) -> String {
    let plain = value.starts_with(|c: char| c.is_ascii_digit())
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ':' | 'T' | '+' | '.' | 'Z'));
    if plain { value.to_owned() } else { yaml_quote(value) }
}

/// Ids as kept: trimmed, without control characters, not empty, not too
/// long, each once, at most [`MAX_IDS`].
fn clean_ids(ids: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        let id = id.trim();
        if id.is_empty() || id.chars().count() > MAX_ID_CHARS || id.chars().any(char::is_control) {
            continue;
        }
        if !out.iter().any(|kept| kept == id) && out.len() < MAX_IDS {
            out.push(id.to_owned());
        }
    }
    out
}

/// The lines of the first top-level `name:` key in the frontmatter lines
/// `inner`, with the lines that continue it (indented lines and `- item`
/// lines), each with its line break.
fn key_span(text: &str, inner: Range<usize>, name: &str) -> Option<Range<usize>> {
    let mut found: Option<usize> = None;
    let mut at = inner.start;
    while at < inner.end {
        let end = text[at..inner.end].find('\n').map_or(inner.end, |i| at + i + 1);
        let line = text[at..end].trim_end_matches('\n');
        let continues = line.starts_with([' ', '\t']) || line == "-" || line.starts_with("- ");
        match found {
            Some(start) if !continues => return Some(start..at),
            Some(_) => {}
            None => {
                if !line.starts_with(['#', ' ', '\t', '-'])
                    && let Some((key, rest)) = line.split_once(':')
                    && (rest.is_empty() || rest.starts_with([' ', '\t']))
                    && key.trim() == name
                {
                    found = Some(at);
                }
            }
        }
        at = end;
    }
    found.map(|start| start..inner.end)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const PLATFORMS: &[(&str, &str)] = &[("x", "X"), ("threads", "Threads")];

    const POST: &str = "---
type: post
title: Launch teaser
status: ready
date: 2026-12-05
platforms: [x, threads]
campaign: winter
---
The text.
";

    fn sent(time: &str, ids: &[&str]) -> Sent {
        Sent {
            scheduled: (!time.is_empty()).then(|| time.to_owned()),
            postiz: ids.iter().map(|id| (*id).to_owned()).collect(),
        }
    }

    #[test]
    fn a_record_is_added_at_the_end_of_the_frontmatter_and_read_back() {
        let out = with_sent(POST, &sent("2026-12-05T10:00:00+09:00", &["a1", "b2"]));
        assert_eq!(
            out,
            POST.replace(
                "campaign: winter\n",
                "campaign: winter\nscheduled: 2026-12-05T10:00:00+09:00\npostiz: [a1, b2]\n"
            )
        );
        assert_eq!(read_sent(&out), sent("2026-12-05T10:00:00+09:00", &["a1", "b2"]));
        // Nothing there: nothing read.
        assert_eq!(read_sent(POST), Sent::default());
        assert!(!read_sent(POST).is_sent());
        assert_eq!(read_sent("no frontmatter"), Sent::default());
    }

    #[test]
    fn a_record_is_rewritten_in_place_and_taken_out_when_cleared() {
        let text = POST.replace(
            "date: 2026-12-05\n",
            "date: 2026-12-05\npostiz:\n  - old1\n  - old2\nscheduled: \"2026-12-05T09:00:00+09:00\"\n",
        );
        assert_eq!(read_sent(&text), sent("2026-12-05T09:00:00+09:00", &["old1", "old2"]));
        let out = with_sent(&text, &sent("2026-12-06T10:00:00+09:00", &["new"]));
        assert_eq!(
            out,
            POST.replace(
                "date: 2026-12-05\n",
                "date: 2026-12-05\npostiz: [new]\nscheduled: 2026-12-06T10:00:00+09:00\n"
            )
        );
        // Cleared: both lines go; the rest is as it was.
        assert_eq!(with_sent(&out, &Sent::default()), POST);
        // The same record again changes nothing.
        assert_eq!(with_sent(&out, &read_sent(&out)), out);
    }

    #[test]
    fn ids_from_a_service_are_kept_safe() {
        let long = "x".repeat(MAX_ID_CHARS + 1);
        let out = with_sent(POST, &sent("", &[" a ", "a", "", "bad\nid", &long, "has space", "true"]));
        // Repeats, empty, control characters and over-long ids are dropped;
        // what YAML would read as something else is quoted.
        assert!(out.contains("postiz: [a, \"has space\", \"true\"]\n"), "{out}");
        assert_eq!(read_sent(&out).postiz, ["a", "has space", "true"]);
        assert!(!out.contains("scheduled:"));
        // A time that is not plain digits is quoted.
        let odd = with_sent(POST, &sent("soon: maybe", &[]));
        assert!(odd.contains("scheduled: \"soon: maybe\"\n"), "{odd}");
        assert_eq!(read_sent(&odd).scheduled.as_deref(), Some("soon: maybe"));
    }

    #[test]
    fn recording_a_send_rewrites_the_status_the_day_and_the_record_only() {
        let dir = tempfile::tempdir().unwrap();
        let ws = Workspace::open(dir.path()).unwrap();
        fs::create_dir(dir.path().join("posts")).unwrap();
        let path = dir.path().join("posts/a.md");
        let crlf = POST.replace('\n', "\r\n");
        fs::write(&path, &crlf).unwrap();
        let rel = RelPath::new("posts/a.md").unwrap();

        let record = sent("2026-12-07T10:00:00+09:00", &["p1"]);
        let day = Day::parse("2026-12-07");
        let post = ws.set_post_sent(&rel, PostStatus::Scheduled, day, &record, PLATFORMS).unwrap();
        assert_eq!((post.status, post.date), (PostStatus::Scheduled, day));
        let expected = POST
            .replace("status: ready", "status: scheduled")
            .replace("date: 2026-12-05", "date: 2026-12-07")
            .replace(
                "campaign: winter\n",
                "campaign: winter\nscheduled: 2026-12-07T10:00:00+09:00\npostiz: [p1]\n",
            );
        // Line ends kept; unknown keys kept.
        assert_eq!(fs::read_to_string(&path).unwrap(), expected.replace('\n', "\r\n"));
        let file = PostFile::parse(&expected, PLATFORMS).unwrap();
        assert_eq!(file.sent(), record);
        assert_eq!(file.post().status, PostStatus::Scheduled);

        // Unscheduled: back to ready, the day stays, the record goes.
        ws.set_post_sent(&rel, PostStatus::Ready, None, &Sent::default(), PLATFORMS).unwrap();
        let back = POST.replace("date: 2026-12-05", "date: 2026-12-07");
        assert_eq!(fs::read_to_string(&path).unwrap(), back.replace('\n', "\r\n"));

        // A file that is not a post is refused and left alone.
        fs::write(dir.path().join("posts/note.md"), "just a note\n").unwrap();
        let note = RelPath::new("posts/note.md").unwrap();
        assert!(ws.set_post_sent(&note, PostStatus::Posted, None, &record, PLATFORMS).is_err());
        assert_eq!(fs::read_to_string(dir.path().join("posts/note.md")).unwrap(), "just a note\n");
    }

    #[test]
    fn the_scheduled_status_reads_and_writes() {
        assert_eq!(PostStatus::parse(" Scheduled "), Some(PostStatus::Scheduled));
        assert_eq!(PostStatus::Scheduled.id(), "scheduled");
        assert!(PostStatus::ALL.contains(&PostStatus::Scheduled));
        let file = PostFile::parse(&POST.replace("status: ready", "status: scheduled"), PLATFORMS).unwrap();
        assert_eq!(file.post().status, PostStatus::Scheduled);
    }

    #[test]
    fn odd_frontmatter_never_panics() {
        for text in [
            "---\npostiz:\n---\n",
            "---\npostiz: [\n---\n",
            "---\npostiz\n---\n",
            "---\nscheduled:\n---\n",
            "\u{feff}---\npostiz: [a]\n---\n",
            "---\n",
            "",
        ] {
            let read = read_sent(text);
            let _ = with_sent(text, &read);
            let _ = with_sent(text, &sent("2026-12-05T10:00:00Z", &["a"]));
        }
        assert_eq!(read_sent("\u{feff}---\npostiz: [a]\n---\n").postiz, ["a"]);
    }
}
