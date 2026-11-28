mod common;

use std::fs::File;
use std::time::{Duration, Instant};

use common::*;

/// 10,000 files in one folder list in milliseconds. The bound is generous
/// (debug build, antivirus, slow CI disks); the timing is printed.
#[test]
fn ten_thousand_entries() {
    let (dir, ws) = workspace();
    let root = dir.path();
    write(root, ".gitignore", "*.log\nbuild/\n!file7.md\n");
    mkdir(root, "big");
    let big = abs(root, "big");
    for i in 0..10_000 {
        File::create(big.join(format!("file{i}.md"))).unwrap();
    }

    let start = Instant::now();
    let cold = ws.list_dir("big").unwrap();
    let cold_time = start.elapsed();
    let start = Instant::now();
    let warm = ws.list_dir("big").unwrap();
    let warm_time = start.elapsed();
    eprintln!("list_dir of 10,000 files: cold {cold_time:?}, warm {warm_time:?}");

    assert_eq!(cold.len(), 10_000);
    assert_eq!(cold, warm);
    for (i, e) in cold.iter().enumerate() {
        assert_eq!(e.name, format!("file{i}.md"), "natural order at {i}");
    }
    assert!(cold.iter().all(|e| !e.is_ignored && e.size == Some(0)));
    let bound = Duration::from_secs(2);
    assert!(
        warm_time < bound && cold_time < bound,
        "too slow: {cold_time:?} / {warm_time:?}"
    );
}

/// A small folder 12 levels deep, each level with a `.gitignore`. Without a
/// watcher every listing re-checks the rule files of all ancestors; with
/// one, the cached rules are trusted. The timings are printed.
#[test]
fn deep_folder_with_and_without_a_watcher() {
    let (dir, ws) = workspace();
    let root = dir.path();
    let mut rel = String::new();
    for level in 0..12 {
        write(
            root,
            &format!("{rel}.gitignore"),
            &format!("*.tmp{level}\n"),
        );
        rel.push_str(&format!("d{level}/"));
    }
    for i in 0..20 {
        touch(root, &format!("{rel}f{i}.md"));
    }
    let deep = rel.trim_end_matches('/').to_owned();
    let runs = 200;
    let time = |label: &str| {
        ws.list_dir(&deep).unwrap();
        let start = Instant::now();
        for _ in 0..runs {
            assert_eq!(ws.list_dir(&deep).unwrap().len(), 20);
        }
        let each = start.elapsed() / runs;
        eprintln!("list_dir 12 levels deep, {label}: {each:?}");
        each
    };
    let unwatched = time("unwatched");
    let (_watcher, _rx) = ws.watch(app_core::WatchConfig::default()).unwrap();
    let watched = time("watched");
    let bound = Duration::from_millis(200);
    assert!(
        unwatched < bound && watched < bound,
        "too slow: {unwatched:?} / {watched:?}"
    );
}
