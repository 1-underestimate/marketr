use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use app_core::RelPath;

use super::*;
use crate::commands::Labels;

fn at(secs: u64) -> Option<SystemTime> {
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
}

const CLIP: &str = "---\ntype: clip\nurl: \"https://www.rust-lang.org/learn\"\ntitle: \"Learn Rust\"\nclipped: 2026-12-01T09:00:00+09:00\n---\n\n# Learn Rust\n\n> 所有権を学ぶ\n\n[Learn Rust](https://www.rust-lang.org/learn)\n";
const POST: &str = "---\ntype: post\ntitle: Launch teaser\nstatus: ready\ncampaign: Winter launch\n---\n\n明日、新しいアプリを公開します。\n";

/// A folder's index with a note of every kind and a few files.
fn folder() -> Vault {
    let mut vault = Vault::new();
    let mut note = |path: &str, text: &str, secs: u64| vault.upsert_note(RelPath::new(path).unwrap(), text, at(secs));
    note("notes/会議メモ.md", "# 会議メモ\n\n明日の発表の資料をまとめる。\nLaunch plan for Q1\n", 10);
    note("notes/Launch Plan.md", "# Launch Plan\n\nsteps\n", 5);
    note("notes/older.md", "We talked about the launch plan.\n", 1);
    note("clips/2026-12-01 Learn Rust.md", CLIP, 8);
    note("posts/launch.md", POST, 7);
    // A post's frontmatter outside `posts/` is a plain note.
    note("notes/post-like.md", "---\ntype: post\ntitle: Not a post here\n---\nwinter\n", 2);
    note("boards/storyboard.md", "Scene 1: オープニング\n", 3);
    for file in ["boards/storyboard.json", "boards/Plan B.json", "media/発表 写真.png", "media/teaser.mp4", "teaser/manual.pdf"] {
        vault.add_file(RelPath::new(file).unwrap());
    }
    vault
}

fn sources(vault: Vault) -> Sources {
    let names = vec!["Social".to_string(), "Story".to_string()];
    let labels = Labels {
        nav_expanded: false,
        section_names: &names,
    };
    let commands = Command::palette(names.len())
        .into_iter()
        .map(|command| CommandEntry::new(command, command.palette_label(labels)))
        .collect();
    Sources {
        vault: Some(Arc::new(vault)),
        commands: Arc::new(commands),
        open: Arc::new(vec![
            OpenEntry::Section { id: 1, name: "Social".into() },
            OpenEntry::Section { id: 2, name: "Story".into() },
            OpenEntry::Page {
                section: 2,
                pane: 5,
                tab: 0,
                title: "Rust ブログ".into(),
                url: "https://blog.rust-lang.org/".into(),
            },
        ]),
        recent: Vec::new(),
        lang: Lang::En,
    }
}

fn find(sources: &Sources, typed: &str, filter: Filter) -> Found {
    run(sources, &Query::new(typed, filter), &AtomicBool::new(false)).expect("not cancelled")
}

/// The titles of the group `kind`.
fn titles(found: &Found, kind: Kind) -> Vec<String> {
    found
        .groups
        .iter()
        .find(|(group, _)| *group == Group::Kind(kind))
        .map(|(_, hits)| hits.iter().map(|hit| hit.title.clone()).collect())
        .unwrap_or_default()
}

fn first(found: &Found, kind: Kind) -> Hit {
    found
        .groups
        .iter()
        .find(|(group, _)| *group == Group::Kind(kind))
        .and_then(|(_, hits)| hits.first().cloned())
        .unwrap_or_else(|| panic!("no {kind:?} in {found:?}"))
}

fn groups(found: &Found) -> Vec<Group> {
    found.groups.iter().map(|(group, _)| *group).collect()
}

#[test]
fn japanese_and_english_find_every_kind_in_one_box() {
    let s = sources(folder());
    // A phrase in Japanese, no spaces: the note with the line that
    // matched, and the picture by its name.
    let found = find(&s, "発表", Filter::All);
    let note = first(&found, Kind::Note);
    assert_eq!(note.title, "会議メモ");
    assert_eq!(note.detail, "明日の発表の資料をまとめる。");
    assert_eq!(titles(&found, Kind::File), ["発表 写真.png"]);
    // Several words, in any order, without spaces between them in the text.
    assert_eq!(titles(&find(&s, "資料 発表", Filter::All), Kind::Note), ["会議メモ"]);
    assert_eq!(titles(&find(&s, "公開 明日", Filter::All), Kind::Post), ["Launch teaser"]);
    // Mixed case; a clip by its title and by its address.
    let found = find(&s, "learn RUST", Filter::All);
    assert_eq!(titles(&found, Kind::Clip), ["Learn Rust"]);
    let clip = first(&find(&s, "rust-lang.org/learn", Filter::All), Kind::Clip);
    assert_eq!(clip.target, Target::Clip { path: "clips/2026-12-01 Learn Rust.md".into() });
    // A quote of the clip, in Japanese.
    assert_eq!(titles(&find(&s, "所有権", Filter::All), Kind::Clip), ["Learn Rust"]);
    // A post by its campaign and its status, and what its row says.
    let post = first(&find(&s, "winter launch", Filter::All), Kind::Post);
    assert_eq!(post.title, "Launch teaser");
    assert!(post.detail.starts_with("Ready \u{b7} Winter launch"), "{}", post.detail);
    assert_eq!(titles(&find(&s, "ready", Filter::Posts), Kind::Post), ["Launch teaser"]);
    // The page open in a Browser tab, by its title and its address.
    assert_eq!(titles(&find(&s, "ブログ", Filter::All), Kind::Open), ["Rust ブログ"]);
    assert_eq!(titles(&find(&s, "blog.rust", Filter::All), Kind::Open), ["Rust ブログ"]);
    // A section by its name.
    assert_eq!(titles(&find(&s, "story", Filter::All), Kind::Open)[0], "Story");
    // Nothing matches: nothing found, in no group.
    assert!(find(&s, "zzzz-nowhere", Filter::All).is_empty());
}

#[test]
fn the_groups_come_in_a_fixed_order_and_a_name_beats_a_text() {
    let s = sources(folder());
    let found = find(&s, "launch", Filter::All);
    // Fixed order, only the groups with something in them.
    let order: Vec<Group> = Kind::ORDER.iter().map(|kind| Group::Kind(*kind)).filter(|group| groups(&found).contains(group)).collect();
    assert_eq!(groups(&found), order);
    assert_eq!(groups(&found)[..2], [Group::Kind(Kind::Note), Group::Kind(Kind::Post)]);
    // A title match first; then the text matches, newer before older.
    assert_eq!(titles(&find(&s, "launch plan", Filter::Notes), Kind::Note), ["Launch Plan", "会議メモ", "older"]);
    // A file's name before a match in its folder only.
    assert_eq!(titles(&find(&s, "teaser", Filter::Files), Kind::File), ["teaser.mp4", "manual.pdf"]);
    // Commands of the same worth keep the registry's order.
    let sections = titles(&find(&s, "section", Filter::Commands), Kind::Command);
    assert_eq!(sections[..2], ["Section: Next Section", "Section: Previous Section"]);
    // The group limits apply when every kind is searched.
    let all = find(&s, "e", Filter::All);
    for (group, hits) in &all.groups {
        if let Group::Kind(kind) = group {
            assert!(hits.len() <= kind.limit_among_others(), "{group:?}");
        }
    }
    assert!(find(&s, "e", Filter::Commands).len() > Kind::Command.limit_among_others());
}

#[test]
fn chips_narrow_the_search_and_a_leading_angle_asks_for_commands() {
    assert_eq!(
        Query::new("  >toggle theme ", Filter::Notes),
        Query { text: "toggle theme".into(), filter: Filter::Commands }
    );
    assert_eq!(Query::new(">", Filter::All), Query { text: String::new(), filter: Filter::Commands });
    assert_eq!(Query::new(" 発表 ", Filter::Posts), Query { text: "発表".into(), filter: Filter::Posts });
    assert!(Query::new("   ", Filter::All).is_empty());
    // Tab and Shift+Tab go round.
    assert_eq!(Filter::All.next(), Filter::Notes);
    assert_eq!(Filter::Guide.next(), Filter::All);
    assert_eq!(Filter::All.previous(), Filter::Guide);
    for filter in Filter::ALL {
        assert_eq!(filter.next().previous(), filter);
    }
    let s = sources(folder());
    let found = find(&s, ">toggle theme", Filter::All);
    assert_eq!(groups(&found), [Group::Kind(Kind::Command)]);
    assert_eq!(titles(&found, Kind::Command), ["View: Toggle Light or Dark Theme"]);
    // One kind under its chip; Files holds the boards too.
    assert_eq!(groups(&find(&s, "launch", Filter::Posts)), [Group::Kind(Kind::Post)]);
    assert_eq!(groups(&find(&s, "launch", Filter::Notes)), [Group::Kind(Kind::Note)]);
    assert_eq!(groups(&find(&s, "a", Filter::Files)), [Group::Kind(Kind::Board), Group::Kind(Kind::File)]);
    assert_eq!(groups(&find(&s, "postiz", Filter::Guide)), [Group::Kind(Kind::Guide)]);
    // A chip with nothing typed lists that kind.
    assert_eq!(titles(&find(&s, "", Filter::Posts), Kind::Post), ["Launch teaser"]);
    assert_eq!(titles(&find(&s, "", Filter::Clips), Kind::Clip), ["Learn Rust"]);
    assert!(titles(&find(&s, ">", Filter::All), Kind::Command).len() > 20);
    assert_eq!(titles(&find(&s, "", Filter::Guide), Kind::Guide).len(), PAGES.len());
    for filter in Filter::ALL {
        assert!(!filter.label().is_empty());
    }
}

#[test]
fn each_result_goes_where_its_kind_opens() {
    let s = sources(folder());
    assert_eq!(
        first(&find(&s, "発表", Filter::All), Kind::Note).target,
        Target::Note { path: "notes/会議メモ.md".into(), line: Some(2) }
    );
    // A title match has no line of its own to go to.
    assert_eq!(
        first(&find(&s, "launch plan", Filter::Notes), Kind::Note).target,
        Target::Note { path: "notes/Launch Plan.md".into(), line: None }
    );
    assert_eq!(first(&find(&s, "所有権", Filter::All), Kind::Clip).target, Target::Clip { path: "clips/2026-12-01 Learn Rust.md".into() });
    assert_eq!(first(&find(&s, "teaser", Filter::Posts), Kind::Post).target, Target::Post { path: "posts/launch.md".into() });
    // A post's frontmatter outside `posts/` stays a note.
    assert_eq!(first(&find(&s, "winter", Filter::Notes), Kind::Note).title, "Not a post here");
    // A board by its name, and by the text beside it.
    assert_eq!(first(&find(&s, "plan b", Filter::All), Kind::Board).target, Target::Board { name: "Plan B".into() });
    let beside = first(&find(&s, "オープニング", Filter::All), Kind::Board);
    assert_eq!(beside.target, Target::Board { name: "storyboard".into() });
    assert_eq!(beside.detail, "Scene 1: オープニング");
    // One row for a board found both ways.
    assert_eq!(titles(&find(&s, "storyboard", Filter::All), Kind::Board), ["storyboard"]);
    assert_eq!(first(&find(&s, "mp4", Filter::All), Kind::File).target, Target::File { path: "media/teaser.mp4".into() });
    assert_eq!(
        first(&find(&s, "toggle theme", Filter::All), Kind::Command).target,
        Target::Command(Command::ToggleTheme)
    );
    let convert = first(&find(&s, "convert compress", Filter::Guide), Kind::Guide);
    assert_eq!(
        convert.target,
        Target::Guide {
            page: guide::page_index("usage").unwrap(),
            lang: Lang::En,
            heading: Some("convert--compress".into())
        }
    );
    // A page by its title, before its headings.
    let postiz = first(&find(&s, "postiz", Filter::Guide), Kind::Guide);
    assert_eq!(postiz.title, "Posting with Postiz");
    assert_eq!(postiz.target, Target::Guide { page: guide::page_index("postiz").unwrap(), lang: Lang::En, heading: None });
    // The other language's page title finds the page too.
    assert_eq!(first(&find(&s, "使い方", Filter::Guide), Kind::Guide).title, "Usage");
    assert_eq!(first(&find(&s, "social", Filter::All), Kind::Open).target, Target::Section { id: 1 });
    assert_eq!(first(&find(&s, "ブログ", Filter::All), Kind::Open).target, Target::Page { section: 2, pane: 5, tab: 0 });
}

#[test]
fn a_result_gone_since_the_search_is_said_to_be_gone() {
    let mut vault = folder();
    let s = sources(folder());
    let note = first(&find(&s, "発表", Filter::Notes), Kind::Note).target;
    let board = first(&find(&s, "plan b", Filter::All), Kind::Board).target;
    let beside = first(&find(&s, "オープニング", Filter::All), Kind::Board).target;
    let file = first(&find(&s, "mp4", Filter::All), Kind::File).target;
    for target in [&note, &board, &beside, &file] {
        assert!(in_folder(&vault, target), "{target:?}");
    }
    // Trashed, renamed: no longer there under the name the search found.
    assert!(vault.remove(&RelPath::new("notes/会議メモ.md").unwrap()));
    assert!(vault.remove(&RelPath::new("boards/Plan B.json").unwrap()));
    assert!(vault.rename(&RelPath::new("media/teaser.mp4").unwrap(), RelPath::new("media/final.mp4").unwrap()));
    assert!(!in_folder(&vault, &note));
    assert!(!in_folder(&vault, &board));
    assert!(!in_folder(&vault, &file));
    // A board with only its text beside it left is still a board.
    assert!(vault.remove(&RelPath::new("boards/storyboard.json").unwrap()));
    assert!(in_folder(&vault, &beside));
    // What is not a file of the folder is not asked about here.
    assert!(in_folder(&vault, &Target::Command(Command::About)));
    // Each kind says what has gone and what to do, nothing else opens.
    for target in [&note, &board, &file, &Target::Section { id: 9 }, &Target::Page { section: 1, pane: 2, tab: 3 }] {
        let line = gone_sentence(target);
        assert!(line.contains("Search again"), "{line}");
        assert_eq!(line.matches(". ").count(), 1, "two sentences: {line}");
    }
    // Things opened lately that have gone leave the list too.
    let mut s = sources(vault);
    s.recent = vec![Hit { kind: Kind::Board, title: "Plan B".into(), detail: String::new(), target: board }];
    assert!(!find(&s, "", Filter::All).groups.iter().flat_map(|(_, hits)| hits).any(|hit| hit.title == "Plan B"));
}

#[test]
fn widths_and_scripts_match_as_the_notes_search_matches_them() {
    // Case-folded only, as `Search in Notes` folds: full-width letters
    // match their own lower case, not the half-width ones; half-width and
    // full-width katakana, and hiragana and katakana, are different text.
    let mut vault = Vault::new();
    vault.upsert_note(RelPath::new("w.md").unwrap(), "ＡＢＣ　テスト\n", at(1));
    let s = sources(vault.clone());
    for (typed, found) in [("ａｂｃ", true), ("ABC", false), ("ﾃｽﾄ", false), ("てすと", false), ("テスト", true)] {
        let ours = !titles(&find(&s, typed, Filter::Notes), Kind::Note).is_empty();
        assert_eq!(ours, found, "{typed}");
        assert_eq!(ours, !vault.search(typed, 5).is_empty(), "{typed}: as the notes search");
    }
}

#[test]
fn every_row_has_a_bundled_icon() {
    use gpui_kit::AssetSource as _;
    let s = sources(folder());
    let mut hits: Vec<Hit> = Vec::new();
    for query in ["発表", "rust", "teaser", "storyboard", "postiz", "toggle", "social", "pdf", "png"] {
        hits.extend(find(&s, query, Filter::All).groups.into_iter().flat_map(|(_, hits)| hits));
    }
    let kinds: std::collections::HashSet<Kind> = hits.iter().map(|hit| hit.kind).collect();
    assert_eq!(kinds.len(), Kind::ORDER.len(), "{kinds:?}");
    for hit in hits {
        let icon = hit.icon();
        assert!(crate::assets::Assets.load(icon).ok().flatten().is_some(), "{hit:?}: {icon}");
    }
}

#[test]
fn a_newer_search_makes_the_older_one_stale() {
    let mut requests = Requests::default();
    let (first, first_cancel) = requests.ask();
    assert!(requests.is_newest(first));
    let (second, second_cancel) = requests.ask();
    assert!(first_cancel.load(Ordering::Relaxed));
    assert!(!second_cancel.load(Ordering::Relaxed));
    assert!(!requests.is_newest(first));
    assert!(requests.is_newest(second));
    requests.stop();
    assert!(second_cancel.load(Ordering::Relaxed));
    assert!(!requests.is_newest(second));
    // A stopped search gives nothing to show.
    let s = sources(folder());
    assert_eq!(run(&s, &Query::new("launch", Filter::All), &AtomicBool::new(true)), None);
}

#[test]
fn nothing_typed_shows_what_was_opened_lately() {
    let vault = folder();
    let mut recent = Recent::default();
    let post = opened_file(&vault, "posts/launch.md").unwrap();
    assert_eq!(post.kind, Kind::Post);
    let picture = opened_file(&vault, "media/発表 写真.png").unwrap();
    assert_eq!(picture.target, Target::File { path: "media/発表 写真.png".into() });
    assert_eq!(opened_file(&vault, "boards/Plan B.json").unwrap().target, Target::Board { name: "Plan B".into() });
    // Not indexed yet (just made, or the folder still loading): by its name.
    let new_note = opened_file(&vault, "notes/new idea.md").unwrap();
    assert_eq!(new_note.title, "new idea");
    assert_eq!(new_note.target, Target::Note { path: "notes/new idea.md".into(), line: None });
    assert_eq!(opened_file(&vault, "../outside.md"), None);
    recent.opened(post.clone());
    recent.opened(picture.clone());
    // Opened again: one row, at the top.
    recent.opened(post.clone());
    // A command is not a place.
    recent.opened(Hit { kind: Kind::Command, title: "x".into(), detail: String::new(), target: Target::Command(Command::About) });
    // A file gone since is left out.
    recent.opened(Hit { kind: Kind::File, title: "gone.png".into(), detail: String::new(), target: Target::File { path: "gone.png".into() } });
    let list = recent.list();
    assert_eq!(list.len(), 3);
    let mut s = sources(vault);
    s.recent = list;
    let found = find(&s, "", Filter::All);
    assert_eq!(groups(&found), [Group::Recent]);
    let rows = &found.groups[0].1;
    assert_eq!(rows.len(), RECENT_ROWS);
    assert_eq!(rows[0].target, post.target);
    assert_eq!(rows[1].target, picture.target);
    // Then the notes changed lately, newest first, without the ones above.
    assert_eq!(rows[2].title, "会議メモ");
    assert_eq!(rows[3].title, "Learn Rust");
    assert!(rows.iter().filter(|hit| hit.target == post.target).count() == 1);
    // No folder: only the app's part.
    let mut s = sources(Vault::new());
    s.vault = None;
    assert!(find(&s, "", Filter::All).is_empty());
    assert_eq!(titles(&find(&s, "toggle theme", Filter::All), Kind::Command), ["View: Toggle Light or Dark Theme"]);
}

#[test]
fn a_note_kind_comes_from_its_frontmatter_and_its_place() {
    let vault = folder();
    let kind = |path: &str| note_kind(vault.note(&RelPath::new(path).unwrap()).unwrap());
    assert_eq!(kind("clips/2026-12-01 Learn Rust.md"), Kind::Clip);
    assert_eq!(kind("posts/launch.md"), Kind::Post);
    assert_eq!(kind("notes/post-like.md"), Kind::Note);
    assert_eq!(kind("boards/storyboard.md"), Kind::Board);
    assert_eq!(kind("notes/older.md"), Kind::Note);
    assert_eq!(board_of("boards/a/b.md", ".md"), None);
    assert_eq!(board_of("boards/.json", ".json"), None);
    assert_eq!(host("https://user@www.example.com:8080/a?b"), Some("example.com"));
    assert_eq!(unquote("'x'"), "x");
    assert_eq!(unquote("\"x"), "\"x");
}

#[test]
fn folders_the_app_skips_stay_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in [".git/needle.md", ".obsidian/needle.md", "node_modules/pkg/needle.md", ".hidden-needle.md", "keep/needle.md", "keep/needle.png"] {
        write(root, path, "a needle in the text\n");
    }
    let s = sources(app_core::load_vault(root).unwrap());
    let found = find(&s, "needle", Filter::All);
    assert_eq!(titles(&found, Kind::Note), ["needle"]);
    assert_eq!(found.groups.iter().find(|(group, _)| *group == Group::Kind(Kind::Note)).unwrap().1[0].target, Target::Note { path: "keep/needle.md".into(), line: Some(0) });
    assert_eq!(titles(&found, Kind::File), ["needle.png"]);
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A folder of `notes` notes and, beside them, clips, posts with
/// campaigns, boards and pictures, in English and Japanese.
fn sample_folder(root: &Path, notes: usize) {
    let topics = ["launch", "発表", "campaign", "撮影", "budget", "企画", "teaser", "資料"];
    for i in 0..notes {
        let topic = topics[i % topics.len()];
        let other = topics[(i * 3 + 1) % topics.len()];
        write(
            root,
            &format!("notes/{}/note {i} {topic}.md", i % 7),
            &format!("# Note {i} about {topic}\n\nSome words on {topic} and {other}.\n明日の{other}について書く。\n\n- item one\n- item two {i}\n"),
        );
    }
    for i in 0..notes / 4 {
        write(
            root,
            &format!("clips/2026-11-{:02} Page {i}.md", i % 28 + 1),
            &format!("---\ntype: clip\nurl: \"https://example.com/page/{i}\"\ntitle: \"Page {i} on {}\"\nclipped: 2026-11-01T09:00:00+09:00\n---\n\n# Page {i}\n\n> 引用 {i} の文\n\n[Page {i}](https://example.com/page/{i})\n", topics[i % topics.len()]),
        );
    }
    for i in 0..notes / 4 {
        write(
            root,
            &format!("posts/post {i}.md"),
            &format!("---\ntype: post\ntitle: Post {i}\nstatus: draft\ncampaign: Campaign {}\n---\n\n{} の告知 {i}\n", i % 5, topics[i % topics.len()]),
        );
    }
    for name in ["storyboard", "Plan B", "撮影の段取り"] {
        write(root, &format!("boards/{name}.json"), "{\"items\":[]}\n");
        write(root, &format!("boards/{name}.md"), &format!("Scenes for {name}\n"));
    }
    for i in 0..notes / 2 {
        write(root, &format!("media/{}/photo {i}.png", i % 5), "not really a picture");
    }
    for name in ["teaser.mp4", "manual.pdf", "発表 写真.jpg"] {
        write(root, &format!("media/{name}"), "x");
    }
}

/// Times a search over the folder made by `sample_folder`; prints the
/// numbers (`cargo test -p app search_all -- --nocapture` shows them).
fn time_searches(notes: usize) -> Vec<(String, Duration)> {
    let dir = tempfile::tempdir().unwrap();
    sample_folder(dir.path(), notes);
    let started = Instant::now();
    let vault = app_core::load_vault(dir.path()).unwrap();
    let loaded = started.elapsed();
    let files = vault.len() + vault.file_count();
    let s = sources(vault);
    let mut times = vec![(format!("index of {files} files (the app has it already)"), loaded)];
    for typed in ["launch", "発表", "明日 資料", "campaign 3", "photo 4", ">theme", "", "zzzz-nowhere"] {
        let started = Instant::now();
        let found = find(&s, typed, Filter::All);
        let took = started.elapsed();
        times.push((format!("\"{typed}\": {} results", found.len()), took));
    }
    for (what, took) in &times {
        println!("search_all timing, {notes} notes: {what}: {:.2} ms", took.as_secs_f64() * 1000.);
    }
    times
}

#[test]
fn a_few_hundred_files_answer_within_a_blink() {
    let times = time_searches(240);
    // Generous: a debug build on a busy machine; the numbers printed are
    // what to read.
    for (what, took) in &times[1..] {
        assert!(*took < Duration::from_millis(500), "{what}: {took:?}");
    }
}

#[test]
#[ignore = "thousands of files: run by hand for the numbers"]
fn thousands_of_files_answer_within_a_blink() {
    time_searches(4000);
}
