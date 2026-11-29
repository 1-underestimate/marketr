//! Reading and writing note files without losing what the user wrote.
//!
//! One thread does all of it, in the order asked, so two saves of the same
//! note can never land out of order. For each open note (a `NoteId`) it
//! remembers what the file looked like when that note last read or wrote it
//! (its stamp). A save first checks that the file on disk still has that
//! stamp: if something else changed the file in between (another program,
//! or the same file open in another pane), nothing is written and the save
//! reports a conflict. Writing
//! goes to a temporary file in the same folder, flushed to disk, which then
//! replaces the note, so a crash never leaves half a note.
//!
//! The text in memory always has `\n` line ends; the file keeps the line
//! ends and the byte-order mark it had.
//!
//! No GPUI; tested against temporary folders.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

use futures::channel::oneshot;

/// Notes bigger than this are not opened for editing.
pub const MAX_NOTE_BYTES: u64 = 1_000_000;

/// How long a flush waits for the writer before giving up.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);

const BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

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

/// What a file looked like on disk: enough to notice a change from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
}

fn stamp_of(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    meta.is_file().then(|| Stamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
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
    Failed(String),
}

/// What a save did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    Written,
    /// The file changed on disk since it was read; nothing was written.
    Conflict,
    Failed(String),
}

/// Whether a file is still what was last read or written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnDisk {
    Same,
    Changed,
    Missing,
}

/// Bytes as text: a leading byte-order mark is dropped, `\r\n` becomes
/// `\n`, and bytes that are not UTF-8 show as replacement characters.
pub fn decode(bytes: &[u8]) -> Loaded {
    let (bom, bytes) = match bytes.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let text = String::from_utf8_lossy(bytes);
    // The file's own convention: the kind of line end it has more of.
    let crlf_ends = text.matches("\r\n").count();
    let lf_ends = text.matches('\n').count() - crlf_ends;
    let crlf = crlf_ends > lf_ends;
    let text = if crlf_ends > 0 {
        text.replace("\r\n", "\n")
    } else {
        text.into_owned()
    };
    Loaded {
        text,
        format: Format { crlf, bom },
    }
}

/// Text as the bytes its file holds.
pub fn encode(text: &str, format: Format) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if format.bom {
        bytes.extend_from_slice(BOM);
    }
    if format.crlf {
        // Lone `\n` only: text that somehow holds `\r\n` is not doubled.
        let normal = text.replace("\r\n", "\n");
        bytes.extend_from_slice(normal.replace('\n', "\r\n").as_bytes());
    } else {
        bytes.extend_from_slice(text.as_bytes());
    }
    bytes
}

fn read(path: &Path) -> Result<Loaded, LoadError> {
    let failed = |error: io::Error| LoadError::Failed(error.kind().to_string());
    let meta = fs::metadata(path).map_err(failed)?;
    if meta.len() > MAX_NOTE_BYTES {
        return Err(LoadError::TooLarge(meta.len()));
    }
    Ok(decode(&fs::read(path).map_err(failed)?))
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Replaces `path` with `bytes` through a temporary file beside it. The
/// note keeps its old content until the new one is safely on disk.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let mut temp_name = std::ffi::OsString::from(".");
    temp_name.push(name);
    temp_name.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let temp = path.with_file_name(temp_name);
    let written = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

enum Message {
    Load(NoteId, PathBuf, oneshot::Sender<Result<Loaded, LoadError>>),
    Save {
        id: NoteId,
        path: PathBuf,
        text: String,
        format: Format,
        /// Write even if the file changed on disk.
        force: bool,
        reply: oneshot::Sender<Saved>,
    },
    Check(NoteId, PathBuf, oneshot::Sender<OnDisk>),
    Adopt(NoteId, PathBuf),
    Forget(NoteId),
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
            .spawn(move || work(&receiver))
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

    /// Reads the file at `path` for note `id`. Its stamp is remembered for
    /// that note's later saves.
    pub fn load(&self, id: NoteId, path: PathBuf) -> oneshot::Receiver<Result<Loaded, LoadError>> {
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
        path: PathBuf,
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
    pub fn check(&self, id: NoteId, path: PathBuf) -> oneshot::Receiver<OnDisk> {
        let (reply, answer) = oneshot::channel();
        self.send(Message::Check(id, path, reply));
        answer
    }

    /// Note `id`'s file is now at `path` (it was renamed or moved by the
    /// app): the file as it is there becomes what the note last saw, with
    /// no read. Queued after any save still waiting for the old place.
    pub fn adopt(&self, id: NoteId, path: PathBuf) {
        self.send(Message::Adopt(id, path));
    }

    /// Stops remembering note `id` (it was closed).
    pub fn forget(&self, id: NoteId) {
        self.send(Message::Forget(id));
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

fn work(receiver: &Receiver<Message>) {
    // What each open note's file looked like when the note last read or
    // wrote it. `None`: there was no file.
    let mut known: HashMap<NoteId, Option<Stamp>> = HashMap::new();
    while let Ok(message) = receiver.recv() {
        match message {
            Message::Load(id, path, reply) => {
                let loaded = read(&path);
                if loaded.is_ok() {
                    known.insert(id, stamp_of(&path));
                }
                let _ = reply.send(loaded);
            }
            Message::Save {
                id,
                path,
                text,
                format,
                force,
                reply,
            } => {
                let now = stamp_of(&path);
                // A note that was never read here must not exist yet.
                let expected = known.get(&id).copied().unwrap_or(None);
                let saved = if !force && now != expected {
                    Saved::Conflict
                } else {
                    match replace(&path, &encode(&text, format)) {
                        Ok(()) => {
                            known.insert(id, stamp_of(&path));
                            Saved::Written
                        }
                        Err(error) => Saved::Failed(error.kind().to_string()),
                    }
                };
                let _ = reply.send(saved);
            }
            Message::Check(id, path, reply) => {
                let now = stamp_of(&path);
                let state = match (now, known.get(&id).copied().unwrap_or(None)) {
                    (None, _) => OnDisk::Missing,
                    (Some(now), Some(then)) if now == then => OnDisk::Same,
                    _ => OnDisk::Changed,
                };
                let _ = reply.send(state);
            }
            Message::Adopt(id, path) => {
                known.insert(id, stamp_of(&path));
            }
            Message::Forget(id) => {
                known.remove(&id);
            }
            Message::Flush(done) => {
                let _ = done.send(());
            }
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

    #[test]
    fn text_keeps_its_line_ends_and_byte_order_mark() {
        let plain = decode(b"a\nb\n");
        assert_eq!(plain.text, "a\nb\n");
        assert_eq!(plain.format, Format::default());
        assert_eq!(encode(&plain.text, plain.format), b"a\nb\n");

        let windows = decode(b"\xEF\xBB\xBFa\r\nb\r\n");
        assert_eq!(windows.text, "a\nb\n");
        assert_eq!(windows.format, Format { crlf: true, bom: true });
        assert_eq!(encode(&windows.text, windows.format), b"\xEF\xBB\xBFa\r\nb\r\n");

        // Mixed: the kind there is more of wins; a tie stays `\n`.
        assert!(decode(b"a\r\nb\r\nc\n").format.crlf);
        assert!(!decode(b"a\r\nb\n").format.crlf);
        assert!(!decode(b"").format.crlf);
        // Japanese and bytes that are not UTF-8 never fail.
        assert_eq!(decode("日本語\n".as_bytes()).text, "日本語\n");
        assert_eq!(decode(b"a\xFFb").text, "a\u{FFFD}b");
        // A stray `\r\n` in memory is not doubled.
        assert_eq!(encode("a\r\nb\n", Format { crlf: true, bom: false }), b"a\r\nb\r\n");
    }

    #[test]
    fn a_note_is_read_changed_and_written_back_in_its_own_format() {
        let dir = folder();
        let path = dir.path().join("note.md");
        fs::write(&path, b"\xEF\xBB\xBF# Title\r\n\r\nbody\r\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, path.clone())).unwrap().unwrap();
        assert_eq!(loaded.text, "# Title\n\nbody\n");

        let text = format!("{}more\n", loaded.text);
        let saved = block_on(writer.save(id, path.clone(), text, loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(fs::read(&path).unwrap(), b"\xEF\xBB\xBF# Title\r\n\r\nbody\r\nmore\r\n");
        // Saving again needs no reload, and leaves no temporary file.
        let saved = block_on(writer.save(id, path.clone(), "x\n".into(), loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(names(dir.path()), ["note.md"]);
        assert_eq!(block_on(writer.check(id, path)).unwrap(), OnDisk::Same);
    }

    #[test]
    fn a_change_from_outside_is_a_conflict_and_nothing_is_written() {
        let dir = folder();
        let path = dir.path().join("note.md");
        fs::write(&path, "one\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, path.clone())).unwrap().unwrap();

        // Another program writes the note (a different length, so the
        // stamp differs whatever the clock's resolution).
        fs::write(&path, "written by something else\n").unwrap();
        assert_eq!(block_on(writer.check(id, path.clone())).unwrap(), OnDisk::Changed);
        let saved = block_on(writer.save(id, path.clone(), "mine\n".into(), loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Conflict);
        assert_eq!(fs::read_to_string(&path).unwrap(), "written by something else\n");

        // The user chooses to keep theirs.
        let saved = block_on(writer.save(id, path.clone(), "mine\n".into(), loaded.format, true)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(fs::read_to_string(&path).unwrap(), "mine\n");
        // And reloading takes the file as the new starting point.
        fs::write(&path, "outside again, longer\n").unwrap();
        block_on(writer.load(id, path.clone())).unwrap().unwrap();
        let saved = block_on(writer.save(id, path.clone(), "after reload\n".into(), loaded.format, false)).unwrap();
        assert_eq!(saved, Saved::Written);
    }

    #[test]
    fn a_deleted_note_is_a_conflict_and_a_new_note_is_created() {
        let dir = folder();
        let path = dir.path().join("gone.md");
        fs::write(&path, "x\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        block_on(writer.load(id, path.clone())).unwrap().unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(block_on(writer.check(id, path.clone())).unwrap(), OnDisk::Missing);
        let saved = block_on(writer.save(id, path.clone(), "y\n".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Conflict);
        assert!(!path.exists());

        // A note that never existed is created; one that appeared in the
        // meantime is not overwritten.
        let (new, id) = (dir.path().join("new.md"), NoteId::next());
        let saved = block_on(writer.save(id, new.clone(), "hello\n".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Written);
        assert_eq!(fs::read_to_string(&new).unwrap(), "hello\n");
        let (taken, id) = (dir.path().join("taken.md"), NoteId::next());
        fs::write(&taken, "someone else's\n").unwrap();
        let saved = block_on(writer.save(id, taken.clone(), "mine\n".into(), Format::default(), false)).unwrap();
        assert_eq!(saved, Saved::Conflict);
        assert_eq!(fs::read_to_string(&taken).unwrap(), "someone else's\n");
    }

    #[test]
    fn the_same_file_open_twice_notices_the_other_notes_save() {
        let dir = folder();
        let path = dir.path().join("note.md");
        fs::write(&path, "start\n").unwrap();
        let writer = NoteWriter::spawn();
        let (first, second) = (NoteId::next(), NoteId::next());
        let loaded = block_on(writer.load(first, path.clone())).unwrap().unwrap();
        block_on(writer.load(second, path.clone())).unwrap().unwrap();

        let saved = block_on(writer.save(first, path.clone(), "from the first pane\n".into(), loaded.format, false));
        assert_eq!(saved.unwrap(), Saved::Written);
        // The second note sees a file it did not write, and does not
        // overwrite it with its older text.
        assert_eq!(block_on(writer.check(first, path.clone())).unwrap(), OnDisk::Same);
        assert_eq!(block_on(writer.check(second, path.clone())).unwrap(), OnDisk::Changed);
        let saved = block_on(writer.save(second, path.clone(), "stale\n".into(), loaded.format, false));
        assert_eq!(saved.unwrap(), Saved::Conflict);
        assert_eq!(fs::read_to_string(&path).unwrap(), "from the first pane\n");

        // Once closed, a note's id is forgotten: a new note starts clean.
        writer.forget(second);
        assert_eq!(block_on(writer.check(second, path)).unwrap(), OnDisk::Changed);
    }

    #[test]
    fn a_renamed_note_keeps_saving_at_its_new_place() {
        let dir = folder();
        let (old, new) = (dir.path().join("old.md"), dir.path().join("new.md"));
        fs::write(&old, "text\n").unwrap();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let loaded = block_on(writer.load(id, old.clone())).unwrap().unwrap();

        fs::rename(&old, &new).unwrap();
        // A save that was still waiting for the old place writes nothing:
        // the note is not brought back under its old name.
        let late = block_on(writer.save(id, old.clone(), "late\n".into(), loaded.format, false)).unwrap();
        assert_eq!(late, Saved::Conflict);
        assert!(!old.exists());

        writer.adopt(id, new.clone());
        assert_eq!(block_on(writer.check(id, new.clone())).unwrap(), OnDisk::Same);
        let saved = block_on(writer.save(id, new.clone(), "more text\n".into(), loaded.format, false)).unwrap();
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
        let loaded = block_on(writer.load(id, path.clone())).unwrap().unwrap();
        // Answers are not awaited: the queue alone keeps the order.
        let answers: Vec<_> = (1..=20)
            .map(|n| writer.save(id, path.clone(), format!("{n}\n"), loaded.format, false))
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
        let path = dir.path().join("note.md");
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let _answer = writer.save(id, path.clone(), "last words\n".into(), Format::default(), false);
        drop(writer);
        assert_eq!(fs::read_to_string(&path).unwrap(), "last words\n");
    }

    #[test]
    fn notes_that_cannot_be_read_say_why() {
        let dir = folder();
        let writer = NoteWriter::spawn();
        let id = NoteId::next();
        let missing = block_on(writer.load(id, dir.path().join("missing.md"))).unwrap();
        assert!(matches!(missing, Err(LoadError::Failed(_))));

        let big = dir.path().join("big.md");
        fs::write(&big, vec![b'a'; MAX_NOTE_BYTES as usize + 1]).unwrap();
        let loaded = block_on(writer.load(id, big)).unwrap();
        assert_eq!(loaded, Err(LoadError::TooLarge(MAX_NOTE_BYTES + 1)));

        // A folder where the note should be: the save fails, and says so.
        let folder_path = dir.path().join("folder.md");
        fs::create_dir(&folder_path).unwrap();
        let saved = block_on(writer.save(id, folder_path, "x".into(), Format::default(), true)).unwrap();
        assert!(matches!(saved, Saved::Failed(_)));
        assert_eq!(names(dir.path()), ["big.md", "folder.md"]);
    }
}
