//! Ignore rules (`.ignore`, `.gitignore`, `.git/info/exclude`), cached per folder.
//!
//! Each folder's rule files are compiled once and kept in a cache. Without a
//! watcher a cached folder is re-checked with a few `stat` calls on every
//! use (size and modification time of its rule files). While a [`Watcher`]
//! of the workspace runs, its events invalidate the cache instead, so a
//! listing costs no `stat` per ancestor; entries are still re-checked after
//! [`RECHECK_AFTER`] in case an event was missed.
//!
//! Folders above the root (up to the file system root) contribute their
//! `.ignore`, and, when the root lies inside a repository, the `.gitignore`
//! and `info/exclude` from the repository root down. They are not watched
//! and are re-checked after [`RECHECK_AFTER`].
//!
//! [`Watcher`]: crate::Watcher

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::path::RelPath;

/// Upper bound on cached folders; the cache is simply cleared when full.
const MAX_CACHED_DIRS: usize = 4096;

/// How long a cached folder is trusted without a `stat` (while watched, and
/// for the unwatched folders above the root).
pub(crate) const RECHECK_AFTER: Duration = Duration::from_secs(2);

/// Git matches ignore patterns case-insensitively where the file system is.
const CASE_INSENSITIVE: bool = cfg!(any(windows, target_os = "macos"));

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GitMarker {
    None,
    Dir,
    File,
}

/// What the rule files of one folder looked like when compiled.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    dot_ignore: Option<FileStamp>,
    gitignore: Option<FileStamp>,
    git: GitMarker,
    exclude: Option<FileStamp>,
}

/// Compiled rules of one folder.
struct Level {
    stamp: Stamp,
    dot_ignore: Option<Gitignore>,
    gitignore: Option<Gitignore>,
    exclude: Option<Gitignore>,
}

impl Level {
    /// A folder with `.git` starts a new repository: git rules above it stop applying.
    fn is_repo_root(&self) -> bool {
        self.stamp.git != GitMarker::None
    }

    /// True if the level has any rule that applies (git rules only if `git`).
    fn has_rules(&self, git: bool) -> bool {
        self.dot_ignore.is_some() || (git && (self.gitignore.is_some() || self.exclude.is_some()))
    }
}

/// Like git, symlinked rule files are not followed.
fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::symlink_metadata(path).ok()?;
    meta.is_file().then(|| FileStamp {
        modified: meta.modified().ok(),
        len: meta.len(),
    })
}

fn git_marker(dir: &Path) -> GitMarker {
    match fs::symlink_metadata(dir.join(".git")) {
        Ok(m) if m.is_dir() => GitMarker::Dir,
        Ok(_) => GitMarker::File,
        Err(_) => GitMarker::None,
    }
}

/// Stamps a folder's rule files; with `git` false only `.ignore` is looked at.
fn stamp(dir: &Path, git: bool) -> Stamp {
    let marker = if git {
        git_marker(dir)
    } else {
        GitMarker::None
    };
    Stamp {
        dot_ignore: file_stamp(&dir.join(".ignore")),
        gitignore: if git {
            file_stamp(&dir.join(".gitignore"))
        } else {
            None
        },
        git: marker,
        exclude: if marker == GitMarker::Dir {
            file_stamp(&dir.join(".git").join("info").join("exclude"))
        } else {
            None
        },
    }
}

/// Compiles one rule file; invalid lines are skipped, valid ones kept.
fn compile(dir: &Path, file: &Path) -> Option<Gitignore> {
    let mut builder = GitignoreBuilder::new(dir);
    builder.case_insensitive(CASE_INSENSITIVE).ok()?;
    let _partial_errors = builder.add(file);
    let gi = builder.build().ok()?;
    (!gi.is_empty()).then_some(gi)
}

fn build(dir: &Path, stamp: Stamp) -> Level {
    Level {
        stamp,
        dot_ignore: stamp
            .dot_ignore
            .and_then(|_| compile(dir, &dir.join(".ignore"))),
        gitignore: stamp
            .gitignore
            .and_then(|_| compile(dir, &dir.join(".gitignore"))),
        exclude: stamp
            .exclude
            .and_then(|_| compile(dir, &dir.join(".git").join("info").join("exclude"))),
    }
}

/// One level as applied to a folder.
struct Applied {
    /// Byte offset into the matched path (see [`DirRules::prefix`]) where
    /// the path relative to this level's folder starts.
    offset: usize,
    level: Arc<Level>,
    /// Whether `.gitignore` and `info/exclude` still apply (false above a
    /// nested repository). `.ignore` always does, as in ripgrep.
    git: bool,
}

type Picker = fn(&Level) -> Option<&Gitignore>;

/// Precedence (as in ripgrep): any `.ignore` beats any `.gitignore`, which
/// beats `info/exclude`; within a kind the deepest folder wins.
const PICKERS: [(Picker, bool); 3] = [
    (|l| l.dot_ignore.as_ref(), false),
    (|l| l.gitignore.as_ref(), true),
    (|l| l.exclude.as_ref(), true),
];

fn matches(prefix: &str, levels: &[Applied], rel: &str, is_dir: bool) -> bool {
    let joined;
    let path = if prefix.is_empty() {
        rel
    } else {
        joined = format!("{prefix}{rel}");
        joined.as_str()
    };
    for (pick, is_git_kind) in PICKERS {
        for applied in levels.iter().rev() {
            if is_git_kind && !applied.git {
                continue;
            }
            if let Some(gi) = pick(&applied.level) {
                match gi.matched(&path[applied.offset..], is_dir) {
                    Match::Ignore(_) => return true,
                    Match::Whitelist(_) => return false,
                    Match::None => {}
                }
            }
        }
    }
    false
}

/// The ignore rules for the entries of one folder.
pub(crate) struct DirRules {
    /// The folder itself (or an ancestor) is ignored, so everything inside is.
    all_ignored: bool,
    /// Prepended to a root-relative path so the folders above the root can
    /// match it (`"proj/"` when the farthest such folder is the root's parent).
    prefix: Arc<str>,
    levels: Vec<Applied>,
}

impl DirRules {
    /// `rel` is the entry's root-relative path.
    pub(crate) fn is_ignored(&self, rel: &str, is_dir: bool) -> bool {
        if self.all_ignored {
            return true;
        }
        !self.levels.is_empty() && matches(&self.prefix, &self.levels, rel, is_dir)
    }
}

struct Cached {
    level: Arc<Level>,
    checked: Instant,
}

/// One folder above the root.
struct Ancestor {
    dir: PathBuf,
    /// The root's path relative to `dir`, with a trailing `/`.
    prefix: Arc<str>,
}

/// The levels of the folders above the root, nearest first.
#[derive(Default)]
struct Outer {
    checked: Option<Instant>,
    /// Per ancestor: its level and whether its git rules apply (it lies
    /// between the root and the enclosing repository root, inclusive).
    levels: Vec<(Arc<Level>, bool)>,
}

pub(crate) struct RuleCache {
    root: PathBuf,
    ancestors: Vec<Ancestor>,
    /// Keyed by root-relative folder path; ordered so a subtree can be dropped.
    dirs: Mutex<BTreeMap<String, Cached>>,
    outer: Mutex<Outer>,
    /// Running watchers that invalidate this cache.
    watchers: AtomicUsize,
    /// Bumped on every invalidation; a level read before it is not cached.
    epoch: AtomicU64,
}

impl RuleCache {
    pub(crate) fn new(root: &Path) -> Self {
        let mut ancestors = Vec::new();
        let mut rel: Vec<String> = Vec::new();
        let mut cur = root;
        while let Some(parent) = cur.parent() {
            let Some(name) = cur.file_name().and_then(|n| n.to_str()) else {
                break; // A non-Unicode folder name can not be matched.
            };
            rel.insert(0, name.to_owned());
            let mut prefix = rel.join("/");
            prefix.push('/');
            ancestors.push(Ancestor {
                dir: parent.to_path_buf(),
                prefix: prefix.into(),
            });
            cur = parent;
        }
        RuleCache {
            root: root.to_path_buf(),
            ancestors,
            dirs: Mutex::default(),
            outer: Mutex::default(),
            watchers: AtomicUsize::new(0),
            epoch: AtomicU64::new(0),
        }
    }

    fn lock_dirs(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Cached>> {
        self.dirs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The level of the folder `rel` (at `abs`).
    fn level(&self, rel: &str, abs: &Path, now: Instant) -> Arc<Level> {
        let watched = self.watchers.load(Ordering::Acquire) > 0;
        let epoch = self.epoch.load(Ordering::Acquire);
        let known = {
            let dirs = self.lock_dirs();
            match dirs.get(rel) {
                Some(c) if watched && now.saturating_duration_since(c.checked) < RECHECK_AFTER => {
                    return Arc::clone(&c.level);
                }
                Some(c) => Some(Arc::clone(&c.level)),
                None => None,
            }
        };
        let stamp = stamp(abs, true);
        let level = match known {
            Some(level) if level.stamp == stamp => level,
            _ => Arc::new(build(abs, stamp)),
        };
        let mut dirs = self.lock_dirs();
        // An invalidation since `epoch` may concern what was just read.
        if self.epoch.load(Ordering::Acquire) == epoch {
            if let Some(c) = dirs.get_mut(rel) {
                c.level = Arc::clone(&level);
                c.checked = now;
            } else {
                if dirs.len() >= MAX_CACHED_DIRS {
                    dirs.clear();
                }
                dirs.insert(
                    rel.to_owned(),
                    Cached {
                        level: Arc::clone(&level),
                        checked: now,
                    },
                );
            }
        }
        level
    }

    /// The levels above the root, re-checked after [`RECHECK_AFTER`].
    fn outer(&self, now: Instant) -> Vec<(Arc<Level>, bool)> {
        let previous = {
            let outer = self.outer.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(checked) = outer.checked
                && now.saturating_duration_since(checked) < RECHECK_AFTER
            {
                return outer.levels.clone();
            }
            outer.levels.clone()
        };
        let mut levels = Vec::with_capacity(self.ancestors.len());
        // Git rules are read until the enclosing repository root is passed.
        let mut searching = true;
        for (i, ancestor) in self.ancestors.iter().enumerate() {
            let stamp = stamp(&ancestor.dir, searching);
            let level = match previous.get(i) {
                Some((level, _)) if level.stamp == stamp => Arc::clone(level),
                _ => Arc::new(build(&ancestor.dir, stamp)),
            };
            let git = searching;
            if level.is_repo_root() {
                searching = false;
            }
            levels.push((level, git));
        }
        // Without an enclosing repository, no outer git rule applies.
        if searching {
            for (_, git) in &mut levels {
                *git = false;
            }
        }
        let mut outer = self.outer.lock().unwrap_or_else(PoisonError::into_inner);
        outer.checked = Some(now);
        outer.levels = levels.clone();
        levels
    }

    /// Collects the rules that apply to the entries of `dir` (a canonical
    /// root-relative folder).
    ///
    /// Follows git: once a folder is ignored, nothing below it can be
    /// re-included, so deeper rule files are not even read. The root itself
    /// is never treated as ignored by the folders above it (as in ripgrep).
    pub(crate) fn for_dir(&self, dir: &RelPath) -> DirRules {
        let now = Instant::now();
        let root_level = self.level("", &self.root, now);
        // Outer levels, farthest first.
        let outer = self.outer(now);
        let root_is_repo = root_level.is_repo_root();
        let mut picked: Vec<(usize, Arc<Level>, bool)> = Vec::new();
        for (i, (level, git)) in outer.iter().enumerate().rev() {
            let git = *git && !root_is_repo;
            if level.has_rules(git) {
                picked.push((i, Arc::clone(level), git));
            }
        }
        let prefix: Arc<str> = match picked.first() {
            Some((i, _, _)) => Arc::clone(&self.ancestors[*i].prefix),
            None => Arc::from(""),
        };
        let mut levels: Vec<Applied> = picked
            .into_iter()
            .map(|(i, level, git)| Applied {
                offset: prefix.len() - self.ancestors[i].prefix.len(),
                level,
                git,
            })
            .collect();
        let base = prefix.len();
        if root_level.has_rules(true) {
            levels.push(Applied {
                offset: base,
                level: root_level,
                git: true,
            });
        }
        let full = dir.as_str();
        let mut abs = self.root.clone();
        let mut end = 0;
        for comp in dir.components() {
            end = if end == 0 {
                comp.len()
            } else {
                end + 1 + comp.len()
            };
            let rel = &full[..end];
            if !levels.is_empty() && matches(&prefix, &levels, rel, true) {
                return DirRules {
                    all_ignored: true,
                    prefix,
                    levels: Vec::new(),
                };
            }
            abs.push(comp);
            let level = self.level(rel, &abs, now);
            if level.is_repo_root() {
                // A nested repository: git rules above it stop, `.ignore` stays.
                for applied in &mut levels {
                    applied.git = false;
                }
                levels.retain(|a| a.level.has_rules(false));
            }
            if level.has_rules(true) {
                levels.push(Applied {
                    offset: base + end + 1,
                    level,
                    git: true,
                });
            }
        }
        DirRules {
            all_ignored: false,
            prefix,
            levels,
        }
    }

    /// The rule files of folder `rel` changed (or its `.git`).
    pub(crate) fn invalidate(&self, rel: &str) {
        let mut dirs = self.lock_dirs();
        self.epoch.fetch_add(1, Ordering::AcqRel);
        dirs.remove(rel);
    }

    /// The folder `rel` was created, removed or renamed: drop it and
    /// everything cached below it.
    pub(crate) fn invalidate_tree(&self, rel: &str) {
        let mut dirs = self.lock_dirs();
        self.epoch.fetch_add(1, Ordering::AcqRel);
        if rel.is_empty() {
            dirs.clear();
            return;
        }
        dirs.remove(rel);
        // Keys under `rel/` sort between `rel/` and `rel0` ('0' follows '/').
        let lo = format!("{rel}/");
        let hi = format!("{rel}0");
        let doomed: Vec<String> = dirs.range(lo..hi).map(|(k, _)| k.clone()).collect();
        for key in doomed {
            dirs.remove(&key);
        }
    }

    /// Events may have been lost: forget everything.
    pub(crate) fn invalidate_all(&self) {
        let mut dirs = self.lock_dirs();
        self.epoch.fetch_add(1, Ordering::AcqRel);
        dirs.clear();
        drop(dirs);
        self.outer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .checked = None;
    }

    /// A watcher started reporting changes. What was cached before it may
    /// have changed unseen, so the cache starts over.
    pub(crate) fn watch_started(&self) {
        self.invalidate_all();
        self.watchers.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn watch_stopped(&self) {
        self.watchers.fetch_sub(1, Ordering::AcqRel);
    }

    #[cfg(test)]
    fn cached_dirs(&self) -> Vec<String> {
        self.lock_dirs().keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalidate_tree_drops_only_the_subtree() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        for d in ["a/b/c", "a-b", "a0", "ab"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        let cache = RuleCache::new(&root);
        for d in ["a/b/c", "a-b", "a0", "ab"] {
            cache.for_dir(&RelPath::new(d).unwrap());
        }
        cache.invalidate_tree("a");
        assert_eq!(cache.cached_dirs(), vec!["", "a-b", "a0", "ab"]);
        cache.invalidate_tree("");
        assert!(cache.cached_dirs().is_empty());
    }

    /// While watched, a cached folder is not re-checked with `stat` (the
    /// events invalidate it); unwatched, every use re-checks.
    #[test]
    fn watched_cache_trusts_events_instead_of_stat() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let cache = RuleCache::new(&root);
        let top = RelPath::root();
        let ignored = |c: &RuleCache| c.for_dir(&top).is_ignored("a.md", false);

        fs::write(root.join(".gitignore"), "b.md\n").unwrap();
        assert!(!ignored(&cache));
        fs::write(
            root.join(".gitignore"),
            "a.md\n# longer, so the size differs\n",
        )
        .unwrap();
        assert!(ignored(&cache), "unwatched: picked up at once");

        cache.watch_started();
        assert!(ignored(&cache));
        fs::write(root.join(".gitignore"), "b.md\n").unwrap();
        assert!(
            ignored(&cache),
            "watched: cached until an event says otherwise"
        );
        cache.invalidate("");
        assert!(!ignored(&cache), "the event invalidated it");
        cache.watch_stopped();
        fs::write(
            root.join(".gitignore"),
            "a.md\n# longer, so the size differs\n",
        )
        .unwrap();
        assert!(ignored(&cache), "unwatched again: re-checked");
    }

    #[test]
    fn ancestors_carry_the_root_prefix() {
        let root = if cfg!(windows) {
            PathBuf::from(r"\\?\C:\x\proj\sub")
        } else {
            PathBuf::from("/x/proj/sub")
        };
        let cache = RuleCache::new(&root);
        let prefixes: Vec<&str> = cache.ancestors.iter().map(|a| &*a.prefix).collect();
        assert_eq!(prefixes, vec!["sub/", "proj/sub/", "x/proj/sub/"]);
    }
}
