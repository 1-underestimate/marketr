//! Regression tests added during review.
mod common;

use std::cmp::Ordering;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_core::{WatchConfig, Watcher, natural_cmp};
use common::*;

/// Trashing a link that points outside the root removes only the link.
#[test]
fn trash_of_a_link_to_outside_keeps_the_target() {
    let (dir, ws) = workspace();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "private.txt", "keep me");
    if !try_dir_link(outside.path(), &abs(dir.path(), "out")) {
        eprintln!("skipping: the OS does not allow directory links here");
        return;
    }
    let trashed = ws.trash(["out"]).unwrap();
    assert_eq!(trashed.len(), 1);
    assert!(!exists(dir.path(), "out"));
    assert_eq!(read(outside.path(), "private.txt"), "keep me");
}

/// `sort_by` may panic on an inconsistent comparator, so the order used by
/// `list_dir` must be total, also for digits (ASCII and full-width, which
/// compare as numbers), case and non-ASCII letters.
#[test]
fn natural_order_is_a_total_order() {
    let alphabet: Vec<char> =
        "0019aAbBz-_. \u{130}i\u{307}\u{212a}k\u{e9}\u{c9}\u{ff10}\u{ff11}\u{ff19}\u{ff41}\u{3042}"
            .chars()
            .collect();
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let words: Vec<String> = (0..300)
        .map(|_| {
            let len = (next() % 5) as usize;
            (0..len)
                .map(|_| alphabet[(next() % alphabet.len() as u64) as usize])
                .collect()
        })
        .collect();
    let cmp = |a: &String, b: &String| natural_cmp(a, b).then_with(|| a.cmp(b));
    for a in &words {
        for b in &words {
            assert_eq!(cmp(a, b), cmp(b, a).reverse(), "{a:?} / {b:?}");
            if cmp(a, b) != Ordering::Less {
                continue;
            }
            for c in words.iter().take(50) {
                if cmp(b, c) == Ordering::Less {
                    assert_eq!(cmp(a, c), Ordering::Less, "{a:?} < {b:?} < {c:?}");
                }
            }
        }
    }
}

/// Dropping the watcher from inside its own callback must not deadlock.
#[test]
fn dropping_the_watcher_inside_its_callback() {
    let (dir, ws) = workspace();
    let slot: Arc<Mutex<Option<Watcher>>> = Arc::new(Mutex::new(None));
    let (done_tx, done_rx) = mpsc::channel();
    let inner = Arc::clone(&slot);
    let watcher = ws
        .watch_with(
            WatchConfig {
                debounce: Duration::from_millis(30),
            },
            move |_| {
                drop(inner.lock().unwrap().take());
                let _ = done_tx.send(());
            },
        )
        .unwrap();
    *slot.lock().unwrap() = Some(watcher);
    // Retry in case a stray event fired before the watcher was stored.
    for i in 0..3 {
        touch(dir.path(), &format!("x{i}.md"));
        done_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("callback ran and returned");
        if slot.lock().unwrap().is_none() {
            return;
        }
    }
    panic!("the watcher was never dropped from its callback");
}
