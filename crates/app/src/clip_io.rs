//! Saving a clip from a Browser pane as a note in the open folder.
//!
//! The browser hands over a page's address, title, selected text and the
//! time in milliseconds; app-core's `Clip` is the note it becomes and
//! `Workspace::save_clip` writes it into `clips/`. This file only joins the
//! two. No GPUI; the shell calls it on a background thread.

// The Clip button exists only where the embedded browser does (Windows).
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app_core::{Clip, Workspace};

use crate::tree_model;

/// The note a browser clip becomes. `offset_minutes` is the user's UTC
/// offset at that time (see `local_offset_minutes`).
pub fn from_browser(url: &str, title: &str, selection: &str, clipped_at_ms: u64, offset_minutes: i32) -> Clip {
    let at = UNIX_EPOCH + Duration::from_millis(clipped_at_ms);
    Clip::new(url, title, selection, at, offset_minutes)
}

/// The UTC offset of the user's time zone at `at`, in minutes (east is
/// positive). Asked per clip, so a clip made in summer time gets that.
pub fn local_offset_minutes(at: SystemTime) -> i32 {
    let local = chrono::DateTime::<chrono::Local>::from(at);
    local.offset().local_minus_utc() / 60
}

/// Saves `clip` in the folder at `root` and returns its path there with
/// forward slashes (`clips/...`), or a sentence saying why it could not.
pub fn save_into(root: &Path, clip: &Clip) -> Result<String, String> {
    let folder = Workspace::open(root).map_err(|error| tree_model::error_text(&error))?;
    let saved = folder
        .save_clip(clip)
        .map_err(|error| tree_model::error_text(&error))?;
    Ok(saved.as_str().to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// 2026-11-29T07:12:00.345Z.
    const MS: u64 = 1_795_936_320_345;

    #[test]
    fn a_browser_clip_becomes_a_note_in_local_time() {
        let clip = from_browser("https://example.com/a", " Example\r\n", "one\r\ntwo\r\n", MS, 630);
        assert_eq!(clip.url, "https://example.com/a");
        assert_eq!(clip.title, "Example");
        assert_eq!(clip.selection, "one\ntwo");
        // Whole seconds: what the file keeps.
        assert_eq!(clip.clipped, UNIX_EPOCH + Duration::from_secs(MS / 1000));
        assert_eq!(clip.offset_minutes, 630);
        // Named and dated by the local clock: 17:42 on the 29th at +10:30.
        assert_eq!(clip.file_name(), "2026-11-29 Example.md");
        assert!(clip.to_markdown().contains("\nclipped: 2026-11-29T17:42:00+10:30\n"));
        // At -09:30 the same moment is still the 28th.
        let west = from_browser("https://example.com/a", "Example", "", MS, -570);
        assert_eq!(west.file_name(), "2026-11-28 Example.md");
    }

    #[test]
    fn the_local_offset_is_a_whole_number_of_minutes_in_range() {
        for at in [UNIX_EPOCH, UNIX_EPOCH + Duration::from_millis(MS), SystemTime::now()] {
            let offset = local_offset_minutes(at);
            assert!((-1439..=1439).contains(&offset), "{offset}");
        }
    }

    #[test]
    fn a_clip_is_saved_into_the_folder_and_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let clip = from_browser("https://example.com/a", "Example: page", "quoted", MS, 630);
        let first = save_into(dir.path(), &clip).unwrap();
        assert_eq!(first, "clips/2026-11-29 Example page.md");
        let text = fs::read_to_string(dir.path().join(&first)).unwrap();
        assert_eq!(Clip::from_markdown(&text), Some(clip.clone()));
        // The same clip again is a second file; the first is kept.
        let second = save_into(dir.path(), &clip).unwrap();
        assert_eq!(second, "clips/2026-11-29 Example page copy.md");
        assert_eq!(fs::read_to_string(dir.path().join(&first)).unwrap(), text);
    }

    #[test]
    fn a_clip_that_cannot_be_saved_says_why() {
        let dir = tempfile::tempdir().unwrap();
        // Not a web page: nothing is written.
        let local = from_browser("file:///C:/notes.txt", "Notes", "", MS, 0);
        let reason = save_into(dir.path(), &local).unwrap_err();
        assert!(reason.contains("http"), "{reason}");
        assert!(!dir.path().join("clips").exists());
        // A file where the clips folder should be.
        fs::write(dir.path().join("clips"), "x").unwrap();
        let page = from_browser("https://example.com/", "T", "", MS, 0);
        let reason = save_into(dir.path(), &page).unwrap_err();
        assert!(reason.contains("not a folder"), "{reason}");
        // A folder that is gone.
        let gone = dir.path().join("missing");
        assert!(save_into(&gone, &page).is_err());
    }
}
