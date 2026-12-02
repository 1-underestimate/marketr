//! Reading and writing note files without losing what the user wrote.
//!
//! One thread does all of it, in the order asked, so two saves of the same
//! note can never land out of order. For each open note (a `NoteId`) it
//! remembers what the file held when that note last read or wrote it (its
//! stamp: length, content hash and time). A save first checks that the file
//! on disk still holds that: if something else changed it in between
//! (another program, or the same file open in another pane), nothing is
//! written and the save reports a conflict.
//!
//! The reading and the writing themselves are app-core's
//! (`Workspace::read_text` and `write_text`): a temporary file in the same
//! folder, flushed to disk, replaces the note atomically; a file that is not
//! UTF-8 is refused instead of being read with losses and then ruined by a
//! save; nothing outside the open folder is touched. The text in memory
//! always has `\n` line ends; the file keeps the line ends and the
//! byte-order mark it had.
//!
//! No GPUI; tested against temporary folders.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use app_core::{FileStamp, FsError, LineEnding, RelPath, TextFile, Workspace};
use futures::channel::oneshot;

use crate::tree_model;

/// Notes bigger than this are not opened for editing.
pub const MAX_NOTE_BYTES: u64 = 1_000_000;

/// How long a flush waits for the writer before giving up.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);

/// One open note. The same file open twice is two notes, so each notices
/// what the other saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NoteId(u64);

impl NoteId {
    /// An id no other open note has.
    pub fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// Where a note's file is: the open folder, and the path inside it with
/// forward slashes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotePath {
    pub root: PathBuf,
    pub rel: String,
}

impl NotePath {
    pub fn new(root: impl Into<PathBuf>, rel: impl Into<String>) -> Self {
        Self {
            root: root.into(),
            rel: rel.into(),
        }
    }

    fn abs(&self) -> PathBuf {
        self.root.join(&self.rel)
    }
}

/// A note as read: its text with `\n` line ends, and how the file wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub text: String,
    pub format: Format,
}

/// How a note file writes its text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Format {
    /// Lines end with `\r\n`.
    pub crlf: bool,
    /// The file starts with a UTF-8 byte-order mark.
    pub bom: bool,
}

/// Why a note could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Bigger than `MAX_NOTE_BYTES`; the size in bytes.
    TooLarge(u64),
    /// A sentence saying why (missing, not UTF-8 text, no permission...).
    Failed(String),
}

/// What a save did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    Written,
    /// The file changed on disk since it was read; nothing was written.
    Conflict,
    /// A sentence saying why.
    Failed(String),
}

/// Whether a file is still what was last read or written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnDisk {
    Same,
    Changed,
    Missing,
}

/// Work on an open folder (or on why it cannot be opened).
type FolderWork = Box<dyn FnOnce(Result<&Workspace, FsError>) + Send>;

enum Message {
    Load(NoteId, NotePath, oneshot::Sender<Result<Loaded, LoadError>>),
    Save {
        id: NoteId,
        path: NotePath,
        text: String,
        format: Format,
        /// Write even if the file changed on disk.
        force: bool,
        reply: oneshot::Sender<Saved>,
    },
    Check(NoteId, NotePath, oneshot::Sender<OnDisk>),
    Adopt(NoteId, NotePath),
    Forget(NoteId),
    Folder(PathBuf, FolderWork),
    Flush(mpsc::Sender<()>),
}

/// The thread that reads and writes notes. Dropping it finishes what is
/// queued first.
pub struct NoteWriter {
    sender: Option<Sender<Message>>,
    thread: Option<JoinHandle<()>>,
}

impl NoteWriter {
    pub fn spawn() -> Self {
        let (sender, receiver) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("note-writer".into())
            .spawn(move || Worker::default().run(&receiver))
            .ok();
        Self {
            sender: thread.is_some().then_some(sender),
            thread,
        }
    }

    fn send(&self, message: Message) {
        if let Some(sender) = &self.sender {
            // A closed channel drops the reply sender: the asker sees a
            // cancelled answer.
            let _ = sender.send(message);
        }
    }

    /// Reads the file at `path` for note `id`. What it held is remembered
    /// for that note's later saves.
    pub fn load(&self, id: NoteId, path: NotePath) -> oneshot::Receiver<Result<Loaded, LoadError>> {
        let (reply, answer) = oneshot::channel();
        self.send(Message::Load(id, path, reply));
        answer
    }

    /// Queues `text` to be written to `path`. Unless `force`, a file that
    /// changed on disk since note `id` last read or wrote it is left alone
    /// and the answer is `Saved::Conflict`.
    pub fn save(
        &self,
        id: NoteId,
        path: NotePath,
        text: String,
        format: Format,
        force: bool,
    ) -> oneshot::Receiver<Saved> {
        let (reply, answer) = oneshot::channel();
        self.send(Message::Save {
            id,
            path,
            text,
            format,
            force,
            reply,
        });
        answer
    }

    /// Whether the file at `path` is still what note `id` last read or
    /// wrote.
    pub fn check(&self, id: NoteId, path: NotePath) -> oneshot::Receiver<OnDisk> {
        let (reply, answer) = oneshot::channel();
        self.send(Message::Check(id, path, reply));
        answer
    }

    /// Note `id`'s file is now at `path` (it was renamed or moved by the
    /// app): the file as it is there becomes what the note last saw, with
    /// no read. Queued after any save still waiting for the old place.
    pub fn adopt(&self, id: NoteId, path: NotePath) {
        self.send(Message::Adopt(id, path));
    }

    /// Stops remembering note `id` (it was closed).
    pub fn forget(&self, id: NoteId) {
        self.send(Message::Forget(id));
    }

    /// Runs `work` on the folder at `root`, on this thread, after what is
    /// queued so far: for the other files of the folder that the app saves
    /// by itself. A flush waits for it too.
    pub fn with_folder<T: Send + 'static>(
        &self,
        root: PathBuf,
        work: impl FnOnce(&Workspace) -> Result<T, FsError> + Send + 'static,
    ) -> oneshot::Receiver<Result<T, FsError>> {
        let (reply, answer) = oneshot::channel();
        let work = move |folder: Result<&Workspace, FsError>| {
            let _ = reply.send(folder.and_then(work));
        };
        self.send(Message::Folder(root, Box::new(work)));
        answer
    }

    /// Waits until everything queued so far is done. False when the writer
    /// did not answer in time.
    pub fn flush(&self) -> bool {
        let Some(sender) = &self.sender else {
            return false;
        };
        let (done, answer) = mpsc::channel();
        sender.send(Message::Flush(done)).is_ok() && answer.recv_timeout(FLUSH_TIMEOUT).is_ok()
    }
}

impl Drop for NoteWriter {
    fn drop(&mut self) {
        // Closing the channel ends the loop once the queue is empty.
        self.sender = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The writer thread's state.
#[derive(Default)]
struct Worker {
    /// What each open note's file held when the note last read or wrote
    /// it. `None`: there was no file.
    known: HashMap<NoteId, Option<FileStamp>>,
    /// The open folders, opened once each.
    folders: HashMap<PathBuf, Workspace>,
}

impl Worker {
    fn run(mut self, receiver: &Receiver<Message>) {
        while let Ok(message) = receiver.recv() {
            match message {
                Message::Load(id, path, reply) => {
                    let _ = reply.send(self.load(id, &path));
                }
                Message::Save {
                    id,
                    path,
                    text,
                    format,
                    force,
                    reply,
                } => {
                    let _ = reply.send(self.save(id, &path, text, format, force));
                }
                Message::Check(id, path, reply) => {
                    let _ = reply.send(self.check(id, &path));
                }
                Message::Adopt(id, path) => {
                    let stamp = self
                        .place(&path)
                        .and_then(|(folder, rel)| folder.stamp(&rel))
                        .ok()
                        .flatten();
                    self.known.insert(id, stamp);
                }
                Message::Forget(id) => {
                    self.known.remove(&id);
                }
                Message::Folder(root, work) => work(self.folder(&root)),
                Message::Flush(done) => {
                    let _ = done.send(());
                }
            }
        }
    }

    /// The opened folder of `path` and the path inside it.
    fn place(&mut self, path: &NotePath) -> Result<(&Workspace, RelPath), FsError> {
        let rel = RelPath::new(&path.rel)?;
        Ok((self.folder(&path.root)?, rel))
    }

    /// The opened folder at `root`.
    fn folder(&mut self, root: &Path) -> Result<&Workspace, FsError> {
        if !self.folders.contains_key(root) {
            let folder = Workspace::open(root)?;
            self.folders.insert(root.to_path_buf(), folder);
        }
        Ok(&self.folders[root])
    }

    fn load(&mut self, id: NoteId, path: &NotePath) -> Result<Loaded, LoadError> {
        let failed = |error: FsError| LoadError::Failed(tree_model::error_text(&error));
        // Before reading: a huge file is not pulled into memory first.
        if let Ok(meta) = fs::metadata(path.abs()) {
            if meta.is_file() && meta.len() > MAX_NOTE_BYTES {
                return Err(LoadError::TooLarge(meta.len()));
            }
        }
        let (folder, rel) = self.place(path).map_err(failed)?;
        let file = folder.read_text(&rel).map_err(failed)?;
        self.known.insert(id, Some(file.stamp));
        Ok(Loaded {
            text: file.text,
            format: Format {
                crlf: file.line_ending == LineEnding::CrLf,
                bom: file.bom,
            },
        })
    }

    fn save(&mut self, id: NoteId, path: &NotePath, text: String, format: Format, force: bool) -> Saved {
        let expected = self.known.get(&id).copied().flatten();
        let written = self.place(path).and_then(|(folder, rel)| {
            let mut file = TextFile::new(text);
            file.bom = format.bom;
            file.line_ending = if format.crlf {
                LineEnding::CrLf
            } else {
                LineEnding::Lf
            };
            match (force, expected) {
                (true, _) => folder.write_text(&rel, &file, None),
                (false, Some(stamp)) => folder.write_text(&rel, &file, Some(&stamp)),
                // A note that was never read here must not exist yet: a
                // file that appeared in the meantime is someone else's.
                (false, None) => match folder.stamp(&rel)? {
                    None => {
                        // Its folder may be as new as the note.
                        folder.create_dir_all(&rel.parent().unwrap_or_default())?;
                        folder.write_text(&rel, &file, None)
                    }
                    Some(_) => Err(FsError::Conflict(path.rel.clone())),
                },
            }
        });
        match written {
            Ok(stamp) => {
                self.known.insert(id, Some(stamp));
                Saved::Written
            }
            Err(FsError::Conflict(_)) => Saved::Conflict,
            Err(error) => Saved::Failed(tree_model::error_text(&error)),
        }
    }

    fn check(&mut self, id: NoteId, path: &NotePath) -> OnDisk {
        let Some(meta) = fs::metadata(path.abs()).ok().filter(fs::Metadata::is_file) else {
            return OnDisk::Missing;
        };
        let Some(then) = self.known.get(&id).copied().flatten() else {
            return OnDisk::Changed;
        };
        // The cheap look first: same length and time is the same file.
        if meta.len() == then.size() && meta.modified().ok() == then.modified() {
            return OnDisk::Same;
        }
        // Touched: only a different content counts as a change.
        let now = self
            .place(path)
            .and_then(|(folder, rel)| folder.stamp(&rel));
        match now {
            Ok(Some(now)) if now.same_content(&then) => {
                self.known.insert(id, Some(now));
                OnDisk::Same
            }
            Ok(None) => OnDisk::Missing,
            _ => OnDisk::Changed,
        }
    }
}

#[cfg(test)]
mod tests {
    use futures::executor::block_on;

    use super::*;

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn at(dir: &tempfile::TempDir, rel: &str) -> NotePath {
        NotePath::new(dir.path(), rel)
    }

    #[test]
    fn a_note_is_read_changed_and_written_back_in_its_own_format() {
        let dir = folder();
        let path = dir.path().join("note.md");
        fs::write(&path, b"\xEF\xBB\xBF# Title\r\n\r\nbody\r\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, at(&dir, "note.md"))).unwrap().unwrap();
        assert_eq!(loaded.text, "# Title\n\nbody\n");
        assert_eq!(loaded.format, Format { crlf: true, bom: true });

        let text = format!("{}more\n", loaded.text);
        let saved = block_on(writer.save(id, at(&dir, "note.md"), text, loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(fs::read(&path).unwrap(), b"\xEF\xBB\xBF# Title\r\n\r\nbody\r\nmore\r\n");
        // Saving again needs no reload, and leaves no temporary file.
        let saved = block_on(writer.save(id, at(&dir, "note.md"), "x\n".into(), loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(names(dir.path()), ["note.md"]);
        assert_eq!(block_on(writer.check(id, at(&dir, "note.md"))).unwrap(), OnDisk::Same);
    }

    #[test]
    fn a_change_from_outside_is_a_conflict_and_nothing_is_written() {
        let dir = folder();
        let path = dir.path().join("note.md");
        fs::write(&path, "one\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, at(&dir, "note.md"))).unwrap().unwrap();

        // Another program writes the note.
        fs::write(&path, "written by something else\n").unwrap();
        assert_eq!(block_on(writer.check(id, at(&dir, "note.md"))).unwrap(), OnDisk::Changed);
        let saved = block_on(writer.save(id, at(&dir, "note.md"), "mine\n".into(), loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Conflict);
        assert_eq!(fs::read_to_string(&path).unwrap(), "written by something else\n");

        // The user chooses to keep theirs.
        let saved = block_on(writer.save(id, at(&dir, "note.md"), "mine\n".into(), loaded.format, true)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine\n");
        // And reloading takes the file as the new starting point.
        fs::write(&path, "outside again, longer\n").unwrap();
        block_on(writer.load(id, at(&dir, "note.md"))).unwrap().unwrap();
        let saved =
            block_on(writer.save(id, at(&dir, "note.md"), "after reload\n".into(), loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Written);
    }

    #[test]
    fn a_file_rewritten_with_the_same_content_is_not_a_change() {
        let dir = folder();
        let path = dir.path().join("note.md");
        fs::write(&path, "same\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, at(&dir, "note.md"))).unwrap().unwrap();
        // A sync tool rewrites the file byte for byte, at a later time.
        thread::sleep(Duration::from_millis(30));
        fs::write(&path, "same\n").unwrap();
        assert_eq!(block_on(writer.check(id, at(&dir, "note.md"))).unwrap(), OnDisk::Same);
        let saved = block_on(writer.save(id, at(&dir, "note.md"), "mine\n".into(), loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Written);
    }

    #[test]
    fn a_deleted_note_is_a_conflict_and_a_new_note_is_created() {
        let dir = folder();
        let path = dir.path().join("gone.md");
        fs::write(&path, "x\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        block_on(writer.load(id, at(&dir, "gone.md"))).unwrap().unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(block_on(writer.check(id, at(&dir, "gone.md"))).unwrap(), OnDisk::Missing);
        let saved = block_on(writer.save(id, at(&dir, "gone.md"), "y\n".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Conflict);
        assert!(!path.exists());

        // A note that never existed is created; one that appeared in the
        // meantime is not overwritten.
        let id = NoteId::next();
        let saved = block_on(writer.save(id, at(&dir, "new.md"), "hello\n".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(fs::read_to_string(dir.path().join("new.md")).unwrap(), "hello\n");
        let (taken, id) = (dir.path().join("taken.md"), NoteId::next());
        fs::write(&taken, "someone else's\n").unwrap();
        let saved = block_on(writer.save(id, at(&dir, "taken.md"), "mine\n".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Conflict);
        assert_eq!(fs::read_to_string(&taken).unwrap(), "someone else's\n");
    }

    #[test]
    fn a_new_note_in_a_new_folder_makes_the_folder() {
        let dir = folder();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let place = at(&dir, "boards/storyboard.md");
        assert!(block_on(writer.load(id, place.clone())).unwrap().is_err());
        assert!(names(dir.path()).is_empty());
        let saved = block_on(writer.save(id, place.clone(), "x\n".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(fs::read_to_string(dir.path().join("boards/storyboard.md")).unwrap(), "x\n");
        // Deleted with its folder, the note does not come back by itself.
        fs::remove_dir_all(dir.path().join("boards")).unwrap();
        let saved = block_on(writer.save(id, place, "y\n".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Conflict);
        assert!(names(dir.path()).is_empty());
    }

    #[test]
    fn other_work_on_the_folder_runs_in_order_and_a_flush_waits_for_it() {
        let dir = folder();
        let writer = NoteWriter::spawn();
        let root = dir.path().to_path_buf();
        for n in 1..=5 {
            let write = move |folder: &Workspace| {
                thread::sleep(Duration::from_millis(5));
                folder.write_text(&RelPath::new("n.txt")?, &TextFile::new(n.to_string()), None)
            };
            drop(writer.with_folder(root.clone(), write));
        }
        assert!(writer.flush());
        assert_eq!(fs::read_to_string(dir.path().join("n.txt")).unwrap(), "5");
        // A folder that is not there is an error, not a panic.
        let gone = writer.with_folder(root.join("gone"), |_| Ok(()));
        assert!(block_on(gone).unwrap().is_err());
    }

    #[test]
    fn the_same_file_open_twice_notices_the_other_notes_save() {
        let dir = folder();
        let path = dir.path().join("note.md");
        fs::write(&path, "start\n").unwrap();
        let writer = NoteWriter::spawn();
        let (first, second) = (NoteId::next(), NoteId::next());
        let place = at(&dir, "note.md");
        let loaded = block_on(writer.load(first, place.clone())).unwrap().unwrap();
        block_on(writer.load(second, place.clone())).unwrap().unwrap();

        let saved = block_on(writer.save(first, place.clone(), "from the first pane\n".into(), loaded.format, false));
        assert_eq!(saved.unwrap(), Saved::Written);
        // The second note sees a file it did not write, and does not
        // overwrite it with its older text.
        assert_eq!(block_on(writer.check(first, place.clone())).unwrap(), OnDisk::Same);
        assert_eq!(block_on(writer.check(second, place.clone())).unwrap(), OnDisk::Changed);
        let saved = block_on(writer.save(second, place.clone(), "stale\n".into(), loaded.format, false));
        assert_eq!(saved.unwrap(), Saved::Conflict);
        assert_eq!(fs::read_to_string(&path).unwrap(), "from the first pane\n");

        // Once closed, a note's id is forgotten: a new note starts clean.
        writer.forget(second);
        assert_eq!(block_on(writer.check(second, place)).unwrap(), OnDisk::Changed);
    }

    #[test]
    fn a_renamed_note_keeps_saving_at_its_new_place() {
        let dir = folder();
        let (old, new) = (dir.path().join("old.md"), dir.path().join("new.md"));
        fs::write(&old, "text\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, at(&dir, "old.md"))).unwrap().unwrap();

        fs::rename(&old, &new).unwrap();
        // A save that was still waiting for the old place writes nothing:
        // the note is not brought back under its old name.
        let late = block_on(writer.save(id, at(&dir, "old.md"), "late\n".into(), loaded.format, false)).unwrap();
        assert_eq!(late, Saved::Conflict);
        assert!(!old.exists());

        writer.adopt(id, at(&dir, "new.md"));
        assert_eq!(block_on(writer.check(id, at(&dir, "new.md"))).unwrap(), OnDisk::Same);
        let saved = block_on(writer.save(id, at(&dir, "new.md"), "more text\n".into(), loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(fs::read_to_string(&new).unwrap(), "more text\n");
        assert_eq!(names(dir.path()), ["new.md"]);
    }

    #[test]
    fn saves_land_in_the_order_asked_and_a_flush_waits_for_them() {
        let dir = folder();
        let path = dir.path().join("note.md");
        fs::write(&path, "0\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, at(&dir, "note.md"))).unwrap().unwrap();
        // Answers are not awaited: the queue alone keeps the order.
        let answers: Vec<_> = (1..=20)
            .map(|n| writer.save(id, at(&dir, "note.md"), format!("{n}\n"), loaded.format, false))
            .collect();
        assert!(writer.flush());
        assert_eq!(fs::read_to_string(&path).unwrap(), "20\n");
        for answer in answers {
            assert_eq!(block_on(answer).unwrap(), Saved::Written);
        }
        assert_eq!(names(dir.path()), ["note.md"]);
    }

    #[test]
    fn dropping_the_writer_finishes_what_is_queued() {
        let dir = folder();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let _answer = writer.save(id, at(&dir, "note.md"), "last words\n".into(), Format::default(), false);
        drop(writer);
        assert_eq!(fs::read_to_string(dir.path().join("note.md")).unwrap(), "last words\n");
    }

    #[test]
    fn notes_that_cannot_be_read_say_why() {
        let dir = folder();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let missing = block_on(writer.load(id, at(&dir, "missing.md"))).unwrap();
        assert!(matches!(missing, Err(LoadError::Failed(_))));

        fs::write(dir.path().join("big.md"), vec![b'a'; MAX_NOTE_BYTES as usize + 1]).unwrap();
        let loaded = block_on(writer.load(id, at(&dir, "big.md"))).unwrap();
        assert_eq!(loaded, Err(LoadError::TooLarge(MAX_NOTE_BYTES + 1)));

        // A folder where the note should be: the save fails, and says so.
        fs::create_dir(dir.path().join("folder.md")).unwrap();
        let saved = block_on(writer.save(id, at(&dir, "folder.md"), "x".into(), Format::default(), true)).unwrap();
        assert!(matches!(saved, Saved::Failed(_)));
        assert_eq!(names(dir.path()), ["big.md", "folder.md"]);
    }

    #[test]
    fn a_file_in_another_encoding_is_refused_and_left_as_it_is() {
        let dir = folder();
        let path = dir.path().join("sjis.txt");
        // "日本語" in Shift_JIS: not UTF-8.
        let bytes = [0x93, 0xFA, 0x96, 0x7B, 0x8C, 0xEA];
        fs::write(&path, bytes).unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, at(&dir, "sjis.txt"))).unwrap();
        assert!(matches!(loaded, Err(LoadError::Failed(_))), "{loaded:?}");
        // Nothing was read, so a save has nothing to stand on: the file
        // keeps its bytes.
        let saved = block_on(writer.save(id, at(&dir, "sjis.txt"), "x".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Conflict);
        assert_eq!(fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn nothing_outside_the_folder_is_read_or_written() {
        let outer = folder();
        let inner = outer.path().join("vault");
        fs::create_dir(&inner).unwrap();
        fs::write(outer.path().join("secret.md"), "outside\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let place = NotePath::new(&inner, "../secret.md");
        assert!(matches!(
            block_on(writer.load(id, place.clone())).unwrap(),
            Err(LoadError::Failed(_))
        ));
        let saved = block_on(writer.save(id, place, "changed\n".into(), Format::default(), true)).unwrap();
        assert!(matches!(saved, Saved::Failed(_)));
        assert_eq!(fs::read_to_string(outer.path().join("secret.md")).unwrap(), "outside\n");
    }
}
