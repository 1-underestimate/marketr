//! The saved layout on disk: where it lives, loading it without ever
//! failing, and writing it safely off the UI thread.
//!
//! - One file, `state.json`, in the per-user config folder under the app id
//!   (on Windows `%APPDATA%\<APP_ID>\state.json`), or a file given on the
//!   command line.
//! - A file that is there but cannot be read right now (in use by another
//!   program, no permission) gives the default layout and is not written
//!   this run (`load_checked`), so the real one is not lost to the first
//!   change.
//! - A file that was read but cannot be used as it is (not JSON, or from a
//!   newer version) is first copied to `state.json.<time>.bak`, a new copy
//!   each time, never over another; the newest `BACKUPS_KEPT` are kept.
//! - Writing goes to a temporary file in the same folder, which then
//!   replaces the old file, so a crash never leaves half a file.
//! - `Saver` writes on its own thread about `SAVE_DEBOUNCE` after the last
//!   change, and at once when flushed (on quit).
//! - A write that fails keeps its state pending and is tried again after
//!   the pauses of `RETRY_PAUSES`; a flush tries a few times. Each failure
//!   is reported (`SaveReport`) for the app's log.
//!
//! No GPUI; tested against temporary folders, never the real file.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use crate::branding::APP_ID;
use crate::persist::{self, Issue, Restored, SavedState};

pub const STATE_FILE_NAME: &str = "state.json";

/// Quiet time after the last change before it is written.
pub const SAVE_DEBOUNCE: Duration = Duration::from_millis(200);

/// How long a flush waits for the writer before giving up.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

/// Pauses before the next try, one per failed write in a row. After the
/// last, the state stays pending for the next change, a flush or quitting.
const RETRY_PAUSES: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(10),
    Duration::from_secs(60),
];

/// How many times a flush (on quit) tries to write, and the pause between
/// tries: together well inside `FLUSH_TIMEOUT`.
const FLUSH_TRIES: usize = 3;
const FLUSH_RETRY_PAUSE: Duration = Duration::from_millis(150);

/// How many copies of unusable state files are kept; older ones go.
const BACKUPS_KEPT: usize = 5;

/// How many names one second's backups try before giving up.
const BACKUP_TRIES: usize = 20;

/// What the writer tells the app about writes that went wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveReport {
    /// A write failed and its state is still pending. `retry_in`: when it
    /// is tried again; `None` when only the next change or a flush will.
    Failed { error: String, retry_in: Option<Duration> },
    /// A write went through after failing.
    Recovered,
}

/// The file the layout is kept in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateFile {
    path: PathBuf,
}

impl StateFile {
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// `state.json` in the per-user config folder, under the app id. `None`
    /// when the system names no such folder.
    pub fn default_location() -> Option<Self> {
        dirs::config_dir().map(|dir| Self::at(dir.join(APP_ID).join(STATE_FILE_NAME)))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Where a copy of a file that could not be used is kept, made at
    /// `stamp` (the local time, `20261204-153012`): the same name plus
    /// `.<stamp>.bak`.
    pub fn backup_path(&self, stamp: &str) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{stamp}.bak"));
        self.path.with_file_name(name)
    }

    /// The saved layout. Never fails: a missing file gives the defaults
    /// without an issue, a broken part its default (see `persist::parse`).
    /// The app loads with `load_checked`, which also says whether it may
    /// write the file.
    #[cfg(test)]
    pub fn load(&self) -> Restored {
        self.load_checked().0
    }

    /// The saved layout, and why the file could not be read when it is
    /// there but cannot be read now (in use by another program, no
    /// permission): then the layout is the default one and the file must
    /// not be written this run, or the first change would replace the
    /// user's real layout. Only a missing file starts from the defaults
    /// and saves.
    pub fn load_checked(&self) -> (Restored, Option<String>) {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return (Restored::default(), None),
            Err(error) => return (Restored::default(), Some(error.to_string())),
        };
        let restored = match std::str::from_utf8(&bytes) {
            Ok(text) => persist::parse(text),
            Err(_) => unreadable(),
        };
        let unusable = restored
            .issues
            .iter()
            .any(|issue| matches!(issue, Issue::Unreadable | Issue::NewerVersion(_)));
        if unusable {
            self.back_up(&bytes);
        }
        (restored, None)
    }

    /// Keeps `bytes` (the file as read) in a new backup named for now.
    fn back_up(&self, bytes: &[u8]) {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        self.back_up_at(bytes, &stamp);
    }

    /// Writes `bytes` to a new backup named for `stamp` (with `_2`, `_3`...
    /// when that is taken), never over another file, then removes all but
    /// the newest `BACKUPS_KEPT`. The backup's path, if one was made.
    fn back_up_at(&self, bytes: &[u8], stamp: &str) -> Option<PathBuf> {
        let made = (1..=BACKUP_TRIES).find_map(|attempt| {
            let path = match attempt {
                1 => self.backup_path(stamp),
                n => self.backup_path(&format!("{stamp}_{n}")),
            };
            match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let written = file.write_all(bytes).and_then(|()| file.sync_all());
                    Some(written.is_ok().then_some(path))
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => None,
                Err(_) => Some(None),
            }
        })??;
        let backups = self.backups();
        for old in &backups[..backups.len().saturating_sub(BACKUPS_KEPT)] {
            let _ = fs::remove_file(old);
        }
        Some(made)
    }

    /// The backups `back_up_at` made, oldest first (by the time in their
    /// names). Other files, an older `state.json.bak` among them, are not
    /// counted.
    fn backups(&self) -> Vec<PathBuf> {
        let name = self.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let prefix = format!("{name}.");
        let folder = match self.path.parent().filter(|folder| !folder.as_os_str().is_empty()) {
            Some(folder) => folder.to_path_buf(),
            None => PathBuf::from("."),
        };
        let Ok(entries) = fs::read_dir(&folder) else {
            return Vec::new();
        };
        let mut found: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let file = entry.file_name().to_string_lossy().into_owned();
                let stamp = file.strip_prefix(&prefix)?.strip_suffix(".bak")?;
                let is_stamp = stamp.len() >= 15
                    && stamp.starts_with(|c: char| c.is_ascii_digit())
                    && stamp.chars().all(|c| c.is_ascii_digit() || c == '-' || c == '_');
                is_stamp.then(|| (file, entry.path()))
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, path)| path).collect()
    }

    /// Replaces the file with `text`: written in full to a temporary file in
    /// the same folder (a rename across drives is not atomic), then renamed
    /// over the old one. Creates the folder when it is missing.
    pub fn write(&self, text: &str) -> io::Result<()> {
        if let Some(folder) = self
            .path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            fs::create_dir_all(folder)?;
        }
        let mut name = self.path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.tmp", std::process::id()));
        let temp = self.path.with_file_name(name);
        let written = (|| {
            let mut file = fs::File::create(&temp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, &self.path)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temp);
        }
        written
    }
}

fn unreadable() -> Restored {
    Restored {
        issues: vec![Issue::Unreadable],
        ..Restored::default()
    }
}

enum Message {
    Save(SavedState),
    /// Write what is pending now, then answer whether nothing is left.
    Flush(Sender<bool>),
}

/// How long the writer waits: after the last change, between tries after a
/// failure, and between the tries of a flush.
#[derive(Clone, Debug)]
struct Timing {
    debounce: Duration,
    retry: Vec<Duration>,
    flush_pause: Duration,
}

impl Timing {
    /// How long to wait for a message before writing what is pending.
    /// `failures`: failed writes in a row of what is pending. `None`: wait
    /// for a message only (nothing pending, or no try left).
    fn wait(&self, pending: bool, failures: usize) -> Option<Duration> {
        if !pending {
            return None;
        }
        match failures {
            0 => Some(self.debounce),
            failures => self.retry.get(failures - 1).copied(),
        }
    }
}

/// Writes saved states on a thread of its own: each one replaces the one
/// still waiting, and the last is written once changes have paused for the
/// debounce time, or at once on `flush`. Dropping it writes what is pending.
pub struct Saver {
    sender: Option<Sender<Message>>,
    thread: Option<JoinHandle<()>>,
    /// Failed writes, for the app's log; taken once by `reports`.
    reports: Option<UnboundedReceiver<SaveReport>>,
}

impl Saver {
    pub fn spawn(file: StateFile) -> Self {
        Self::with_debounce(file, SAVE_DEBOUNCE)
    }

    fn with_debounce(file: StateFile, debounce: Duration) -> Self {
        Self::with_timing(
            file,
            Timing {
                debounce,
                retry: RETRY_PAUSES.to_vec(),
                flush_pause: FLUSH_RETRY_PAUSE,
            },
        )
    }

    fn with_timing(file: StateFile, timing: Timing) -> Self {
        let (sender, receiver) = mpsc::channel();
        let (report, reports) = unbounded();
        let thread = thread::Builder::new()
            .name("state-saver".into())
            .spawn(move || write_loop(&file, &timing, &receiver, &report))
            .ok();
        Self {
            sender: thread.is_some().then_some(sender),
            thread,
            reports: Some(reports),
        }
    }

    /// What the writer reports from now on; `None` once taken.
    pub fn reports(&mut self) -> Option<UnboundedReceiver<SaveReport>> {
        self.reports.take()
    }

    /// Queues `state` to be written after the debounce time.
    pub fn save(&self, state: SavedState) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(Message::Save(state));
        }
    }

    /// Writes what is queued now and waits for it. False when the writer
    /// did not answer in time, or could not write.
    pub fn flush(&self) -> bool {
        let Some(sender) = &self.sender else {
            return false;
        };
        let (done, answer) = mpsc::channel();
        sender.send(Message::Flush(done)).is_ok() && answer.recv_timeout(FLUSH_TIMEOUT) == Ok(true)
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        // Closing the channel makes the thread write what is pending and end.
        self.sender.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn write_loop(
    file: &StateFile,
    timing: &Timing,
    receiver: &Receiver<Message>,
    reports: &UnboundedSender<SaveReport>,
) {
    let mut pending: Option<SavedState> = None;
    // Failed writes in a row of what is pending.
    let mut failures = 0;
    // When what is pending is written; `None`: when a message asks.
    let mut due: Option<Instant> = None;
    loop {
        let message = match due {
            Some(due) => receiver.recv_timeout(due.saturating_duration_since(Instant::now())),
            None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(Message::Save(state)) => {
                pending = Some(state);
                // After a failure the next try keeps its time. Otherwise,
                // and once the tries have run out, the write waits for
                // changes to pause.
                if failures == 0 || due.is_none() {
                    failures = 0;
                    due = timing.wait(true, 0).map(|wait| Instant::now() + wait);
                }
                continue;
            }
            Ok(Message::Flush(done)) => {
                write_reported(file, &mut pending, &mut failures, FLUSH_TRIES, timing, reports);
                let _ = done.send(pending.is_none());
            }
            Err(RecvTimeoutError::Timeout) => {
                write_reported(file, &mut pending, &mut failures, 1, timing, reports);
            }
            Err(RecvTimeoutError::Disconnected) => {
                write_reported(file, &mut pending, &mut failures, FLUSH_TRIES, timing, reports);
                return;
            }
        }
        due = timing
            .wait(pending.is_some(), failures)
            .map(|wait| Instant::now() + wait);
    }
}

/// Writes what is pending (see `write_pending`), keeps count of failures
/// in a row and reports them, and a write that works again.
fn write_reported(
    file: &StateFile,
    pending: &mut Option<SavedState>,
    failures: &mut usize,
    tries: usize,
    timing: &Timing,
    reports: &UnboundedSender<SaveReport>,
) {
    match write_pending(file, pending, tries, timing.flush_pause) {
        Ok(written) => {
            if written && *failures > 0 {
                let _ = reports.unbounded_send(SaveReport::Recovered);
            }
            *failures = 0;
        }
        Err(error) => {
            *failures += 1;
            // The console of a development run, and the app's log.
            eprintln!("could not save the layout: {error}");
            let _ = reports.unbounded_send(SaveReport::Failed {
                error: error.to_string(),
                retry_in: timing.wait(true, *failures),
            });
        }
    }
}

/// Writes what is pending, trying up to `tries` times with `pause` between.
/// What could not be written stays pending. `Ok(true)` when something was
/// written, `Ok(false)` when nothing was pending.
fn write_pending(
    file: &StateFile,
    pending: &mut Option<SavedState>,
    tries: usize,
    pause: Duration,
) -> io::Result<bool> {
    let Some(state) = pending.as_ref() else {
        return Ok(false);
    };
    let text = persist::to_json(state);
    let mut tried = 0;
    loop {
        tried += 1;
        match file.write(&text) {
            Ok(()) => {
                *pending = None;
                return Ok(true);
            }
            Err(error) if tried >= tries => return Err(error),
            Err(_) => thread::sleep(pause),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Instant;

    use super::*;
    use crate::docks::DockSide;
    use crate::panes::{PaneKind, Space};
    use crate::persist::{Layout, LayoutView, SCHEMA_VERSION, WindowMode, capture};

    /// A fresh folder under the system temp folder, removed afterwards.
    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let path = std::env::temp_dir().join(format!(
                "marktr-store-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self) -> StateFile {
            StateFile::at(self.0.join(STATE_FILE_NAME))
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn wait_for(mut ready: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if ready() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn the_default_location_is_named_after_the_app_id() {
        // Only the name is checked; nothing is read or written there.
        if let Some(file) = StateFile::default_location() {
            let path = file.path();
            assert_eq!(path.file_name().unwrap(), STATE_FILE_NAME);
            assert_eq!(path.parent().unwrap().file_name().unwrap(), APP_ID);
        }
        let file = StateFile::at("x/state.json");
        assert_eq!(
            file.backup_path("20261204-153012"),
            PathBuf::from("x/state.json.20261204-153012.bak")
        );
    }

    #[test]
    fn a_missing_file_gives_the_defaults_quietly() {
        let folder = TempFolder::new();
        let restored = folder.file().load();
        assert!(restored.issues.is_empty());
        assert_eq!(restored.layout.capture(), Layout::default().capture());
        // Loading writes nothing.
        assert!(folder.names().is_empty());
    }

    #[test]
    fn writing_replaces_the_file_and_leaves_no_temporary_file() {
        let folder = TempFolder::new();
        let file = StateFile::at(folder.0.join("nested").join(STATE_FILE_NAME));
        file.write("{\"version\":1}").unwrap();
        file.write("{\"version\":1,\"nav_expanded\":true}").unwrap();
        assert_eq!(
            fs::read_to_string(file.path()).unwrap(),
            "{\"version\":1,\"nav_expanded\":true}"
        );
        let names: Vec<_> = fs::read_dir(file.path().parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, [STATE_FILE_NAME]);
        assert!(file.load().layout.nav_expanded);
    }

    #[test]
    fn an_unreadable_file_is_backed_up_each_time_never_over_a_copy() {
        let folder = TempFolder::new();
        let file = folder.file();
        fs::write(file.path(), "{ not json").unwrap();
        let (restored, unreadable) = file.load_checked();
        // It was read, so it may be saved over: it is broken, not busy.
        assert_eq!(unreadable, None);
        assert_eq!(restored.issues, vec![Issue::Unreadable]);
        assert_eq!(restored.layout.capture(), Layout::default().capture());
        let first = file.backups();
        assert_eq!(first.len(), 1);
        assert_eq!(fs::read_to_string(&first[0]).unwrap(), "{ not json");
        // The broken file itself stays until a save replaces it.
        assert_eq!(fs::read_to_string(file.path()).unwrap(), "{ not json");

        // A second bad load, in the same second or not, makes a second
        // copy and keeps the first as it was.
        fs::write(file.path(), [0xFF, 0xFE, 0x00]).unwrap();
        assert_eq!(file.load().issues, vec![Issue::Unreadable]);
        let both = file.backups();
        assert_eq!(both.len(), 2);
        assert_eq!(fs::read_to_string(&both[0]).unwrap(), "{ not json");
        assert_eq!(fs::read(&both[1]).unwrap(), [0xFF, 0xFE, 0x00]);
        assert_eq!(folder.names().len(), 3);
    }

    #[test]
    fn only_the_newest_five_backups_are_kept() {
        let folder = TempFolder::new();
        let file = folder.file();
        // A copy from an older version, and a file of someone else's.
        fs::write(folder.0.join("state.json.bak"), "old").unwrap();
        fs::write(folder.0.join("notes.txt"), "mine").unwrap();
        for day in 1..=7 {
            let made = file.back_up_at(format!("copy {day}").as_bytes(), &format!("2026120{day}-120000"));
            assert!(made.is_some());
        }
        // The same second again: a name of its own.
        let again = file.back_up_at(b"again", "20261207-120000").unwrap();
        assert!(again.ends_with("state.json.20261207-120000_2.bak"), "{again:?}");
        let kept: Vec<String> = file
            .backups()
            .iter()
            .map(|path| fs::read_to_string(path).unwrap())
            .collect();
        assert_eq!(kept, ["copy 4", "copy 5", "copy 6", "copy 7", "again"]);
        assert_eq!(fs::read_to_string(folder.0.join("state.json.bak")).unwrap(), "old");
        assert_eq!(fs::read_to_string(folder.0.join("notes.txt")).unwrap(), "mine");
    }

    /// A file another program holds open without sharing (Windows'
    /// sharing violation) is not read now: the run starts from the
    /// defaults, makes no copy, and says it must not write.
    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_read_now_is_left_alone() {
        use std::os::windows::fs::OpenOptionsExt as _;

        let folder = TempFolder::new();
        let file = folder.file();
        let text = r#"{"version":1,"nav_expanded":true}"#;
        fs::write(file.path(), text).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(file.path())
            .unwrap();
        let (restored, unreadable) = file.load_checked();
        assert!(unreadable.is_some());
        assert!(restored.issues.is_empty(), "{:?}", restored.issues);
        assert_eq!(restored.layout.capture(), Layout::default().capture());
        assert!(file.backups().is_empty());
        drop(lock);
        assert_eq!(fs::read_to_string(file.path()).unwrap(), text);
        assert_eq!(folder.names(), [STATE_FILE_NAME]);
    }

    #[test]
    fn a_missing_file_may_be_written() {
        let folder = TempFolder::new();
        let (restored, unreadable) = folder.file().load_checked();
        assert_eq!(unreadable, None);
        assert!(restored.issues.is_empty());
    }

    #[test]
    fn a_newer_file_is_backed_up_and_read() {
        let folder = TempFolder::new();
        let file = folder.file();
        let text = r#"{"version":7,"nav_expanded":true,"later":{"x":1}}"#;
        fs::write(file.path(), text).unwrap();
        let restored = file.load();
        assert_eq!(restored.issues, vec![Issue::NewerVersion(7)]);
        assert!(restored.layout.nav_expanded);
        let backups = file.backups();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read_to_string(&backups[0]).unwrap(), text);
    }

    #[test]
    fn a_readable_file_with_broken_parts_is_not_backed_up() {
        let folder = TempFolder::new();
        let file = folder.file();
        fs::write(file.path(), r#"{"version":1,"nav_expanded":"maybe"}"#).unwrap();
        assert!(!file.load().issues.is_empty());
        assert!(file.backups().is_empty());
        assert_eq!(folder.names(), [STATE_FILE_NAME]);
    }

    #[test]
    fn the_saver_writes_only_the_last_state_after_a_pause() {
        let folder = TempFolder::new();
        let file = folder.file();
        let saver = Saver::with_debounce(file.clone(), Duration::from_millis(150));
        let mut layout = Layout::default();
        for _ in 0..3 {
            layout.nav_expanded = !layout.nav_expanded;
            saver.save(layout.capture());
        }
        // Nothing is written while changes keep coming.
        assert!(!file.path().exists());
        assert!(wait_for(|| file.path().exists()));
        assert!(file.load().layout.nav_expanded);
        assert_eq!(folder.names(), [STATE_FILE_NAME]);
    }

    #[test]
    fn flushing_writes_at_once() {
        let folder = TempFolder::new();
        let file = folder.file();
        // A debounce far longer than the test: only the flush can write.
        let saver = Saver::with_debounce(file.clone(), Duration::from_secs(600));
        let mut layout = Layout::default();
        layout.file_tree_visible = false;
        saver.save(layout.capture());
        assert!(saver.flush());
        assert!(!file.load().layout.file_tree_visible);
        // Nothing pending: a flush writes nothing new.
        fs::remove_file(file.path()).unwrap();
        assert!(saver.flush());
        assert!(!file.path().exists());
    }

    #[test]
    fn dropping_the_saver_writes_what_is_pending() {
        let folder = TempFolder::new();
        let file = folder.file();
        let saver = Saver::with_debounce(file.clone(), Duration::from_secs(600));
        let mut layout = Layout::default();
        layout.nav_expanded = true;
        saver.save(layout.capture());
        drop(saver);
        assert!(file.load().layout.nav_expanded);
    }

    #[test]
    fn a_pending_state_waits_for_a_pause_then_for_each_retry() {
        let timing = Timing {
            debounce: Duration::from_millis(200),
            retry: vec![Duration::from_secs(2), Duration::from_secs(10)],
            flush_pause: Duration::from_millis(10),
        };
        assert_eq!(timing.wait(false, 0), None);
        assert_eq!(timing.wait(false, 1), None);
        assert_eq!(timing.wait(true, 0), Some(Duration::from_millis(200)));
        assert_eq!(timing.wait(true, 1), Some(Duration::from_secs(2)));
        assert_eq!(timing.wait(true, 2), Some(Duration::from_secs(10)));
        // The tries have run out: only a message writes it now.
        assert_eq!(timing.wait(true, 3), None);
        // The app's own pauses grow, and a flush's tries fit its wait.
        assert!(RETRY_PAUSES.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(FLUSH_RETRY_PAUSE * FLUSH_TRIES as u32 * 2 < FLUSH_TIMEOUT);
    }

    /// The reports the writer has sent so far, added to `seen`.
    fn drain(reports: &mut UnboundedReceiver<SaveReport>, seen: &mut Vec<SaveReport>) {
        while let Ok(report) = reports.try_recv() {
            seen.push(report);
        }
    }

    #[test]
    fn a_failed_write_stays_pending_and_is_tried_again() {
        let folder = TempFolder::new();
        let file = folder.file();
        // A folder where the file goes: every write fails until it is gone.
        fs::create_dir(file.path()).unwrap();
        let pause = Duration::from_millis(50);
        let mut saver = Saver::with_timing(
            file.clone(),
            Timing {
                debounce: Duration::from_millis(20),
                retry: vec![pause; 100],
                flush_pause: Duration::from_millis(10),
            },
        );
        let mut reports = saver.reports().unwrap();
        // Taken once.
        assert!(saver.reports().is_none());
        let mut layout = Layout::default();
        layout.nav_expanded = true;
        saver.save(layout.capture());

        let mut seen = Vec::new();
        assert!(wait_for(|| {
            drain(&mut reports, &mut seen);
            !seen.is_empty()
        }));
        assert!(
            matches!(&seen[0], SaveReport::Failed { retry_in, .. } if *retry_in == Some(pause)),
            "{seen:?}"
        );
        assert!(file.path().is_dir());

        // The disk works again: the next try writes it, and says so.
        fs::remove_dir(file.path()).unwrap();
        assert!(wait_for(|| file.path().is_file()));
        assert!(file.load().layout.nav_expanded);
        assert!(wait_for(|| {
            drain(&mut reports, &mut seen);
            seen.contains(&SaveReport::Recovered)
        }));
        assert_eq!(folder.names(), [STATE_FILE_NAME]);
    }

    #[test]
    fn a_failed_flush_says_so_and_keeps_the_state() {
        let folder = TempFolder::new();
        let file = folder.file();
        fs::create_dir(file.path()).unwrap();
        // No retry on its own: only flushes write.
        let saver = Saver::with_timing(
            file.clone(),
            Timing {
                debounce: Duration::from_secs(600),
                retry: Vec::new(),
                flush_pause: Duration::from_millis(10),
            },
        );
        let mut layout = Layout::default();
        layout.file_tree_visible = false;
        saver.save(layout.capture());
        assert!(!saver.flush());
        // Still pending: the next flush writes it once it can.
        fs::remove_dir(file.path()).unwrap();
        assert!(saver.flush());
        assert!(!file.load().layout.file_tree_visible);
    }

    /// The app's path end to end, without a window: the live model is
    /// captured through `LayoutView` (as the shell does on every change),
    /// queued on the `Saver`, flushed as on quit, then loaded back from the
    /// file as on the next start.
    #[test]
    fn a_non_default_layout_survives_save_and_load() {
        let folder = TempFolder::new();
        let file = folder.file();

        let mut layout = Layout::default();
        let space = Space::even((2400., 1600.));
        layout.sections.switch_to(3);
        layout
            .sections
            .active_mut()
            .panes
            .open_in(PaneKind::Analytics, &space);
        layout.sections.add();
        layout.sections.active_mut().name = "Launch week".to_string();
        layout
            .sections
            .active_mut()
            .panes
            .open(PaneKind::Calendar, (1200., 800.));
        layout
            .sections
            .active_mut()
            .panes
            .open(PaneKind::PostEditor, (1200., 800.));
        let launch = layout.sections.active().id;
        let split = layout.sections.active().panes.split_ids()[0];
        layout.docks.show_panel("convert-queue");
        layout.docks.dock_mut(DockSide::Bottom).set_size(333.);
        layout.docks.show_panel("collab");
        layout.file_tree_width = 280.;
        layout.nav_expanded = true;

        let live_ratio = |section: u32, id: u32| (section == launch && id == split).then_some(0.7);
        let view = LayoutView {
            sections: &layout.sections,
            ratio: &live_ratio,
            nav_expanded: layout.nav_expanded,
            rail_views: layout.rail_views,
            sections_fill: layout.sections_fill,
            developer_mode: layout.developer_mode,
            posts_need_approval: layout.posts_need_approval,
            post_clip_buttons: layout.post_clip_buttons,
            post_hide_ads: layout.post_hide_ads,
            post_scores: layout.post_scores,
            theme: layout.theme,
            guide_language: layout.guide_language,
            animations: layout.animations,
            panes_per_section: layout.panes_per_section,
            file_tree_visible: layout.file_tree_visible,
            file_tree_width: layout.file_tree_width,
            docks: &layout.docks,
            window: Some(persist::SavedWindow {
                mode: WindowMode::Windowed,
                x: 120.,
                y: 80.,
                width: 1280.,
                height: 820.,
            }),
            workspace_folder: Some("D:/vault"),
            social: &layout.social,
            social_runs: Vec::new(),
            open_notes: Vec::new(),
            open_pages: Vec::new(),
            extensions: Vec::new(),
        };
        let saved = capture(&view);
        assert_eq!(saved.version, SCHEMA_VERSION);

        let saver = Saver::spawn(file.clone());
        saver.save(saved.clone());
        assert!(saver.flush());
        drop(saver);

        let restored = file.load();
        assert!(restored.issues.is_empty(), "{:?}", restored.issues);
        assert_eq!(restored.layout.capture(), saved);
        let back = restored.layout;
        assert_eq!(back.sections.active().name, "Launch week");
        assert_eq!(back.ratios.get(&(launch, split)), Some(&0.7));
        assert_eq!(back.docks.dock(DockSide::Bottom).size(), 333.);
        assert_eq!(
            back.docks.dock(DockSide::Right).active().map(|p| p.id),
            Some("collab")
        );
        assert_eq!(back.window.map(|w| (w.x, w.width)), Some((120., 1280.)));
        assert_eq!(back.workspace_folder.as_deref(), Some("D:/vault"));
        assert_eq!(folder.names(), [STATE_FILE_NAME]);
    }
}
