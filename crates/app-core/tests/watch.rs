mod common;

use std::collections::BTreeSet;
use std::fs;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use app_core::{WatchConfig, WatchEvent};
use common::*;

const TIMEOUT: Duration = Duration::from_secs(10);

fn config(ms: u64) -> WatchConfig {
    WatchConfig {
        debounce: Duration::from_millis(ms),
    }
}

/// Collected output of a watcher.
#[derive(Default, Debug)]
struct Seen {
    dirs: BTreeSet<String>,
    subtrees: BTreeSet<String>,
    batches: usize,
    rescans: usize,
}

impl Seen {
    fn add(&mut self, event: WatchEvent) {
        self.batches += 1;
        match event {
            WatchEvent::Changed(c) => {
                self.dirs.extend(c.dirs.iter().map(|d| d.as_str().to_owned()));
                self.subtrees.extend(c.subtrees.iter().map(|d| d.as_str().to_owned()));
            }
            WatchEvent::Rescan => self.rescans += 1,
        }
    }

    fn has_all(&self, want: &[&str]) -> bool {
        want.iter().all(|w| self.dirs.contains(*w))
    }
}

/// Receives until every folder in `want` was reported, or the timeout.
fn wait_for(rx: &Receiver<WatchEvent>, want: &[&str]) -> Seen {
    let mut seen = Seen::default();
    let deadline = Instant::now() + TIMEOUT;
    while !seen.has_all(want) {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(event) => seen.add(event),
            Err(_) => panic!("timed out waiting for {want:?}; got {seen:?}"),
        }
    }
    seen
}

/// Everything that arrives within `quiet`.
fn drain(rx: &Receiver<WatchEvent>, quiet: Duration) -> Seen {
    let mut seen = Seen::default();
    while let Ok(event) = rx.recv_timeout(quiet) {
        seen.add(event);
    }
    seen
}

#[test]
fn create_modify_delete_rename_report_parent_dirs() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, "sub/existing.md", "v1");
    touch(root, "top.md");
    write(root, "a/x.md", "x");
    mkdir(root, "b");
    mkdir(root, "deep/er/est");
    let (_watcher, rx) = ws.watch(config(100)).unwrap();

    touch(root, "sub/new.md");
    let seen = wait_for(&rx, &["sub"]);
    assert_eq!(seen.rescans, 0);

    write(root, "sub/existing.md", "v2 longer");
    wait_for(&rx, &["sub"]);

    fs::remove_file(abs(root, "top.md")).unwrap();
    wait_for(&rx, &[""]);

    fs::rename(abs(root, "a/x.md"), abs(root, "b/y.md")).unwrap();
    wait_for(&rx, &["a", "b"]);

    touch(root, "deep/er/est/n.md");
    wait_for(&rx, &["deep/er/est"]);

    // Folder-level changes report the folder's parent.
    fs::create_dir(abs(root, "deep/new-folder")).unwrap();
    wait_for(&rx, &["deep"]);
}

#[test]
fn bursts_are_coalesced() {
    let (dir, ws) = workspace();
    let root = dir.path();
    mkdir(root, "burst");
    let debounce = Duration::from_millis(300);
    let (_watcher, rx) = ws.watch(WatchConfig { debounce }).unwrap();

    let start = Instant::now();
    for i in 0..200 {
        touch(root, &format!("burst/f{i}.md"));
    }
    let took = start.elapsed();
    let mut seen = wait_for(&rx, &["burst"]);
    let rest = drain(&rx, debounce * 3);
    seen.batches += rest.batches;
    // 200 creations (400+ raw events) arrive as a few batches: one per
    // debounce window the burst spans, plus slack for slow machines.
    let max = (took.as_millis() / debounce.as_millis()) as usize + 3;
    assert!(
        seen.batches <= max,
        "{} batches for a burst of {took:?} (max {max})",
        seen.batches
    );
}

#[test]
fn git_internals_are_ignored() {
    let (dir, ws) = workspace();
    let root = dir.path();
    touch(root, ".git/HEAD");
    mkdir(root, ".git/objects");
    let (_watcher, rx) = ws.watch(config(100)).unwrap();

    for i in 0..10 {
        write(root, ".git/HEAD", &format!("ref {i}"));
        touch(root, &format!(".git/objects/o{i}"));
    }
    let seen = drain(&rx, Duration::from_millis(800));
    assert_eq!(seen.batches, 0, "{seen:?}");

    // Real changes still come through afterwards.
    touch(root, "after.md");
    wait_for(&rx, &[""]);
}

#[test]
fn ignore_file_changes_mark_subtrees() {
    let (dir, ws) = workspace();
    let root = dir.path();
    mkdir(root, "docs");
    let (_watcher, rx) = ws.watch(config(100)).unwrap();

    write(root, "docs/.gitignore", "*.tmp\n");
    let seen = wait_for(&rx, &["docs"]);
    assert!(seen.subtrees.contains("docs"), "{seen:?}");
}

#[test]
fn callback_delivery() {
    let (dir, ws) = workspace();
    let root = dir.path();
    let got = Arc::new(Mutex::new(Seen::default()));
    let sink = Arc::clone(&got);
    let _watcher = ws
        .watch_with(config(50), move |event| sink.lock().unwrap().add(event))
        .unwrap();
    touch(root, "cb.md");
    let deadline = Instant::now() + TIMEOUT;
    while !got.lock().unwrap().dirs.contains("") {
        assert!(Instant::now() < deadline, "no callback");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn dropping_the_watcher_stops_it() {
    let (dir, ws) = workspace();
    let root = dir.path();
    let (watcher, rx) = ws.watch(config(50)).unwrap();
    touch(root, "before.md");
    wait_for(&rx, &[""]);
    drop(watcher);
    touch(root, "after.md");
    // The debounce thread is gone, so the channel disconnects (after any
    // event already queued) instead of timing out.
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(_) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => panic!("watcher still alive after drop"),
        }
    }
}
