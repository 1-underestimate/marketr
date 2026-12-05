//! Saving a clip from a Browser pane as a note in the open folder, and
//! reading the clips back for the Clips view.
//!
//! The browser hands over a page's address, title, selected text and the
//! time in milliseconds; app-core's `Clip` is the note it becomes and
//! `Workspace::save_clip` writes it into `clips/`. This file only joins the
//! two. No GPUI; the shell calls it on a background thread.

// The Clip button exists only where the embedded browser does (Windows).
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app_core::{CLIPS_DIR, Clip, EntryKind, FsError, PostClip, RelPath, SavedPost, Workspace};

use crate::clip_list::{self, ClipRow};
use crate::tree_model;

/// Largest note in `clips/` that is read as a clip. One written here is at
/// most about 50 KB (a 10,000-character quote, escaped); a bigger file was
/// made elsewhere, and reading it would only slow the list down.
pub(crate) const MAX_CLIP_NOTE_BYTES: u64 = 1024 * 1024;

/// The note a browser clip becomes, its address cleaned (see
/// `app_core::clean_url`). `offset_minutes` is the user's UTC offset at
/// that time (see `local_offset_minutes`); `truncated`: the browser cut
/// the selection short.
pub fn from_browser(
    url: &str,
    title: &str,
    selection: &str,
    truncated: bool,
    clipped_at_ms: u64,
    offset_minutes: i32,
) -> Clip {
    let at = UNIX_EPOCH + Duration::from_millis(clipped_at_ms);
    Clip::new(url, title, selection, at, offset_minutes).with_truncated(truncated)
}

/// Whether saving a clip of `url` takes something out of the address.
pub fn link_is_cleaned(url: &str) -> bool {
    app_core::clean_url(url.trim()).1
}

/// What the status bar and the log say once a clip is saved at `path`:
/// where, whether it was also copied, whether the link lost sign-in or
/// tracking parts, and where the selection was cut (`cut_at` characters).
pub fn saved_message(path: &str, copied: bool, cleaned: bool, cut_at: Option<usize>) -> String {
    let mut message = if copied {
        format!("Saved the clip to {path} and copied it as Markdown.")
    } else {
        format!("Saved the clip to {path}.")
    };
    if cleaned {
        message.push_str(" The link was cleaned of sign-in and tracking parts.");
    }
    if let Some(chars) = cut_at {
        message.push_str(&format!(
            " The selection was cut at {} characters.",
            thousands(chars)
        ));
    }
    message
}

/// `10000` as `10,000`.
fn thousands(n: usize) -> String {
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

/// What a press of a post's Clip button became: a new note, or the note
/// that already clips the post (nothing was written). Paths with forward
/// slashes (`clips/...`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PostSaved {
    New(String),
    Already(String),
}

/// The post a page's Clip button sent (JSON, untrusted), read as the note
/// it becomes, or a sentence saying why it is not one. `pressed_at_ms` and
/// `offset_minutes` are as for `from_browser`.
pub fn post_from_page(json: &str, pressed_at_ms: u64, offset_minutes: i32) -> Result<PostClip, String> {
    let at = UNIX_EPOCH + Duration::from_millis(pressed_at_ms);
    PostClip::from_page(json, at, offset_minutes).map_err(|error| error.to_string())
}

/// Saves `post` in the folder at `root`, unless a note there already clips
/// the same post; or a sentence saying why it could not.
pub fn save_post_into(root: &Path, post: &PostClip) -> Result<PostSaved, String> {
    let folder = Workspace::open(root).map_err(|error| tree_model::error_text(&error))?;
    match folder.save_post_clip(post).map_err(|error| tree_model::error_text(&error))? {
        SavedPost::New(path) => Ok(PostSaved::New(path.as_str().to_string())),
        SavedPost::Already(path) => Ok(PostSaved::Already(path.as_str().to_string())),
    }
}

/// What the status bar and the log say about a post's clip: `Clipped
/// @alice's post to clips/....md.`, or that it was in the clips already
/// and where.
pub fn post_message(handle: &str, saved: &PostSaved) -> String {
    match saved {
        PostSaved::New(path) => format!("Clipped {handle}'s post to {path}."),
        PostSaved::Already(path) => format!("{handle}'s post is already in the clips: {path}."),
    }
}

/// One file of `clips/` as last read: its size and time then, and the row
/// of the clip it holds (`None`: not a clip note, too big, or unreadable).
#[derive(Clone, Debug)]
struct Scanned {
    size: Option<u64>,
    modified: Option<SystemTime>,
    row: Option<Arc<ClipRow>>,
}

/// What a scan of `clips/` found, by file name. Handed to the next scan,
/// which reads again only the files whose size or time changed.
#[derive(Clone, Debug, Default)]
pub struct ClipScan {
    files: HashMap<String, Scanned>,
}

impl ClipScan {
    /// The clips found, newest first.
    pub fn rows(&self) -> Vec<Arc<ClipRow>> {
        let mut rows: Vec<Arc<ClipRow>> = self.files.values().filter_map(|file| file.row.clone()).collect();
        clip_list::sort_newest_first(&mut rows);
        rows
    }
}

/// Reads the clip notes in `clips/` of the folder at `root`: the Markdown
/// files there (not in folders below, not hidden ones, not links) that
/// `Clip::from_markdown` reads. A file is read again only when its size or
/// time differ from `previous`. No `clips/` folder (or a file of that name)
/// is no clips; a folder that can not be read is a sentence saying why.
pub fn scan_clips(root: &Path, previous: &ClipScan) -> Result<ClipScan, String> {
    let folder = Workspace::open(root).map_err(|error| tree_model::error_text(&error))?;
    let entries = match folder.list_dir(CLIPS_DIR) {
        Ok(entries) => entries,
        Err(FsError::NotFound(_) | FsError::NotADirectory(_)) => return Ok(ClipScan::default()),
        Err(error) => return Err(tree_model::error_text(&error)),
    };
    let mut files = HashMap::new();
    for entry in entries {
        let is_note = entry.name.to_lowercase().ends_with(".md");
        if entry.kind != EntryKind::File || entry.is_hidden || !is_note {
            continue;
        }
        let known = previous.files.get(&entry.name).filter(|file| {
            file.modified.is_some() && file.modified == entry.modified && file.size == entry.size
        });
        let scanned = match known {
            Some(file) => file.clone(),
            None => Scanned {
                size: entry.size,
                modified: entry.modified,
                row: read_row(&folder, &entry.path, entry.size),
            },
        };
        files.insert(entry.name, scanned);
    }
    Ok(ClipScan { files })
}

/// The row of the clip note at `path`, if it is one.
fn read_row(folder: &Workspace, path: &RelPath, size: Option<u64>) -> Option<Arc<ClipRow>> {
    if size.is_some_and(|size| size > MAX_CLIP_NOTE_BYTES) {
        return None;
    }
    let text = folder.read_text(path).ok()?;
    let clip = Clip::from_markdown(&text.text)?;
    // Labels that can not be read are none here; changing them is refused.
    let tags = app_core::read_tags(&text.text).unwrap_or_default();
    let mut row = ClipRow::new(path.as_str(), &clip).with_tags(tags);
    row.score = PostClip::note_score(&text.text);
    row.edit_line = app_core::frontmatter_close_line(&text.text).unwrap_or(0);
    // A page extract has no quote: its row names what was extracted.
    if row.excerpt.is_empty()
        && let Some(kind) = app_core::ExtractKind::of_note(&text.text)
    {
        row.excerpt = kind.label().to_string();
    }
    Some(Arc::new(row))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// 2026-11-29T07:12:00.345Z.
    const MS: u64 = 1_795_936_320_345;

    #[test]
    fn a_browser_clip_becomes_a_note_in_local_time() {
        let clip = from_browser("https://example.com/a", " Example\r\n", "one\r\ntwo\r\n", false, MS, 630);
        assert_eq!(clip.url, "https://example.com/a");
        assert_eq!(clip.title, "Example");
        assert_eq!(clip.selection, "one\ntwo");
        assert!(!clip.truncated);
        // Whole seconds: what the file keeps.
        assert_eq!(clip.clipped, UNIX_EPOCH + Duration::from_secs(MS / 1000));
        assert_eq!(clip.offset_minutes, 630);
        // Named and dated by the local clock: 17:42 on the 29th at +10:30.
        assert_eq!(clip.file_name(), "2026-11-29 Example.md");
        assert!(clip.to_markdown().contains("\nclipped: 2026-11-29T17:42:00+10:30\n"));
        // At -09:30 the same moment is still the 28th.
        let west = from_browser("https://example.com/a", "Example", "", false, MS, -570);
        assert_eq!(west.file_name(), "2026-11-28 Example.md");
    }

    #[test]
    fn a_cut_selection_and_a_cleaned_link_are_kept_and_said() {
        let url = "https://u:p@example.com/a?token=x&q=1";
        let clip = from_browser(url, "T", "long text", true, MS, 0);
        assert!(clip.truncated);
        assert_eq!(clip.url, "https://example.com/a?q=1");
        assert!(clip.to_markdown().contains("> long text\n> [The selection was cut here.]\n"));
        assert!(link_is_cleaned(url));
        assert!(!link_is_cleaned("https://example.com/a?q=1"));

        assert_eq!(
            saved_message("clips/a.md", true, false, None),
            "Saved the clip to clips/a.md and copied it as Markdown."
        );
        assert_eq!(saved_message("clips/a.md", false, false, None), "Saved the clip to clips/a.md.");
        let all = saved_message("clips/a.md", false, true, Some(10_000));
        assert!(all.starts_with("Saved the clip to clips/a.md. "), "{all}");
        assert!(all.contains("The link was cleaned"), "{all}");
        assert!(all.ends_with("The selection was cut at 10,000 characters."), "{all}");
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000), "1,000");
        assert_eq!(thousands(1_234_567), "1,234,567");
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
        let clip = from_browser("https://example.com/a", "Example: page", "quoted", false, MS, 630);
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
    fn the_clips_folder_is_read_as_rows_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        // No clips folder yet: no clips, and no error.
        assert!(scan_clips(dir.path(), &ClipScan::default()).unwrap().rows().is_empty());

        let older = from_browser("https://www.example.com/a", "Older", "first quote", false, MS, 0);
        let newer = from_browser("https://news.example.org/b", "Newer", "", false, MS + 60_000, 0);
        let older_path = save_into(dir.path(), &older).unwrap();
        let newer_path = save_into(dir.path(), &newer).unwrap();
        let clips = dir.path().join("clips");
        // Not clips: a plain note, a text file, a hidden file, a folder.
        fs::write(clips.join("plain note.md"), "# Just a note\n").unwrap();
        fs::write(clips.join("list.txt"), older.to_markdown()).unwrap();
        fs::write(clips.join(".hidden.md"), older.to_markdown()).unwrap();
        fs::create_dir(clips.join("deeper")).unwrap();
        fs::write(clips.join("deeper").join("x.md"), older.to_markdown()).unwrap();
        // A note too big to be a clip.
        let big = format!("{}{}", older.to_markdown(), "x".repeat(MAX_CLIP_NOTE_BYTES as usize));
        fs::write(clips.join("big.md"), big).unwrap();

        let scan = scan_clips(dir.path(), &ClipScan::default()).unwrap();
        let rows = scan.rows();
        let paths: Vec<&str> = rows.iter().map(|row| row.path.as_str()).collect();
        assert_eq!(paths, [newer_path.as_str(), older_path.as_str()]);
        assert_eq!(rows[1].title, "Older");
        assert_eq!(rows[1].host, "example.com");
        assert_eq!(rows[1].excerpt, "first quote");

        // A renamed clip shows under its new name; a removed one goes.
        fs::rename(dir.path().join(&older_path), clips.join("renamed.md")).unwrap();
        fs::remove_file(dir.path().join(&newer_path)).unwrap();
        let scan = scan_clips(dir.path(), &scan).unwrap();
        let paths: Vec<String> = scan.rows().iter().map(|row| row.path.clone()).collect();
        assert_eq!(paths, ["clips/renamed.md"]);

        // A clip edited elsewhere is read again.
        let edited = from_browser("https://www.example.com/a", "Edited title", "q", false, MS, 0);
        fs::write(clips.join("renamed.md"), edited.to_markdown()).unwrap();
        let scan = scan_clips(dir.path(), &scan).unwrap();
        assert_eq!(scan.rows()[0].title, "Edited title");
    }

    #[test]
    fn an_unchanged_file_is_not_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let clip = from_browser("https://example.com/", "On disk", "", false, MS, 0);
        let path = save_into(dir.path(), &clip).unwrap();
        let first = scan_clips(dir.path(), &ClipScan::default()).unwrap();
        // What the last scan found for a file of the same size and time is
        // taken as it is: a stand-in row proves the file was not read.
        let mut previous = first.clone();
        let name = path.trim_start_matches("clips/").to_string();
        let stand_in = ClipRow::new("clips/stand-in.md", &from_browser("https://e.com/", "Kept", "", false, MS, 0));
        previous.files.get_mut(&name).unwrap().row = Some(Arc::new(stand_in));
        let again = scan_clips(dir.path(), &previous).unwrap();
        assert_eq!(again.rows()[0].title, "Kept");
        assert_eq!(first.rows()[0].title, "On disk");
    }

    #[test]
    fn a_folder_that_cannot_be_read_says_why() {
        let dir = tempfile::tempdir().unwrap();
        // A file named `clips`: no clips.
        fs::write(dir.path().join("clips"), "x").unwrap();
        assert!(scan_clips(dir.path(), &ClipScan::default()).unwrap().rows().is_empty());
        // A folder that is gone.
        assert!(scan_clips(&dir.path().join("missing"), &ClipScan::default()).is_err());
    }

    /// What a page's Clip button on a post sends, at its smallest.
    const PRESS: &str = r#"{"v":1,"site":"x","n":1,"url":"https://x.com/alice/status/42","name":"Alice","text":"Hello\nthere","counts":{"likes":3}}"#;

    #[test]
    fn a_post_is_clipped_once_and_said_so() {
        let dir = tempfile::tempdir().unwrap();
        let post = post_from_page(PRESS, MS, 540).unwrap();
        assert_eq!(post.handle_label(), "@alice");
        let saved = save_post_into(dir.path(), &post).unwrap();
        let path = "clips/2026-11-29 Alice (@alice) Hello.md";
        assert_eq!(saved, PostSaved::New(path.to_string()));
        assert_eq!(post_message("@alice", &saved), format!("Clipped @alice's post to {path}."));
        // The note is a clip the Clips view lists, with the text as its quote.
        let scan = scan_clips(dir.path(), &ClipScan::default()).unwrap();
        let rows = scan.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "Alice (@alice): Hello");
        assert_eq!(rows[0].host, "x.com");
        assert_eq!(rows[0].excerpt, "Hello there");
        // Pressed again: no second file, and the message names the first.
        let again = save_post_into(dir.path(), &post_from_page(PRESS, MS + 5_000, 540).unwrap()).unwrap();
        assert_eq!(again, PostSaved::Already(path.to_string()));
        assert_eq!(post_message("@alice", &again), format!("@alice's post is already in the clips: {path}."));
        assert_eq!(fs::read_dir(dir.path().join("clips")).unwrap().count(), 1);
        // What is not a post's address is not saved, and says why.
        let reason = post_from_page(&PRESS.replace("x.com/alice/status/42", "example.com/x"), MS, 0).unwrap_err();
        assert_eq!(reason, "The page did not give the address of a post.");
        // A folder that is gone says why.
        assert!(save_post_into(&dir.path().join("missing"), &post).is_err());
    }

    #[test]
    fn the_page_and_the_note_agree_on_the_largest_press() {
        // web-pane takes no press larger than app-core reads.
        assert_eq!(web_pane::post_clip::MAX_PRESS_BYTES, app_core::MAX_POST_PAGE_BYTES);
    }

    #[test]
    fn a_clip_that_cannot_be_saved_says_why() {
        let dir = tempfile::tempdir().unwrap();
        // Not a web page: nothing is written.
        let local = from_browser("file:///C:/notes.txt", "Notes", "", false, MS, 0);
        let reason = save_into(dir.path(), &local).unwrap_err();
        assert!(reason.contains("http"), "{reason}");
        assert!(!dir.path().join("clips").exists());
        // A file where the clips folder should be.
        fs::write(dir.path().join("clips"), "x").unwrap();
        let page = from_browser("https://example.com/", "T", "", false, MS, 0);
        let reason = save_into(dir.path(), &page).unwrap_err();
        assert!(reason.contains("not a folder"), "{reason}");
        // A folder that is gone.
        let gone = dir.path().join("missing");
        assert!(save_into(&gone, &page).is_err());
    }
}
