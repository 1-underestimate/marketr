//! Reading and saving text files without losing data: line endings and a
//! BOM survive a round trip, saves are atomic, and a save over a file that
//! changed on disk since it was read is refused.

use std::fs::{self, File, OpenOptions};
use std::hash::Hasher;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{FsError, Result};
use crate::path::{RelPath, is_git_name};
use crate::platform;
use crate::workspace::{Workspace, check_name, git_error};

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// How lines end in a text file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
}

/// What a file's bytes on disk looked like: their length, a 64-bit hash of
/// them, and the modification time.
///
/// [`FileStamp::same_content`] (length and hash) is what decides whether a
/// file changed; the time alone does not, so a file touched by another
/// program without a change in content still counts as unchanged. The hash
/// is not stable across builds: keep stamps in memory, do not store them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileStamp {
    size: u64,
    hash: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn of(bytes: &[u8], modified: Option<SystemTime>) -> Self {
        let mut hasher = std::hash::DefaultHasher::new();
        hasher.write(bytes);
        FileStamp {
            size: bytes.len() as u64,
            hash: hasher.finish(),
            modified,
        }
    }

    /// Size in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Modification time, if the file system reports one.
    pub fn modified(&self) -> Option<SystemTime> {
        self.modified
    }

    /// True if both stamps describe the same bytes (same length and hash).
    pub fn same_content(&self, other: &FileStamp) -> bool {
        self.size == other.size && self.hash == other.hash
    }
}

/// A UTF-8 text file as an editor holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextFile {
    /// The content with `\n` line breaks (`\r\n` is converted on reading and
    /// restored on writing).
    pub text: String,
    /// The file starts with a UTF-8 byte order mark (kept on writing).
    pub bom: bool,
    /// The line ending used for every line on writing: the one most lines
    /// had when read (`Lf` for an empty file or a tie). A file that mixed
    /// both is written with this one only.
    pub line_ending: LineEnding,
    /// The bytes as read. Pass it as `expected` to
    /// [`Workspace::write_text`] to refuse overwriting outside changes.
    pub stamp: FileStamp,
}

impl TextFile {
    /// A new file: `\n` line breaks, no BOM. Its stamp is that of an empty
    /// file.
    pub fn new(text: impl Into<String>) -> Self {
        TextFile {
            text: text.into(),
            bom: false,
            line_ending: LineEnding::Lf,
            stamp: FileStamp::of(b"", None),
        }
    }

    /// Decodes file bytes; `None` if they are not UTF-8 (after a BOM).
    pub fn decode(bytes: &[u8], modified: Option<SystemTime>) -> Option<Self> {
        let stamp = FileStamp::of(bytes, modified);
        let bom = bytes.starts_with(BOM);
        let body = if bom { &bytes[BOM.len()..] } else { bytes };
        let s = std::str::from_utf8(body).ok()?;
        let crlf = s.matches("\r\n").count();
        let lf = s.matches('\n').count() - crlf;
        Some(TextFile {
            text: if crlf > 0 {
                s.replace("\r\n", "\n")
            } else {
                s.to_owned()
            },
            bom,
            line_ending: if crlf > lf {
                LineEnding::CrLf
            } else {
                LineEnding::Lf
            },
            stamp,
        })
    }

    /// The bytes to write: the BOM if any, and `\n` as the line ending.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.text.len() + BOM.len());
        if self.bom {
            out.extend_from_slice(BOM);
        }
        match self.line_ending {
            LineEnding::Lf => out.extend_from_slice(self.text.as_bytes()),
            LineEnding::CrLf => {
                for &b in self.text.as_bytes() {
                    if b == b'\n' {
                        out.push(b'\r');
                    }
                    out.push(b);
                }
            }
        }
        out
    }
}

/// What is at a file path: the folder it is in, and the entry.
struct Slot {
    dir: PathBuf,
    abs: PathBuf,
    state: SlotState,
}

enum SlotState {
    Missing,
    Dir,
    File,
}

impl Workspace {
    /// Reads a UTF-8 text file (see [`TextFile`]).
    ///
    /// Refused (`InvalidOperation`): a folder, a link (the last component;
    /// links in parent folders are followed when they stay inside the
    /// root), and bytes that are not UTF-8, so that saving can not destroy
    /// text in another encoding.
    pub fn read_text(&self, path: &RelPath) -> Result<TextFile> {
        let slot = self.slot(path)?;
        match slot.state {
            SlotState::Missing => Err(FsError::NotFound(path.label())),
            SlotState::Dir => Err(FsError::invalid(path.label(), "this is a folder")),
            SlotState::File => {
                let (bytes, modified) =
                    read_file(&slot.abs).map_err(|e| FsError::from_io(path.label(), e))?;
                TextFile::decode(&bytes, modified)
                    .ok_or_else(|| FsError::invalid(path.label(), "the file is not UTF-8 text"))
            }
        }
    }

    /// The stamp of the file on disk now (`None` if it, or its folder, does
    /// not exist), to notice outside changes without reading the file into
    /// an editor. Reads and hashes the whole file.
    pub fn stamp(&self, path: &RelPath) -> Result<Option<FileStamp>> {
        let slot = match self.slot(path) {
            Ok(slot) => slot,
            Err(FsError::NotFound(_) | FsError::NotADirectory(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        match slot.state {
            SlotState::Missing => Ok(None),
            SlotState::Dir => Err(FsError::invalid(path.label(), "this is a folder")),
            SlotState::File => match read_file(&slot.abs) {
                Ok((bytes, modified)) => Ok(Some(FileStamp::of(&bytes, modified))),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(FsError::from_io(path.label(), e)),
            },
        }
    }

    /// Saves `file` at `path` and returns the new stamp.
    ///
    /// The bytes ([`TextFile::encode`]) go to a new hidden file in the same
    /// folder, are flushed to disk, and then atomically replace the target
    /// (`MoveFileExW` with write-through on Windows, `rename` and a folder
    /// sync elsewhere), so the target is never truncated and a failure
    /// leaves it as it was, with no temporary file behind.
    ///
    /// With `expected`, the save is refused with [`FsError::Conflict`] and
    /// nothing is written if the file no longer has those bytes: changed,
    /// deleted (also its folder), or replaced by a folder. The check runs
    /// right before the replace; a change in the moment between the two is
    /// not noticed. With `None` the file is created or overwritten.
    ///
    /// Refused like the other operations: paths outside the root (also
    /// through linked folders) and inside `.git`, a link as the last
    /// component, a folder, a new name that is not valid. Replacing makes a
    /// new file: Unix permissions are copied, but hard links to the old
    /// file keep the old content, and on Windows attributes such as hidden
    /// and its ACL are not carried over.
    pub fn write_text(
        &self,
        path: &RelPath,
        file: &TextFile,
        expected: Option<&FileStamp>,
    ) -> Result<FileStamp> {
        let label = path.label();
        let slot = match self.slot(path) {
            Ok(slot) => slot,
            Err(FsError::NotFound(_) | FsError::NotADirectory(_)) if expected.is_some() => {
                return Err(FsError::Conflict(label));
            }
            Err(e) => return Err(e),
        };
        match (&slot.state, expected) {
            (SlotState::Missing | SlotState::Dir, Some(_)) => return Err(FsError::Conflict(label)),
            (SlotState::Dir, None) => return Err(FsError::invalid(label, "this is a folder")),
            (SlotState::Missing, None) => check_name(path.name().unwrap_or_default())?,
            (SlotState::File, _) => {}
        }
        let bytes = file.encode();
        let io_err = |e| FsError::from_io(path.label(), e);
        let (temp, mut handle) = TempFile::create(&slot.dir).map_err(io_err)?;
        handle
            .write_all(&bytes)
            .and_then(|()| handle.sync_all())
            .map_err(io_err)?;
        // Closed before the rename: Windows can not rename an open file.
        drop(handle);
        #[cfg(unix)]
        if let Ok(meta) = fs::metadata(&slot.abs) {
            // Best effort: the new file should keep the old one's mode.
            let _ = fs::set_permissions(&temp.path, meta.permissions());
        }
        if let Some(expected) = expected {
            let now = current_stamp(&slot.abs).map_err(io_err)?;
            if !now.is_some_and(|now| now.same_content(expected)) {
                return Err(FsError::Conflict(label));
            }
        }
        platform::replace_file(&temp.path, &slot.abs).map_err(io_err)?;
        temp.keep();
        let modified = fs::symlink_metadata(&slot.abs)
            .ok()
            .and_then(|m| m.modified().ok());
        Ok(FileStamp::of(&bytes, modified))
    }

    /// The folder and the entry for a file path, without following the
    /// last component.
    fn slot(&self, rel: &RelPath) -> Result<Slot> {
        self.guard_git(rel)?;
        let (Some(parent), Some(name)) = (rel.parent(), rel.name()) else {
            return Err(FsError::invalid(".", "not allowed on the workspace root"));
        };
        let dir = self.existing_dir(&parent)?;
        let given = dir.join(name);
        let meta = match fs::symlink_metadata(&given) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Ok(Slot {
                    dir,
                    abs: given,
                    state: SlotState::Missing,
                });
            }
            Err(e) => return Err(FsError::from_io(rel.label(), e)),
        };
        if meta.file_type().is_symlink() {
            return Err(FsError::invalid(rel.label(), "the file is a link"));
        }
        // Keep the name as stored on disk, so a save never changes its case.
        let disk = self.disk_name(&given, &meta, rel)?;
        if is_git_name(&disk) {
            return Err(git_error(rel));
        }
        let abs = if disk == name { given } else { dir.join(&disk) };
        let state = if meta.is_dir() {
            SlotState::Dir
        } else {
            SlotState::File
        };
        Ok(Slot { dir, abs, state })
    }
}

/// The bytes and modification time of a file.
fn read_file(path: &Path) -> io::Result<(Vec<u8>, Option<SystemTime>)> {
    let mut file = File::open(path)?;
    let modified = file.metadata()?.modified().ok();
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok((bytes, modified))
}

/// The stamp of what is at `path` now; `None` if it is missing or is not
/// a regular file.
fn current_stamp(path: &Path) -> io::Result<Option<FileStamp>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    match read_file(path) {
        Ok((bytes, modified)) => Ok(Some(FileStamp::of(&bytes, modified))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A temporary file next to the target, removed on drop unless kept.
struct TempFile {
    path: PathBuf,
    kept: bool,
}

impl TempFile {
    /// Creates a new, hidden, uniquely named file in `dir`, open for writing.
    fn create(dir: &Path) -> io::Result<(TempFile, File)> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        for _ in 0..100 {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let name = format!(".~save-{:x}-{n:x}-{nanos:x}.tmp", std::process::id());
            let path = dir.join(name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok((TempFile { path, kept: false }, file)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "no free name for a temporary file",
        ))
    }

    /// The file was renamed into place: nothing to remove.
    fn keep(mut self) {
        self.kept = true;
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.kept {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(bytes: &[u8]) -> Vec<u8> {
        TextFile::decode(bytes, None).unwrap().encode()
    }

    #[test]
    fn line_endings_and_bom_round_trip() {
        for bytes in [
            &b""[..],
            b"a\nb\n",
            b"a\r\nb\r\n",
            b"\xEF\xBB\xBFa\r\nb",
            b"\xEF\xBB\xBF",
            b"no newline",
            b"\r\r\n",
            b"lone\rcr\n",
            "日本語\r\nテキスト\r\n".as_bytes(),
        ] {
            assert_eq!(
                round_trip(bytes),
                bytes,
                "{:?}",
                String::from_utf8_lossy(bytes)
            );
        }
        let f = TextFile::decode(b"\xEF\xBB\xBFa\r\nb\r\nc\n", None).unwrap();
        assert_eq!(
            (f.text.as_str(), f.bom, f.line_ending),
            ("a\nb\nc\n", true, LineEnding::CrLf)
        );
        // Mixed files take the majority (a tie is Lf).
        assert_eq!(round_trip(b"a\r\nb\nc\r\n"), b"a\r\nb\r\nc\r\n");
        assert_eq!(round_trip(b"a\r\nb\n"), b"a\nb\n");
        assert!(TextFile::decode(b"\xFF\xFEa\x00", None).is_none());
        assert!(TextFile::decode(b"ok \x82\xA0", None).is_none());
    }

    #[test]
    fn stamps_compare_content() {
        let a = FileStamp::of(b"same", None);
        let b = FileStamp::of(b"same", Some(SystemTime::now()));
        assert!(a.same_content(&b));
        assert_ne!(a, b);
        assert!(!a.same_content(&FileStamp::of(b"sAme", None)));
        assert!(!a.same_content(&FileStamp::of(b"same ", None)));
        assert_eq!(a.size(), 4);
        assert_eq!(TextFile::new("x").stamp, FileStamp::of(b"", None));
    }
}
