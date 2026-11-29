//! Index and search speed on a large vault. The time bounds are only
//! checked in release builds (`cargo test -p app-core --release --test
//! notes_perf -- --nocapture`); debug builds just print the timings.

use std::time::{Duration, Instant, SystemTime};

use app_core::{RelPath, Vault};

const NOTES: usize = 5_000;
const NOTE_BYTES: usize = 5_000;

const WORDS: &[&str] = &[
    "launch",
    "campaign",
    "audience",
    "rocket",
    "storyboard",
    "script",
    "research",
    "clip",
    "board",
    "video",
    "thumbnail",
    "hook",
    "retention",
    "brand",
    "voice",
    "creator",
    "draft",
    "review",
    "budget",
    "schedule",
    "the",
    "a",
    "and",
    "of",
    "to",
    "in",
    "with",
    "for",
    "on",
    "企画",
    "会議",
    "台本",
    "絵コンテ",
    "撮影",
    "編集",
    "公開",
    "分析",
    "視聴者",
    "メモ",
];

/// A deterministic note of about `NOTE_BYTES` with links and tags.
fn note_text(i: usize, seed: &mut u64) -> String {
    let mut next = |n: usize| {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed % n as u64) as usize
    };
    let mut text = format!("---\ntags: [area{}]\n---\n# Note {i}\n\n", i % 20);
    while text.len() < NOTE_BYTES {
        match next(30) {
            0 => text.push_str(&format!("[[Note {}]] ", next(NOTES))),
            1 => text.push_str(&format!("#topic{} ", next(50))),
            2 => text.push_str("\n\n## Section\n"),
            3 => text.push_str(&format!("[[Missing {}]] ", next(200))),
            _ => {
                text.push_str(WORDS[next(WORDS.len())]);
                text.push(' ');
            }
        }
    }
    if i == 4_321 {
        text.push_str("\nthe unique zebracorn sentence\n");
    }
    text
}

#[test]
fn five_thousand_notes() {
    let mut seed = 0x1234_5678_9abc_def1_u64;
    let sources: Vec<(RelPath, String)> = (0..NOTES)
        .map(|i| {
            let path = RelPath::new(&format!("folder{}/Note {i}.md", i % 50)).unwrap();
            (path, note_text(i, &mut seed))
        })
        .collect();
    let total: usize = sources.iter().map(|(_, s)| s.len()).sum();

    let start = Instant::now();
    let mut vault = Vault::new();
    for (i, (path, text)) in sources.iter().enumerate() {
        let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(i as u64);
        vault.upsert_note(path.clone(), text, Some(modified));
    }
    let build = start.elapsed();
    assert_eq!(vault.len(), NOTES);

    let queries = [
        "rocket launch",
        "企画 会議",
        "\"storyboard script\"",
        "zebracorn",
        "tag:area3 budget",
        "path:folder7 hook",
        "nothing-matches-this",
        "the",
    ];
    let mut worst = Duration::ZERO;
    for q in queries {
        let start = Instant::now();
        let hits = vault.search(q, 50);
        let took = start.elapsed();
        worst = worst.max(took);
        eprintln!("search {q:?}: {} hits in {took:?}", hits.len());
        if q == "zebracorn" {
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].path.as_str(), "folder21/Note 4321.md");
            assert_eq!(hits[0].snippets[0].text, "the unique zebracorn sentence");
        }
    }

    let start = Instant::now();
    let back = vault.backlinks(&RelPath::new("folder0/Note 0.md").unwrap());
    let backlinks = start.elapsed();
    let start = Instant::now();
    let suggestions = vault.suggest("note 42", 20);
    let suggest = start.elapsed();
    let start = Instant::now();
    let graph = vault.graph();
    let graph_time = start.elapsed();
    let start = Instant::now();
    let unresolved = vault.unresolved();
    let unresolved_time = start.elapsed();
    eprintln!(
        "{NOTES} notes, {:.1} MB: build {build:?}, worst search {worst:?}, \
         backlinks {backlinks:?} ({} found), suggest {suggest:?}, graph {graph_time:?} \
         ({} nodes, {} edges), unresolved {unresolved_time:?} ({} targets)",
        total as f64 / 1e6,
        back.len(),
        graph.nodes.len(),
        graph.edges.len(),
        unresolved.len(),
    );
    assert_eq!(suggestions[0].title, "Note 42");
    assert!(!back.is_empty());

    if !cfg!(debug_assertions) {
        // Generous bounds for slow machines; expect a few milliseconds.
        assert!(
            worst < Duration::from_millis(500),
            "search too slow: {worst:?}"
        );
        assert!(
            backlinks < Duration::from_millis(100),
            "backlinks too slow: {backlinks:?}"
        );
        assert!(
            suggest < Duration::from_millis(200),
            "suggest too slow: {suggest:?}"
        );
    }
}
