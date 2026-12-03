//! Saving a page extract from a Browser pane as a clip note in the open
//! folder, and what the status bar and the log say about it.
//!
//! The browser hands over what its script read on the page (JSON), with
//! the page's address and title as the user saw them; app-core's `Extract`
//! is the note it becomes and `Workspace::save_extract` writes it into
//! `clips/`. This file only joins the two. No GPUI; the shell calls it on a
//! background thread.

// The Extract button exists only where the embedded browser does (Windows).
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use app_core::{Clip, Extract, ExtractError, ExtractKind, Workspace};

use crate::clip_io;
use crate::tree_model;

/// The page an extract was read from, as the browser gave it.
#[derive(Clone, Debug)]
pub struct Page {
    pub url: String,
    pub title: String,
    /// Unix time in milliseconds.
    pub at_ms: u64,
    /// The user's UTC offset then, in minutes (see `clip_io`).
    pub offset_minutes: i32,
}

/// What became of an extract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Saved at `path` (inside the folder, `clips/...`).
    Saved {
        path: String,
        kind: ExtractKind,
        count: usize,
        cut: bool,
        /// The page's own address lost sign-in or tracking parts.
        cleaned: bool,
    },
    /// The page had nothing of this kind, or did not load: nothing was
    /// written. The sentence says which.
    Nothing(String),
    /// A sentence saying why nothing could be saved.
    Failed(String),
}

/// The note `json` (the `kind` script's answer on `page`) becomes.
pub fn build(kind: ExtractKind, json: &str, page: &Page) -> Result<Extract, ExtractError> {
    let at = UNIX_EPOCH + Duration::from_millis(page.at_ms);
    let clip = Clip::new(page.url.as_str(), page.title.as_str(), "", at, page.offset_minutes);
    Extract::from_result(kind, json, clip)
}

/// Reads the answer, writes the note and saves it in the folder at `root`.
pub fn save_into(root: &Path, kind: ExtractKind, json: &str, page: &Page) -> Outcome {
    let extract = match build(kind, json, page) {
        Ok(extract) => extract,
        Err(error @ (ExtractError::Nothing(_) | ExtractError::NotLoaded)) => {
            return Outcome::Nothing(format!("{error} Nothing was saved."));
        }
        Err(error) => return Outcome::Failed(error.to_string()),
    };
    let saved = Workspace::open(root).and_then(|folder| folder.save_extract(&extract));
    match saved {
        Ok(path) => Outcome::Saved {
            path: path.as_str().to_string(),
            kind,
            count: extract.count,
            cut: extract.cut,
            cleaned: clip_io::link_is_cleaned(&page.url),
        },
        Err(error) => Outcome::Failed(tree_model::error_text(&error)),
    }
}

/// `1 link`, `2 links`.
fn counted(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// What the status bar and the log say once an extract is saved at `path`.
pub fn saved_message(path: &str, kind: ExtractKind, count: usize, cut: bool, cleaned: bool) -> String {
    let what = match kind {
        ExtractKind::Text => "the page's text".to_string(),
        ExtractKind::Links => counted(count, "link", "links"),
        ExtractKind::Table => counted(count, "table", "tables"),
        ExtractKind::List => counted(count, "item", "items"),
    };
    let mut message = format!("Saved {what} to {path}.");
    if cut {
        message.push_str(" The page gave more than a note keeps, so the rest was left out.");
    }
    if cleaned {
        message.push_str(" The link was cleaned of sign-in and tracking parts.");
    }
    message
}

/// What is said when the browser could not read the page; `reason` is a
/// sentence part from the browser (`the page is still loading`).
pub fn failed_message(reason: &str) -> String {
    let reason = reason.trim().trim_end_matches('.');
    let mut chars = reason.chars();
    let reason = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
        None => "Unknown reason".to_string(),
    };
    format!("Could not extract the page. {reason}.")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// 2026-11-29T07:12:00Z.
    const MS: u64 = 1_795_936_320_345;

    fn page(url: &str) -> Page {
        Page { url: url.to_string(), title: "A page".to_string(), at_ms: MS, offset_minutes: 540 }
    }

    #[test]
    fn an_extract_is_saved_as_a_clip_and_listed() {
        let dir = tempfile::tempdir().unwrap();
        let json = r#"{"k":"links","l":[["One","https://example.com/1"],["Two","https://example.com/2"]]}"#;
        let outcome = save_into(dir.path(), ExtractKind::Links, json, &page("https://example.com/?utm_source=x"));
        let Outcome::Saved { path, kind, count, cut, cleaned } = outcome else {
            panic!("{outcome:?}");
        };
        // Named and dated by the local clock (+09:00).
        assert_eq!(path, "clips/2026-11-29 A page.md");
        assert_eq!((kind, count, cut, cleaned), (ExtractKind::Links, 2, false, true));
        let text = fs::read_to_string(dir.path().join(&path)).unwrap();
        assert!(text.contains("\nclipped: 2026-11-29T16:12:00+09:00\nextract: links\n"), "{text}");
        assert!(text.contains("\n- [One](https://example.com/1)\n- [Two](https://example.com/2)\n"), "{text}");
        // The Clips view lists it, named by its kind.
        let rows = clip_io::scan_clips(dir.path(), &clip_io::ClipScan::default()).unwrap().rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "A page");
        assert_eq!(rows[0].excerpt, "Extracted links");
    }

    #[test]
    fn nothing_to_extract_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let outcome = save_into(dir.path(), ExtractKind::Table, r#"{"k":"table","t":[]}"#, &page("https://e.com/"));
        assert_eq!(
            outcome,
            Outcome::Nothing("No table was found on this page. Nothing was saved.".to_string())
        );
        assert!(!dir.path().join("clips").exists());
        // The browser's error page: the page did not load.
        let outcome = save_into(dir.path(), ExtractKind::Text, r#"{"k":"text","error":"not-loaded"}"#, &page("https://e.com/"));
        assert_eq!(outcome, Outcome::Nothing("The page did not load. Nothing was saved.".to_string()));
        assert!(!dir.path().join("clips").exists());
        // An answer that is not one is a failure, said as a sentence.
        let outcome = save_into(dir.path(), ExtractKind::Text, "not json", &page("https://e.com/"));
        assert!(matches!(&outcome, Outcome::Failed(why) if why.ends_with('.')), "{outcome:?}");
        assert!(!dir.path().join("clips").exists());
    }

    #[test]
    fn a_page_that_cannot_be_saved_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let json = r#"{"k":"links","l":[["One","https://example.com/1"]]}"#;
        // Not a web page: nothing is written.
        let outcome = save_into(dir.path(), ExtractKind::Links, json, &page("file:///C:/x.html"));
        assert!(matches!(&outcome, Outcome::Failed(why) if why.contains("http")), "{outcome:?}");
        // A file where the clips folder should be.
        fs::write(dir.path().join("clips"), "x").unwrap();
        let outcome = save_into(dir.path(), ExtractKind::Links, json, &page("https://e.com/"));
        assert!(matches!(&outcome, Outcome::Failed(why) if why.contains("not a folder")), "{outcome:?}");
    }

    #[test]
    fn messages_name_what_was_saved() {
        assert_eq!(
            saved_message("clips/a.md", ExtractKind::Text, 12, false, false),
            "Saved the page's text to clips/a.md."
        );
        assert_eq!(saved_message("clips/a.md", ExtractKind::Links, 1, false, false), "Saved 1 link to clips/a.md.");
        assert_eq!(saved_message("clips/a.md", ExtractKind::Table, 2, false, false), "Saved 2 tables to clips/a.md.");
        let all = saved_message("clips/a.md", ExtractKind::List, 24, true, true);
        assert!(all.starts_with("Saved 24 items to clips/a.md. "), "{all}");
        assert!(all.contains("left out") && all.ends_with("tracking parts."), "{all}");
        assert_eq!(
            failed_message("the page is still loading. Try again once it has loaded"),
            "Could not extract the page. The page is still loading. Try again once it has loaded."
        );
        assert_eq!(failed_message(""), "Could not extract the page. Unknown reason.");
    }

    #[test]
    fn the_largest_extract_is_still_read_by_the_clips_view() {
        // Room for the frontmatter, the heading and the link (a few KB at
        // most: a 2,048-character address twice and a 300-character title).
        assert!(app_core::MAX_EXTRACT_BYTES + 32 * 1024 < clip_io::MAX_CLIP_NOTE_BYTES as usize);
    }

    #[cfg(windows)]
    #[test]
    fn the_browser_and_the_note_agree_on_sizes_and_kinds() {
        assert_eq!(web_pane::extract::MAX_RESULT_BYTES, app_core::MAX_EXTRACT_RESULT_BYTES);
        for kind in web_pane::ExtractKind::ALL {
            assert!(ExtractKind::from_id(kind.id()).is_some(), "{kind:?}");
        }
    }
}
