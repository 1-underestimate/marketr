//! Building a [`Vault`] from a folder on disk.

use std::fs;
use std::io;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

use ignore::{DirEntry, WalkBuilder, WalkState};

use crate::error::{FsError, Result};
use crate::path::RelPath;

use super::util::is_note_name;
use super::vault::{Indexed, MAX_NOTE_TEXT, Vault};

/// Cancels a running [`load_vault_with`] and reports how far it got. Share
/// it with the loading thread by reference (it is `Sync`).
#[derive(Debug, Default)]
pub struct LoadControl {
    cancelled: AtomicBool,
    files: AtomicUsize,
}

impl LoadControl {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the load to stop; it returns an `Interrupted` error soon after.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Notes and files indexed so far (for a progress display; the total is
    /// not known in advance).
    pub fn files(&self) -> usize {
        self.files.load(Ordering::Relaxed)
    }
}

/// One indexed entry, sent from the walker threads.
enum Item {
    Note(Box<Indexed>),
    File(RelPath),
}

/// Indexes every note (`.md`, `.markdown`) and every other regular file
/// under `root`. See [`load_vault_with`].
pub fn load_vault(root: &Path) -> Result<Vault> {
    load_vault_with(root, &LoadControl::new())
}

/// Like [`load_vault`], cancellable and with a progress count.
///
/// The folder is walked once, in parallel, without following links. Left
/// out: names starting with `.` (folders such as `.git`, `.obsidian`,
/// `.trash`, and dotfiles, which Obsidian ignores too), `node_modules`, and
/// `target` folders tagged as build caches (with a `CACHEDIR.TAG`, as
/// Cargo writes; a plain folder called `target` is user content). Ignore
/// files are not applied: an ignored note is still a note. Unreadable
/// entries and names that are not valid Unicode are skipped.
///
/// Note text is decoded as UTF-8 (a leading BOM dropped, invalid bytes
/// replaced, `\r\n` turned into `\n` so ranges match what
/// [`crate::Workspace::read_text`] gives an editor). Notes larger than
/// [`MAX_NOTE_TEXT`] are indexed by path and name only.
///
/// Errors name `root` as given; a cancelled load fails with an
/// [`io::ErrorKind::Interrupted`] I/O error.
pub fn load_vault_with(root: &Path, control: &LoadControl) -> Result<Vault> {
    let label = root.display().to_string();
    let meta = fs::metadata(root).map_err(|e| FsError::from_io(label.clone(), e))?;
    if !meta.is_dir() {
        return Err(FsError::NotADirectory(label));
    }
    let (tx, rx) = mpsc::channel::<Item>();
    let mut builder = WalkBuilder::new(root);
    builder
        .standard_filters(false)
        .follow_links(false)
        .filter_entry(keep);
    builder.build_parallel().run(|| {
        let tx = tx.clone();
        Box::new(move |result| {
            if control.is_cancelled() {
                return WalkState::Quit;
            }
            if let Ok(entry) = result
                && let Some(item) = load_entry(root, &entry)
            {
                control.files.fetch_add(1, Ordering::Relaxed);
                // The receiver lives until the walk is over.
                let _ = tx.send(item);
            }
            WalkState::Continue
        })
    });
    drop(tx);
    if control.is_cancelled() {
        return Err(FsError::Io {
            path: label,
            source: io::Error::new(io::ErrorKind::Interrupted, "loading was cancelled"),
        });
    }
    let mut vault = Vault::new();
    for item in rx {
        match item {
            Item::Note(entry) => vault.put_note(*entry),
            Item::File(path) => vault.add_file(path),
        }
    }
    Ok(vault)
}

/// Whether the walk enters (or reports) an entry.
fn keep(entry: &DirEntry) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let Some(name) = entry.file_name().to_str() else {
        return false;
    };
    if name.starts_with('.') {
        return false;
    }
    let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
    !(is_dir
        && (name == "node_modules"
            || (name == "target" && entry.path().join("CACHEDIR.TAG").is_file())))
}

/// The index entry for a regular file, or `None` to skip it.
fn load_entry(root: &Path, entry: &DirEntry) -> Option<Item> {
    if !entry.file_type()?.is_file() {
        return None;
    }
    let path = rel_path(root, entry.path())?;
    if !is_note_name(path.name()?) {
        return Some(Item::File(path));
    }
    let meta = entry.metadata().ok()?;
    let modified = meta.modified().ok();
    if meta.len() > MAX_NOTE_TEXT as u64 {
        return Some(Item::Note(Box::new(Indexed::skipped(path, modified))));
    }
    let bytes = fs::read(entry.path()).ok()?;
    let entry = Indexed::from_source(path, decode(bytes), modified);
    Some(Item::Note(Box::new(entry)))
}

/// The workspace-relative form of a path found under `root`.
fn rel_path(root: &Path, abs: &Path) -> Option<RelPath> {
    let rest = abs.strip_prefix(root).ok()?;
    let mut out = String::new();
    for comp in rest.components() {
        let Component::Normal(name) = comp else {
            return None;
        };
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(name.to_str()?);
    }
    RelPath::new(&out).ok().filter(|p| !p.is_root())
}

/// UTF-8 without a BOM, invalid bytes replaced, line breaks as `\n`.
fn decode(bytes: Vec<u8>) -> String {
    let body = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let text = String::from_utf8_lossy(body);
    if text.contains("\r\n") {
        text.replace("\r\n", "\n")
    } else {
        text.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoding() {
        assert_eq!(decode(b"\xEF\xBB\xBFa\r\nb".to_vec()), "a\nb");
        assert_eq!(decode(b"ok \xFF end".to_vec()), "ok \u{FFFD} end");
        assert_eq!(decode("日本語\n".as_bytes().to_vec()), "日本語\n");
        assert_eq!(decode(Vec::new()), "");
    }
}
