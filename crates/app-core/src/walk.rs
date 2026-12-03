//! A capped walk of a folder for the files a caller picks by name (the
//! Asset Library's images, videos, sounds and PDFs).
//!
//! One pass in natural name order, so the same folder gives the same list:
//! a folder's own files first, then its subfolders, depth first. Links (symlinks and junctions) are
//! not followed and not listed. Left out as the notes index leaves them
//! out: names starting with `.` (`.git`, `.obsidian`, `.trash`, dotfiles),
//! entries with the Windows hidden attribute, `node_modules`, and `target`
//! folders tagged as build caches (with a `CACHEDIR.TAG`, as Cargo writes;
//! a plain folder called `target` is user content). Ignore files are not
//! applied: an ignored image is still the user's image, and the file tree
//! shows it too. Unreadable subfolders and names that are not valid
//! Unicode are skipped.
//!
//! The walk stops after [`WalkLimits::max_seen`] entries or
//! [`WalkLimits::max_kept`] kept files and says it was cut, so a huge
//! folder costs a bounded time and memory.

use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::error::{FsError, Result};
use crate::name::natural_cmp;
use crate::path::RelPath;
use crate::platform;
use crate::workspace::EntryKind;

/// Where a walk stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkLimits {
    /// Entries (files and folders) looked at.
    pub max_seen: usize,
    /// Files kept.
    pub max_kept: usize,
}

/// A file the caller picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundFile<K> {
    pub path: RelPath,
    /// What the caller made of its name.
    pub kind: K,
    /// Size in bytes.
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// What a walk found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walked<K> {
    pub files: Vec<FoundFile<K>>,
    /// Entries looked at.
    pub seen: usize,
    /// The walk stopped at a limit: there may be more.
    pub cut: bool,
}

/// Walks `root` and keeps every regular file `pick` gives a kind to (it is
/// called with the file's name). See the module notes for what is left
/// out. Setting `cancel` stops the walk; it then fails with an
/// [`io::ErrorKind::Interrupted`] I/O error. Errors name `root` as given.
pub fn walk_files<K>(
    root: &Path,
    limits: WalkLimits,
    cancel: &AtomicBool,
    mut pick: impl FnMut(&str) -> Option<K>,
) -> Result<Walked<K>> {
    let label = root.display().to_string();
    let meta = fs::metadata(root).map_err(|e| FsError::from_io(label.clone(), e))?;
    if !meta.is_dir() {
        return Err(FsError::NotADirectory(label));
    }
    let mut walked = Walked {
        files: Vec::new(),
        seen: 0,
        cut: false,
    };
    // Folders still to read, the next one last.
    let mut pending: Vec<(PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err(FsError::Io {
                path: label,
                source: io::Error::new(io::ErrorKind::Interrupted, "the walk was cancelled"),
            });
        }
        let read = match fs::read_dir(&dir) {
            Ok(read) => read,
            Err(e) if rel.is_empty() => return Err(FsError::from_io(label, e)),
            Err(_) => continue,
        };
        let mut entries: Vec<(String, DirEntry)> = read
            .filter_map(|item| item.ok())
            .filter_map(|item| Some((item.file_name().into_string().ok()?, item)))
            .collect();
        entries.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        let mut folders = Vec::new();
        for (name, item) in entries {
            if walked.seen >= limits.max_seen {
                walked.cut = true;
                return Ok(walked);
            }
            walked.seen += 1;
            if name.starts_with('.') {
                continue;
            }
            let Ok(file_type) = item.file_type() else {
                continue;
            };
            let kind = if file_type.is_symlink() {
                continue;
            } else if file_type.is_dir() {
                EntryKind::Dir
            } else if file_type.is_file() {
                EntryKind::File
            } else {
                continue;
            };
            let info = platform::entry_info(&item, kind);
            if info.hidden_attr {
                continue;
            }
            let child = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if kind == EntryKind::Dir {
                if !is_skipped_folder(&name, &item.path()) {
                    folders.push((item.path(), child));
                }
                continue;
            }
            let Some(picked) = pick(&name) else {
                continue;
            };
            if walked.files.len() >= limits.max_kept {
                walked.cut = true;
                return Ok(walked);
            }
            let Ok(path) = RelPath::new(&child) else {
                continue;
            };
            let (size, modified) = match (info.size, info.modified) {
                (Some(size), modified) => (size, modified),
                // The listing gave nothing: ask once more.
                (None, _) => match item.metadata() {
                    Ok(meta) => (meta.len(), meta.modified().ok()),
                    Err(_) => continue,
                },
            };
            walked.files.push(FoundFile {
                path,
                kind: picked,
                size,
                modified,
            });
        }
        // Depth first: the first subfolder is read next.
        pending.extend(folders.into_iter().rev());
    }
    Ok(walked)
}

/// Folders a walk does not enter besides the dotted and hidden ones.
fn is_skipped_folder(name: &str, abs: &Path) -> bool {
    name == "node_modules" || (name == "target" && abs.join("CACHEDIR.TAG").is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: WalkLimits = WalkLimits {
        max_seen: 1000,
        max_kept: 1000,
    };

    fn png(name: &str) -> Option<&'static str> {
        name.ends_with(".png").then_some("image")
    }

    fn write(root: &Path, rel: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    fn paths<K>(walked: &Walked<K>) -> Vec<&str> {
        walked.files.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn picks_files_in_name_order_a_folder_before_its_subfolders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in [
            "b.png",
            "a10.png",
            "a2.png",
            "notes.md",
            "shots/2024/x.png",
            "shots/y.png",
            "写真 1.png",
        ] {
            write(root, rel);
        }
        let walked = walk_files(root, WIDE, &AtomicBool::new(false), png).unwrap();
        assert_eq!(
            paths(&walked),
            ["a2.png", "a10.png", "b.png", "写真 1.png", "shots/y.png", "shots/2024/x.png"]
        );
        assert!(!walked.cut);
        let first = &walked.files[0];
        assert_eq!((first.kind, first.size), ("image", 1));
        assert!(first.modified.is_some());
    }

    #[test]
    fn leaves_out_dotted_build_and_package_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in [
            ".git/a.png",
            ".obsidian/b.png",
            ".trash/c.png",
            ".hidden.png",
            "node_modules/pkg/d.png",
            "target/debug/e.png",
            "target/CACHEDIR.TAG",
            "deep/target/f.png",
            "kept.png",
        ] {
            write(root, rel);
        }
        let walked = walk_files(root, WIDE, &AtomicBool::new(false), png).unwrap();
        // A `target` without the cache tag is the user's own folder.
        assert_eq!(paths(&walked), ["kept.png", "deep/target/f.png"]);
    }

    #[cfg(windows)]
    #[test]
    fn leaves_out_entries_with_the_hidden_attribute() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "secret/a.png");
        write(root, "shown.png");
        let status = std::process::Command::new("attrib")
            .arg("+h")
            .arg(root.join("secret"))
            .status()
            .unwrap();
        assert!(status.success());
        let walked = walk_files(root, WIDE, &AtomicBool::new(false), png).unwrap();
        assert_eq!(paths(&walked), ["shown.png"]);
    }

    #[test]
    fn stops_at_the_limits_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for i in 0..10 {
            write(root, &format!("{i}.png"));
            write(root, &format!("{i}.md"));
        }
        let cancel = AtomicBool::new(false);
        let kept = WalkLimits {
            max_seen: 1000,
            max_kept: 4,
        };
        let walked = walk_files(root, kept, &cancel, png).unwrap();
        assert_eq!(walked.files.len(), 4);
        assert!(walked.cut);

        let seen = WalkLimits {
            max_seen: 6,
            max_kept: 1000,
        };
        let walked = walk_files(root, seen, &cancel, png).unwrap();
        // 0.md 0.png 1.md 1.png 2.md 2.png
        assert_eq!(walked.seen, 6);
        assert_eq!(paths(&walked), ["0.png", "1.png", "2.png"]);
        assert!(walked.cut);

        // Exactly at the limits is not cut.
        let exact = WalkLimits {
            max_seen: 20,
            max_kept: 10,
        };
        let walked = walk_files(root, exact, &cancel, png).unwrap();
        assert_eq!(walked.files.len(), 10);
        assert!(!walked.cut);
    }

    #[test]
    fn a_cancelled_walk_fails_and_a_missing_root_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a.png");
        let cancelled = AtomicBool::new(true);
        let err = walk_files(dir.path(), WIDE, &cancelled, png).unwrap_err();
        assert!(
            matches!(&err, FsError::Io { source, .. } if source.kind() == io::ErrorKind::Interrupted),
            "{err:?}"
        );
        let missing = dir.path().join("gone");
        let err = walk_files(&missing, WIDE, &AtomicBool::new(false), png).unwrap_err();
        assert!(matches!(err, FsError::NotFound(_)), "{err:?}");
        let file = dir.path().join("a.png");
        let err = walk_files(&file, WIDE, &AtomicBool::new(false), png).unwrap_err();
        assert!(matches!(err, FsError::NotADirectory(_)), "{err:?}");
    }

    #[cfg(windows)]
    #[test]
    fn links_are_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        let outside = dir.path().join("outside");
        write(&outside, "far.png");
        write(&root, "near.png");
        // A junction needs no special right on Windows.
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(root.join("link"))
            .arg(&outside)
            .status()
            .unwrap();
        assert!(status.success());
        let walked = walk_files(&root, WIDE, &AtomicBool::new(false), png).unwrap();
        assert_eq!(paths(&walked), ["near.png"]);
    }
}
