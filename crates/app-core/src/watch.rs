//! Recursive watching of the workspace root, coalesced into changed folders.

use std::collections::BTreeSet;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

use crate::error::{FsError, Result};
use crate::path::{RelPath, is_git_name, same_name};
use crate::rules::RuleCache;

/// Watcher settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchConfig {
    /// How long raw events are collected after the first one before a batch
    /// is delivered. Bounds the latency; a burst inside it becomes one event.
    pub debounce: Duration,
}

impl Default for WatchConfig {
    fn default() -> Self {
        WatchConfig {
            debounce: Duration::from_millis(150),
        }
    }
}

/// A coalesced batch of file system changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchEvent {
    /// Some folders changed.
    Changed(Changes),
    /// Events were lost (OS buffer overflow, watcher error, or the root
    /// itself changed). Re-read every loaded folder.
    Rescan,
}

/// Folders to re-read, as workspace-relative paths (sorted, unique).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    /// Folders whose direct listing changed (an entry was created, removed,
    /// renamed or modified). Re-read each one.
    pub dirs: Vec<RelPath>,
    /// Folders whose ignore rules changed (`.gitignore`, `.ignore`,
    /// `.git/info/exclude`, or a `.git` that appeared or vanished): the
    /// ignore flags of everything below may differ, so re-read every loaded
    /// folder under them too. Each is also listed in `dirs`.
    pub subtrees: Vec<RelPath>,
}

enum Msg {
    Raw(notify::Result<Event>),
    Stop,
}

/// Counts a running watcher on the rule cache, so the cache trusts events.
struct CacheWatch(Arc<RuleCache>);

impl CacheWatch {
    fn start(rules: Arc<RuleCache>) -> Self {
        rules.watch_started();
        CacheWatch(rules)
    }
}

impl Drop for CacheWatch {
    fn drop(&mut self) {
        self.0.watch_stopped();
    }
}

/// A running watch on a workspace root. Dropping it stops the OS watch and
/// the debounce thread; no event is delivered after `drop` returns (unless
/// it is dropped from inside its own callback).
pub struct Watcher {
    inner: Option<RecommendedWatcher>,
    stop: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
    counted: Option<CacheWatch>,
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watcher").finish_non_exhaustive()
    }
}

impl Watcher {
    pub(crate) fn start<F>(
        root: PathBuf,
        config: WatchConfig,
        rules: Arc<RuleCache>,
        on_event: F,
    ) -> Result<Self>
    where
        F: FnMut(WatchEvent) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let raw_tx = tx.clone();
        let mut inner = notify::recommended_watcher(move |res| {
            let _ = raw_tx.send(Msg::Raw(res));
        })
        .map_err(watch_error)?;
        inner
            .watch(&root, RecursiveMode::Recursive)
            .map_err(watch_error)?;
        // Only once the OS reports changes may the cache rely on them.
        let counted = CacheWatch::start(Arc::clone(&rules));
        let batch = Batch::new(Some(rules));
        let thread = thread::Builder::new()
            .name("workspace-watch".to_owned())
            .spawn(move || run(&root, config.debounce, &rx, batch, on_event))
            .map_err(|e| FsError::from_io(".", e))?;
        Ok(Watcher {
            inner: Some(inner),
            stop: tx,
            thread: Some(thread),
            counted: Some(counted),
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // From here on the rule cache re-checks files itself.
        drop(self.counted.take());
        drop(self.inner.take());
        let _ = self.stop.send(Msg::Stop);
        if let Some(thread) = self.thread.take()
            && thread.thread().id() != thread::current().id()
        {
            let _ = thread.join();
        }
    }
}

/// Maps a notify error without its message, which may contain absolute paths.
fn watch_error(e: notify::Error) -> FsError {
    let text = match e.kind {
        notify::ErrorKind::PathNotFound => return FsError::NotFound(".".to_owned()),
        notify::ErrorKind::Io(err) => {
            let err = match err.raw_os_error() {
                Some(code) => io::Error::from_raw_os_error(code),
                None => io::Error::new(err.kind(), "the file watcher failed"),
            };
            return FsError::from_io(".", err);
        }
        notify::ErrorKind::MaxFilesWatch => "the system limit on watched folders was reached",
        notify::ErrorKind::InvalidConfig(_) => "the watcher configuration is invalid",
        notify::ErrorKind::WatchNotFound => "the watch was not found",
        _ => "the file watcher failed",
    };
    FsError::Io {
        path: ".".to_owned(),
        source: io::Error::other(text),
    }
}

/// Debounce loop: the first relevant event opens a window; everything that
/// arrives inside it is merged and delivered once the window closes.
fn run<F>(root: &Path, window: Duration, rx: &Receiver<Msg>, mut batch: Batch, mut on_event: F)
where
    F: FnMut(WatchEvent),
{
    loop {
        match rx.recv() {
            Ok(Msg::Raw(res)) => batch.add(root, res),
            Ok(Msg::Stop) | Err(_) => return,
        }
        if batch.is_empty() {
            continue;
        }
        let deadline = Instant::now() + window;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match rx.recv_timeout(left) {
                Ok(Msg::Raw(res)) => batch.add(root, res),
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => break,
            }
        }
        if let Some(event) = batch.take() {
            on_event(event);
        }
    }
}

/// True for events that add, remove or rename an entry (as opposed to
/// changing its contents or attributes). Unknown kinds count as such.
fn is_structural(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(ModifyKind::Name(_))
            | EventKind::Any
            | EventKind::Other
    )
}

/// Merges raw events. Rule changes invalidate the rule cache right away,
/// before the batch is delivered, so a re-read sees the new rules.
struct Batch {
    rules: Option<Arc<RuleCache>>,
    rescan: bool,
    dirs: BTreeSet<RelPath>,
    subtrees: BTreeSet<RelPath>,
}

impl Batch {
    fn new(rules: Option<Arc<RuleCache>>) -> Self {
        Batch {
            rules,
            rescan: false,
            dirs: BTreeSet::new(),
            subtrees: BTreeSet::new(),
        }
    }

    fn is_empty(&self) -> bool {
        !self.rescan && self.dirs.is_empty()
    }

    fn set_rescan(&mut self) {
        self.rescan = true;
        if let Some(rules) = &self.rules {
            rules.invalidate_all();
        }
    }

    fn add(&mut self, root: &Path, res: notify::Result<Event>) {
        let event = match res {
            Ok(event) => event,
            // A watcher error may have dropped events.
            Err(_) => {
                self.set_rescan();
                return;
            }
        };
        if event.need_rescan() {
            self.set_rescan();
            return;
        }
        if event.kind.is_access() {
            return;
        }
        let structural = is_structural(&event.kind);
        for path in &event.paths {
            self.add_path(root, path, structural);
        }
    }

    fn add_path(&mut self, root: &Path, path: &Path, structural: bool) {
        let Ok(rest) = path.strip_prefix(root) else {
            return;
        };
        let mut comps = Vec::new();
        for comp in rest.components() {
            match comp {
                Component::Normal(s) => match s.to_str() {
                    Some(s) => comps.push(s),
                    None => return, // not listable either
                },
                _ => return,
            }
        }
        let Some(name) = comps.pop() else {
            // The root itself was removed, renamed or replaced.
            self.set_rescan();
            return;
        };
        if let Some(git) = comps.iter().position(|c| is_git_name(c)) {
            // Inside `.git` only `info/exclude` matters (it holds ignore rules).
            let exclude = match &comps[git + 1..] {
                [] => structural && same_name(name, "info"),
                [info] => same_name(info, "info") && same_name(name, "exclude"),
                _ => false,
            };
            if exclude {
                self.rules_changed(RelPath::from_normalized(comps[..git].join("/")));
            }
            return;
        }
        let parent = RelPath::from_normalized(comps.join("/"));
        if is_git_name(name) {
            // A repository appeared, vanished or moved: a rule boundary changed.
            // Content changes inside `.git` also touch it; those are dropped.
            if structural {
                self.rules_changed(parent);
            }
            return;
        }
        if structural && let Some(rules) = &self.rules {
            // A folder created, removed or renamed here is a different folder now.
            rules.invalidate_tree(parent.child(name).as_str());
        }
        if same_name(name, ".gitignore") || same_name(name, ".ignore") {
            self.rules_changed(parent);
        } else {
            self.dirs.insert(parent);
        }
    }

    fn rules_changed(&mut self, dir: RelPath) {
        if let Some(rules) = &self.rules {
            rules.invalidate(dir.as_str());
        }
        self.subtrees.insert(dir.clone());
        self.dirs.insert(dir);
    }

    fn take(&mut self) -> Option<WatchEvent> {
        let rescan = std::mem::take(&mut self.rescan);
        let dirs = std::mem::take(&mut self.dirs);
        let subtrees = std::mem::take(&mut self.subtrees);
        if rescan {
            Some(WatchEvent::Rescan)
        } else if dirs.is_empty() {
            None
        } else {
            Some(WatchEvent::Changed(Changes {
                dirs: dirs.into_iter().collect(),
                subtrees: subtrees.into_iter().collect(),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, CreateKind, ModifyKind, RemoveKind, RenameMode};

    fn root() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"\\?\C:\ws")
        } else {
            PathBuf::from("/ws")
        }
    }

    fn ev(kind: EventKind, rel: &[&str]) -> notify::Result<Event> {
        let mut event = Event::new(kind);
        for r in rel {
            let mut p = root();
            for c in r.split('/').filter(|c| !c.is_empty()) {
                p.push(c);
            }
            event = event.add_path(p);
        }
        Ok(event)
    }

    fn dirs(event: &WatchEvent) -> Vec<&str> {
        match event {
            WatchEvent::Changed(c) => c.dirs.iter().map(|d| d.as_str()).collect(),
            WatchEvent::Rescan => vec!["<rescan>"],
        }
    }

    fn subtrees(event: &WatchEvent) -> Vec<&str> {
        match event {
            WatchEvent::Changed(c) => c.subtrees.iter().map(|d| d.as_str()).collect(),
            WatchEvent::Rescan => vec!["<rescan>"],
        }
    }

    #[test]
    fn maps_paths_to_parent_dirs() {
        let mut b = Batch::new(None);
        let r = root();
        b.add(&r, ev(EventKind::Create(CreateKind::File), &["a/b/new.md"]));
        b.add(&r, ev(EventKind::Remove(RemoveKind::Any), &["top.md"]));
        b.add(&r, ev(EventKind::Modify(ModifyKind::Any), &["a/b/new.md"]));
        b.add(&r, ev(EventKind::Access(AccessKind::Any), &["x/y.md"]));
        b.add(&r, ev(EventKind::Create(CreateKind::File), &[".git/index"]));
        b.add(&r, ev(EventKind::Modify(ModifyKind::Any), &[".git"]));
        b.add(
            &r,
            ev(EventKind::Create(CreateKind::File), &["sub/.git/HEAD"]),
        );
        b.add(&r, ev(EventKind::Modify(ModifyKind::Any), &[".git/info"]));
        let out = b.take().unwrap();
        assert_eq!(dirs(&out), vec!["", "a/b"]);
        assert!(b.take().is_none(), "take resets the batch");
    }

    #[test]
    fn ignore_files_mark_subtrees() {
        let mut b = Batch::new(None);
        let r = root();
        b.add(
            &r,
            ev(EventKind::Modify(ModifyKind::Any), &["docs/.gitignore"]),
        );
        b.add(&r, ev(EventKind::Create(CreateKind::File), &[".ignore"]));
        match b.take().unwrap() {
            WatchEvent::Changed(c) => {
                let subtrees: Vec<&str> = c.subtrees.iter().map(|d| d.as_str()).collect();
                assert_eq!(subtrees, vec!["", "docs"]);
                assert_eq!(c.dirs.len(), 2);
            }
            WatchEvent::Rescan => panic!("unexpected rescan"),
        }
    }

    /// Regression: `info/exclude` edits and new or removed repositories
    /// change ignore flags but were dropped with the rest of `.git`.
    #[test]
    fn exclude_and_repository_boundaries_mark_subtrees() {
        let r = root();
        let mut b = Batch::new(None);
        b.add(
            &r,
            ev(EventKind::Modify(ModifyKind::Any), &[".git/info/exclude"]),
        );
        let out = b.take().unwrap();
        assert_eq!(subtrees(&out), vec![""]);
        assert_eq!(dirs(&out), vec![""]);

        b.add(&r, ev(EventKind::Create(CreateKind::Folder), &["sub/.git"]));
        b.add(&r, ev(EventKind::Remove(RemoveKind::Folder), &["x/y/.git"]));
        b.add(
            &r,
            ev(
                EventKind::Modify(ModifyKind::Name(RenameMode::To)),
                &["z/.git"],
            ),
        );
        b.add(
            &r,
            ev(EventKind::Create(CreateKind::Folder), &["w/.git/info"]),
        );
        let out = b.take().unwrap();
        assert_eq!(subtrees(&out), vec!["sub", "w", "x/y", "z"]);
        assert_eq!(dirs(&out), vec!["sub", "w", "x/y", "z"]);

        // Content changes inside `.git` stay silent.
        b.add(&r, ev(EventKind::Modify(ModifyKind::Any), &["sub/.git"]));
        b.add(
            &r,
            ev(EventKind::Modify(ModifyKind::Any), &["sub/.git/info/other"]),
        );
        b.add(
            &r,
            ev(
                EventKind::Create(CreateKind::File),
                &["sub/.git/objects/ab"],
            ),
        );
        assert!(b.take().is_none());
    }

    #[test]
    fn rescan_wins() {
        let mut b = Batch::new(None);
        let r = root();
        b.add(&r, ev(EventKind::Create(CreateKind::File), &["a.md"]));
        b.add(
            &r,
            Ok(Event::new(EventKind::Other).set_flag(notify::event::Flag::Rescan)),
        );
        assert_eq!(b.take(), Some(WatchEvent::Rescan));

        b.add(&r, Err(notify::Error::generic("boom")));
        assert_eq!(b.take(), Some(WatchEvent::Rescan));

        b.add(&r, ev(EventKind::Remove(RemoveKind::Folder), &[""]));
        assert_eq!(b.take(), Some(WatchEvent::Rescan), "root removed");
    }

    #[test]
    fn ignores_paths_outside_root() {
        let mut b = Batch::new(None);
        let mut event = Event::new(EventKind::Create(CreateKind::File));
        event = event.add_path(PathBuf::from(if cfg!(windows) {
            r"\\?\C:\other\x.md"
        } else {
            "/other/x.md"
        }));
        b.add(&root(), Ok(event));
        assert!(b.is_empty());
    }

    /// Regression: notify messages can carry absolute paths.
    #[test]
    fn watch_errors_carry_no_paths() {
        let secret = if cfg!(windows) {
            r"C:\Users\someone\private"
        } else {
            "/home/someone/private"
        };
        let e = watch_error(notify::Error::generic(&format!("failed at {secret}")));
        assert!(!e.to_string().contains("someone"), "{e}");
        let e = watch_error(notify::Error::io(io::Error::other(format!("bad {secret}"))));
        assert!(!e.to_string().contains("someone"), "{e}");
    }
}
