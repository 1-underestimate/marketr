use std::time::{Duration, UNIX_EPOCH};

use super::count::{self, Measure};
use super::*;

/// The platforms as the app lists them: id and heading name.
const PLATFORMS: &[(&str, &str)] = &[
    ("instagram", "Instagram"),
    ("x", "X"),
    ("tiktok", "TikTok"),
    ("threads", "Threads"),
    ("youtube", "YouTube"),
];

const EXAMPLE: &str = "---
type: post
title: Launch teaser
status: draft
date: 2026-12-05
platforms: [x, instagram]
---
The text every platform starts from.

## X
A shorter version for X. #launch

## Instagram
A longer caption for Instagram.
";

fn parse(text: &str) -> PostFile {
    PostFile::parse(text, PLATFORMS).unwrap_or_else(|| panic!("not a post:\n{text}"))
}

fn day(text: &str) -> Day {
    Day::parse(text).unwrap_or_else(|| panic!("not a day: {text}"))
}

/// `text` with the post changed by `edit`, as a save writes it.
fn edited(text: &str, edit: impl FnOnce(&mut Post)) -> String {
    let file = parse(text);
    let mut post = file.post().clone();
    edit(&mut post);
    file.render(&post, PLATFORMS)
}

#[test]
fn the_example_reads_as_written() {
    let post = parse(EXAMPLE).post().clone();
    assert_eq!(post.title, "Launch teaser");
    assert_eq!(post.status, PostStatus::Draft);
    assert_eq!(post.date, Some(day("2026-12-05")));
    assert_eq!(post.platforms, ["x", "instagram"]);
    assert_eq!(post.base, "The text every platform starts from.");
    assert_eq!(post.version("x"), Some("A shorter version for X. #launch"));
    assert_eq!(post.version("Instagram"), Some("A longer caption for Instagram."));
    // A platform without a version of its own posts the base text.
    assert_eq!(post.text_for("tiktok"), "The text every platform starts from.");
    assert_eq!(post.text_for("x"), "A shorter version for X. #launch");
}

#[test]
fn an_unchanged_post_is_written_back_byte_for_byte() {
    let samples = [
        EXAMPLE.to_owned(),
        // Keys this version does not know, comments, block lists, quotes.
        "---\ntype: post\n# a comment\ntitle: \"Quoted: title\"\ntags:\n  - one\n  - two\nstatus: Ready\naliases: [a]\nplatforms:\n  - X\n  - 'tiktok'\ncustom:\n  nested: 1\n---\n\n# A heading in the base text\n\nBase.\n\n\n## x\nfor x\n## Notes\nMy own notes.\n\n## TikTok\ntt\n"
            .to_owned(),
        // No trailing line break, a BOM, an empty body.
        "\u{feff}---\ntype: post\n---".to_owned() + "\n",
        "---\ntype: post\ntitle: t\n---\nlast line without a break".to_owned(),
        "---\ntype: post\n---\n## Threads\n".to_owned(),
        // A fenced heading is text.
        "---\ntype: post\n---\n```\n## X\n```\n## X\nreal\n".to_owned(),
    ];
    for text in samples {
        let file = parse(&text);
        assert_eq!(file.render(file.post(), PLATFORMS), text, "{text}");
    }
}

#[test]
fn crlf_files_are_read_and_written_with_line_feeds() {
    // The writer keeps the file's own line ends (see `TextFile`); the text
    // handed here may still hold them.
    let crlf = EXAMPLE.replace('\n', "\r\n");
    let file = parse(&crlf);
    assert_eq!(file.post(), parse(EXAMPLE).post());
    assert_eq!(file.render(file.post(), PLATFORMS), EXAMPLE);
}

#[test]
fn every_prefix_parses_without_panicking_and_round_trips() {
    let sample = "\u{feff}---\ntype: post\ntitle: \"日本語: タイトル\"\nstatus: ready\ndate: 2026-12-05\nplatforms: [x,\n  instagram]\nextra: [a, \"b\"]\n---\n本文です。#タグ\n\n```md\n## X\n```\n## X\nX向け 👍🏽 https://example.com/a\n\n### Sub\nmore\n# Other\nother\n## Instagram\n## X\nsecond x\n";
    let mut parsed = 0;
    for (end, _) in sample.char_indices().chain([(sample.len(), ' ')]) {
        let prefix = &sample[..end];
        let Some(file) = PostFile::parse(prefix, PLATFORMS) else {
            continue;
        };
        parsed += 1;
        assert_eq!(file.render(file.post(), PLATFORMS), prefix);
        // Every kind of edit writes a file that reads back with it.
        let mut post = file.post().clone();
        post.title = "New: title #1".into();
        post.status = PostStatus::Posted;
        post.date = None;
        post.set_platform("threads", true);
        post.base = "new base".into();
        post.set_version("x", "new x");
        post.remove_version("instagram");
        post.set_version("youtube", "Title line\nmore");
        let written = file.render(&post, PLATFORMS);
        let back = parse(&written);
        assert_eq!(back.post(), &post.normalized(PLATFORMS), "{prefix:?}\n---\n{written}");
    }
    assert!(parsed > 50, "{parsed}");
}

#[test]
fn odd_input_does_not_panic() {
    for text in [
        "",
        "---",
        "---\n",
        "---\ntype: post",
        "---\ntype: post\n---",
        "---\ntype: post\nplatforms: [\n---\n",
        "---\ntype: post\nplatforms: [\"x, ]\n---\n",
        "---\ntype: post\nplatforms:\n-\n- \n  -x\n---\n",
        "---\ntype: post\ntitle: |\n---\n##\n#\n## \n####\n```\n",
        "---\ntype: post\ndate: 2026-12-0５\n---\n",
        "---\r\ntype: post\r\n---\r\n## X\r\n",
        "---\ntype: post\n---\n~~~\n## X\n````\n",
    ] {
        if let Some(file) = PostFile::parse(text, PLATFORMS) {
            let _ = file.render(&Post::default(), PLATFORMS);
            let _ = file.render(file.post(), PLATFORMS);
        }
    }
}

#[test]
fn a_file_that_is_not_a_post_is_not_read() {
    for text in [
        "Just a note.\n",
        "---\ntitle: No type\n---\nbody\n",
        "---\ntype: note\ntitle: x\n---\n",
        "---\ntype: clip\n---\n",
        "---\ntype: post\n",
        "text first\n---\ntype: post\n---\n",
    ] {
        assert!(PostFile::parse(text, PLATFORMS).is_none(), "{text}");
    }
    assert!(PostFile::parse("---\ntype: Post\n---\n", PLATFORMS).is_some());
}

#[test]
fn a_changed_key_is_rewritten_in_its_place() {
    let text = "---\ntype: post\ntitle: Old\ntags: [keep]\nstatus: draft\nmine: |\n  kept as it is\nplatforms:\n  - x\n# comment\n---\nBody\n";
    assert_eq!(
        edited(text, |post| post.title = "New title".into()),
        text.replace("title: Old", "title: New title")
    );
    assert_eq!(
        edited(text, |post| post.status = PostStatus::Ready),
        text.replace("status: draft", "status: ready")
    );
    // A block list becomes an inline one, where it was; the comment after
    // it stays.
    assert_eq!(
        edited(text, |post| post.set_platform("instagram", true)),
        text.replace("platforms:\n  - x\n", "platforms: [x, instagram]\n")
    );
    // A key that was not there goes last.
    assert_eq!(
        edited(text, |post| post.date = Some(day("2026-12-24"))),
        text.replace("# comment\n---", "# comment\ndate: 2026-12-24\n---")
    );
    // A date taken away takes its line.
    let dated = edited(text, |post| post.date = Some(day("2026-12-24")));
    assert_eq!(edited(&dated, |post| post.date = None), text);
    // Titles that plain YAML would misread are quoted.
    for title in ["Launch: day 1", "#1 tip", "\"quoted\"", "true", "2026", "- dash", "a #b", "日本語のタイトル", "x: ", ""] {
        let written = edited(text, |post| post.title = title.into());
        assert_eq!(parse(&written).post().title, title.trim(), "{written}");
    }
}

#[test]
fn a_status_or_date_this_version_can_not_read_is_kept_until_set() {
    let text = "---\ntype: post\nstatus: queued\ndate: someday\n---\nBody\n";
    let post = parse(text).post().clone();
    assert_eq!((post.status, post.date), (PostStatus::Draft, None));
    // Another edit leaves them as they are.
    assert_eq!(edited(text, |post| post.base = "New".into()), text.replace("Body", "New"));
    assert_eq!(
        edited(text, |post| post.date = Some(day("2026-01-02"))),
        text.replace("date: someday", "date: 2026-01-02")
    );
    // A date with a time reads as its day and stays as written.
    let timed = "---\ntype: post\ndate: 2026-12-05T10:30\n---\n";
    assert_eq!(parse(timed).post().date, Some(day("2026-12-05")));
    assert_eq!(
        edited(timed, |post| post.title = "t".into()),
        "---\ntype: post\ndate: 2026-12-05T10:30\ntitle: t\n---\n"
    );
}

#[test]
fn texts_are_replaced_and_the_rest_of_the_body_stays() {
    let text = "---\ntype: post\n---\nBase\n\n## X\nfor x\n\n## Instagram\nfor ig\n\n## Notes\nMine, not a platform.\n";
    assert_eq!(
        edited(text, |post| post.base = "New base\n\nwith two paragraphs".into()),
        text.replace("Base\n", "New base\n\nwith two paragraphs\n")
    );
    assert_eq!(
        edited(text, |post| post.set_version("x", "shorter")),
        text.replace("for x", "shorter")
    );
    // A new version goes after the last one, before other headings.
    assert_eq!(
        edited(text, |post| post.set_version("tiktok", "for tt")),
        text.replace("for ig\n\n", "for ig\n\n## TikTok\nfor tt\n\n")
    );
    // A version taken away goes with its heading.
    assert_eq!(
        edited(text, |post| {
            post.remove_version("x");
        }),
        text.replace("## X\nfor x\n\n", "")
    );
    // The base text emptied: the first heading follows the frontmatter.
    assert_eq!(edited(text, |post| post.base.clear()), text.replace("Base\n\n", ""));
    // Blank lines around a typed text are not written.
    assert_eq!(edited(text, |post| post.base = "\n\nBase\n\n".into()), text);
}

#[test]
fn versions_are_added_to_a_file_without_any() {
    let text = "---\ntype: post\n---\nBase\n";
    assert_eq!(
        edited(text, |post| post.set_version("youtube", "Title\nDescription")),
        "---\ntype: post\n---\nBase\n\n## YouTube\nTitle\nDescription\n"
    );
    let empty = "---\ntype: post\n---\n";
    assert_eq!(
        edited(empty, |post| post.set_version("x", "only x")),
        "---\ntype: post\n---\n## X\nonly x\n"
    );
    // A file that ends without a line break gets one before the heading.
    let bare = "---\ntype: post\n---\nBase";
    assert_eq!(
        edited(bare, |post| post.set_version("x", "x")),
        "---\ntype: post\n---\nBase\n\n## X\nx\n"
    );
}

#[test]
fn platform_headings_are_found_by_name_or_id_ignoring_case() {
    let text = "---\ntype: post\n---\n# Title in the base\nBase\n### X\nstill base\n## instagram\nig\n## TIKTOK ##\ntt\n## X\nx\n## X\nsecond x heading\n## Unknown\nu\n";
    let post = parse(text).post().clone();
    assert_eq!(post.base, "# Title in the base\nBase\n### X\nstill base");
    assert_eq!(post.version("instagram"), Some("ig"));
    assert_eq!(post.version("tiktok"), Some("tt"));
    assert_eq!(post.version("x"), Some("x"));
    assert_eq!(post.versions.len(), 3);
    // The second X heading and the unknown one are the user's own text; a
    // rewritten text gets a blank line before the next heading.
    let changed = edited(text, |post| post.set_version("x", "new x"));
    assert_eq!(changed, text.replace("## X\nx\n## X", "## X\nnew x\n\n## X"));
}

#[test]
fn a_new_post_writes_every_key() {
    let mut post = Post {
        title: "Launch teaser".into(),
        status: PostStatus::Draft,
        date: Some(day("2026-12-05")),
        platforms: vec!["x".into(), "instagram".into()],
        base: "The text every platform starts from.".into(),
        versions: Vec::new(),
        ..Post::default()
    };
    post.set_version("x", "A shorter version for X. #launch");
    post.set_version("instagram", "A longer caption for Instagram.");
    assert_eq!(post.to_markdown(PLATFORMS), EXAMPLE);
    assert_eq!(parse(EXAMPLE).post(), &post);

    let empty = Post::default();
    assert_eq!(
        empty.to_markdown(PLATFORMS),
        "---\ntype: post\ntitle: \"\"\nstatus: draft\nplatforms: []\n---\n"
    );
    assert_eq!(parse(&empty.to_markdown(PLATFORMS)).post(), &empty);
}

#[test]
fn days_are_read_strictly() {
    assert_eq!(day("2024-02-29").to_string(), "2024-02-29");
    assert_eq!(day(" 2026-12-05 ").to_string(), "2026-12-05");
    for bad in [
        "2026-02-29",
        "1900-02-29",
        "2026-13-01",
        "2026-00-10",
        "2026-04-31",
        "0000-01-01",
        "2026-1-5",
        "2026/12/05",
        "2026-12-05T10:00",
        "２０２６-12-05",
        "20261205",
        "",
        "someday",
    ] {
        assert_eq!(Day::parse(bad), None, "{bad}");
    }
    // 2026-12-03 is a Thursday; 2026-11-30 a Monday.
    assert_eq!(day("2026-12-03").weekday(), 3);
    assert_eq!(day("2026-11-30").weekday(), 0);
    assert_eq!(day("0001-01-01").weekday(), 0);
    assert_eq!(day("2026-12-31").add_days(1), Some(day("2027-01-01")));
    assert_eq!(day("2024-03-01").add_days(-1), Some(day("2024-02-29")));
    assert_eq!(day("9999-12-31").add_days(1), None);
    assert_eq!(day("0001-01-01").add_days(-1), None);
    assert!(day("2026-12-05") < day("2026-12-10"));
}

#[test]
fn a_month_is_shown_in_whole_weeks_from_monday() {
    let december = Month::of(day("2026-12-17"));
    assert_eq!((december.year(), december.number(), december.name()), (2026, 12, "December"));
    let weeks = december.weeks();
    assert_eq!(weeks.len(), 5);
    assert_eq!(weeks[0][0], Some(day("2026-11-30")));
    assert_eq!(weeks[0][1], Some(day("2026-12-01")));
    assert_eq!(weeks[4][6], Some(day("2027-01-03")));
    // February 2021 starts on a Monday and fills four weeks exactly.
    let february = Month::new(2021, 2).unwrap();
    assert_eq!(february.weeks().len(), 4);
    assert_eq!(february.weeks()[3][6], Some(day("2021-02-28")));
    // A month that starts on a Sunday and has 31 days takes six.
    assert_eq!(Month::new(2026, 3).unwrap().weeks().len(), 6);
    assert_eq!(december.next(), Month::new(2027, 1).unwrap());
    assert_eq!(Month::new(2027, 1).unwrap().previous(), december);
    assert!(december.contains(day("2026-12-31")) && !december.contains(day("2027-01-01")));
    // The ends of the calendar.
    let last = Month::new(9999, 12).unwrap();
    assert_eq!(last.next(), last);
    assert_eq!(last.weeks().last().unwrap()[6], None);
    let first = Month::new(1, 1).unwrap();
    assert_eq!(first.previous(), first);
    assert_eq!(Month::new(2026, 13), None);
}

#[test]
fn x_counts_with_its_weights() {
    let x = |text: &str| count::x_length(text);
    assert_eq!(x(""), 0);
    assert_eq!(x("Hello, world!"), 13);
    // Kana, kanji and full-width punctuation count 2.
    assert_eq!(x("こんにちは"), 10);
    assert_eq!(x("日本語のテキスト。"), 18);
    // An emoji counts 2, also one built of several code points.
    for emoji in ["😀", "👍🏽", "👨\u{200D}👩\u{200D}👧", "🇯🇵", "❤\u{FE0F}", "1\u{FE0F}\u{20E3}"] {
        assert_eq!(x(emoji), 2, "{emoji:?}");
    }
    // A link counts 23 whatever its length; punctuation after it does not
    // belong to it, a bracket it opened does.
    assert_eq!(x("Read https://example.com/a/very/long/path?with=query"), 5 + 23);
    assert_eq!(x("詳細はhttps://example.com/です"), 6 + 23 + 4);
    assert_eq!(x("Go to www.example.com."), 6 + 23 + 1);
    assert_eq!(x("(see https://en.wikipedia.org/wiki/Rust_(language))"), 1 + 4 + 23 + 1);
    assert_eq!(x("https://"), 8);
    assert_eq!(x("nothttps://example.com"), 22);
    // The limit.
    let at = |text: String| count::count("x", &text);
    assert!(!at("a".repeat(280)).is_over());
    assert!(at("a".repeat(281)).is_over());
    assert!(!at("あ".repeat(140)).is_over());
    assert_eq!(
        at("あ".repeat(141)).measures,
        [Measure {
            label: "",
            used: 282,
            max: 280
        }]
    );
}

#[test]
fn other_platforms_count_characters_as_read() {
    assert_eq!(count::characters("こんにちは"), 5);
    assert_eq!(count::characters("👨\u{200D}👩\u{200D}👧👍🏽🇯🇵"), 3);
    // `が` typed as `か` and a mark.
    assert_eq!(count::characters("か\u{3099}"), 1);
    assert_eq!(count::characters("a\nb"), 3);
    let threads = count::count("threads", &"字".repeat(501));
    assert_eq!((threads.measures[0].used, threads.measures[0].max), (501, 500));
    assert!(threads.is_over());
    let tiktok = count::count("TikTok", "短い");
    assert_eq!((tiktok.measures[0].used, tiktok.measures[0].max), (2, 2_200));
    // YouTube: the first line is the title, the rest the description.
    let youtube = count::count("youtube", "My video title\n\nDescription here #tag");
    assert_eq!(
        youtube.measures,
        [
            Measure {
                label: "Title",
                used: 14,
                max: 100
            },
            Measure {
                label: "Description",
                used: 21,
                max: 5_000
            },
        ]
    );
    assert!(!youtube.is_over());
    assert!(count::count("youtube", &"t".repeat(101)).is_over());
    // A platform this version does not know: no limits, still hashtags.
    let other = count::count("mastodon", "#one two");
    assert!(other.measures.is_empty() && !other.is_over());
    assert_eq!(other.hashtags, 1);
}

#[test]
fn hashtags_are_counted_as_platforms_see_them() {
    let text = "#launch #新商品 #2026 a#b https://x.com/#frag ＃全角 #_x #ラーメン・つけ麺 &#39; # ## heading";
    assert_eq!(count::hashtags(text), 5);
    assert_eq!(count::hashtags(""), 0);
    assert_eq!(count::hashtags("#a#b"), 1);
    let tags = |n: usize| (0..n).map(|i| format!("#tag{i}")).collect::<Vec<_>>().join(" ");
    let instagram = count::count("instagram", &tags(30));
    assert_eq!((instagram.hashtags, instagram.max_hashtags), (30, Some(30)));
    assert!(!instagram.is_over());
    assert!(count::count("instagram", &tags(31)).hashtags_over());
    // X has no limit of its own on hashtags.
    assert!(!count::count("x", &tags(31)).hashtags_over());
}

#[test]
fn counting_never_panics() {
    let sample = "＃日本 #tag https://例え.jp/パス www.( http://) 👨\u{200D}👩 e\u{301} \u{FE0F}\u{20E3}#\r\n(https://a.b/c_(d)))";
    for (end, _) in sample.char_indices().chain([(sample.len(), ' ')]) {
        for start in sample.char_indices().map(|(i, _)| i).filter(|&i| i <= end) {
            let text = &sample[start..end];
            for platform in ["x", "instagram", "youtube", "unknown"] {
                let _ = count::count(platform, text);
            }
        }
    }
}

#[test]
fn file_names_come_from_the_title() {
    let named = |title: &str| {
        Post {
            title: title.into(),
            ..Post::default()
        }
        .file_name()
    };
    assert_eq!(named("Launch teaser"), "Launch teaser.md");
    assert_eq!(named("a/b:c?*<>|\"d"), "abcd.md");
    assert_eq!(named("#1 [tip] ^x"), "1 tip x.md");
    assert_eq!(named("  .hidden.  "), "hidden.md");
    assert_eq!(named("新商品の発表"), "新商品の発表.md");
    assert_eq!(named(""), "Untitled post.md");
    assert_eq!(named("???"), "Untitled post.md");
    assert_eq!(named("CON"), "Untitled post.md");
    assert_eq!(named(&"long ".repeat(40)).chars().count(), 79 + ".md".len());
}

fn workspace() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    (dir, workspace)
}

#[test]
fn new_posts_never_overwrite_a_file() {
    let (dir, ws) = workspace();
    let post = Post {
        title: "Launch teaser".into(),
        base: "Base".into(),
        ..Post::default()
    };
    let first = ws.create_post(&post, PLATFORMS).unwrap();
    assert_eq!(first.as_str(), "posts/Launch teaser.md");
    let second = ws.create_post(&post, PLATFORMS).unwrap();
    assert_eq!(second.as_str(), "posts/Launch teaser 2.md");
    let text = fs::read_to_string(dir.path().join("posts/Launch teaser 2.md")).unwrap();
    assert_eq!(parse(&text).post(), &post);

    fs::write(dir.path().join("posts/Taken.md"), "mine\n").unwrap();
    let taken = Post {
        title: "Taken".into(),
        ..Post::default()
    };
    assert_eq!(ws.create_post(&taken, PLATFORMS).unwrap().as_str(), "posts/Taken 2.md");
    assert_eq!(fs::read_to_string(dir.path().join("posts/Taken.md")).unwrap(), "mine\n");
    assert_eq!(
        ws.create_post(&Post::default(), PLATFORMS).unwrap().as_str(),
        "posts/Untitled post.md"
    );
}

#[test]
fn the_folder_lists_its_posts_newest_first() {
    let (dir, ws) = workspace();
    assert_eq!(ws.list_posts(PLATFORMS).unwrap(), []);
    let posts = dir.path().join("posts");
    fs::create_dir_all(posts.join("2026/december")).unwrap();
    fs::create_dir_all(posts.join(".hidden")).unwrap();
    let write = |rel: &str, text: &str, secs: u64| {
        let path = posts.join(rel);
        fs::write(&path, text).unwrap();
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
    };
    let post = |title: &str, date: &str| {
        format!("---\ntype: post\ntitle: {title}\ndate: {date}\n---\nText of {title}\n")
    };
    write("old.md", &post("Old", "2026-12-05"), 1_000);
    write("new.md", &post("New", "2026-12-05"), 3_000);
    write("2026/december/nested.md", &post("Nested", "2026-12-12"), 2_000);
    write("undated.md", "---\ntype: post\ntitle: Undated\n---\n", 500);
    write("outside.md", &post("Outside", "2026-11-30"), 400);
    write("note.md", "---\ntype: note\n---\nnot a post\n", 9_000);
    write("plain.md", "no frontmatter\n", 9_000);
    write("text.txt", &post("Txt", "2026-12-05"), 9_000);
    write(".hidden/secret.md", &post("Hidden", "2026-12-05"), 9_000);
    fs::write(posts.join("sjis.md"), [0x93, 0xFA, 0x96, 0x7B]).unwrap();

    let entries = ws.list_posts(PLATFORMS).unwrap();
    let titles: Vec<&str> = entries.iter().map(|entry| entry.post.title.as_str()).collect();
    assert_eq!(titles, ["New", "Nested", "Old", "Undated", "Outside"]);
    assert_eq!(entries[1].path.as_str(), "posts/2026/december/nested.md");
    assert_eq!(entries[0].modified, Some(UNIX_EPOCH + Duration::from_secs(3_000)));

    let december = month_by_day(&entries, Month::of(day("2026-12-01")));
    let shown: Vec<(String, Vec<&str>)> = december
        .iter()
        .map(|(day, posts)| (day.to_string(), posts.iter().map(|entry| entry.post.title.as_str()).collect()))
        .collect();
    assert_eq!(
        shown,
        [
            ("2026-12-05".to_owned(), vec!["New", "Old"]),
            ("2026-12-12".to_owned(), vec!["Nested"]),
        ]
    );
    // The grid shows the days around the month too.
    let grid = by_day(&entries, day("2026-11-30"), day("2027-01-03"));
    assert_eq!(grid.len(), 3);
    let undated: Vec<&str> = undated(&entries).iter().map(|entry| entry.post.title.as_str()).collect();
    assert_eq!(undated, ["Undated"]);
}

#[test]
fn moving_a_post_to_another_day_rewrites_its_date_only() {
    let (dir, ws) = workspace();
    fs::create_dir(dir.path().join("posts")).unwrap();
    let path = dir.path().join("posts/a.md");
    let crlf = EXAMPLE.replace('\n', "\r\n");
    fs::write(&path, &crlf).unwrap();
    let rel = RelPath::new("posts/a.md").unwrap();
    let post = ws.set_post_date(&rel, Some(day("2026-12-24")), PLATFORMS).unwrap();
    assert_eq!(post.date, Some(day("2026-12-24")));
    // The file keeps its line ends; only the date line changed.
    assert_eq!(fs::read_to_string(&path).unwrap(), crlf.replace("2026-12-05", "2026-12-24"));
    ws.set_post_date(&rel, None, PLATFORMS).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("date:"));

    // A file that is not a post is refused and left as it is.
    fs::write(dir.path().join("posts/note.md"), "just a note\n").unwrap();
    let note = RelPath::new("posts/note.md").unwrap();
    assert!(ws.set_post_date(&note, Some(day("2026-12-24")), PLATFORMS).is_err());
    assert_eq!(fs::read_to_string(dir.path().join("posts/note.md")).unwrap(), "just a note\n");
}

#[test]
fn a_post_holds_its_platforms_and_versions() {
    let mut post = Post::default();
    post.set_platform("x", true);
    post.set_platform("X", true);
    post.set_platform("instagram", true);
    assert_eq!(post.platforms, ["x", "instagram"]);
    post.set_platform("X", false);
    assert_eq!(post.platforms, ["instagram"]);
    assert!(!post.has_content());
    post.base = "base".into();
    assert!(post.has_content());
    post.set_version("x", "x text");
    post.set_version("X", "changed");
    assert_eq!(post.versions.len(), 1);
    assert_eq!(post.text_for("x"), "changed");
    assert_eq!(post.remove_version("x"), Some("changed".into()));
    assert_eq!(post.text_for("x"), "base");
    assert!(post.contains("BAS") && post.contains("") && !post.contains("nope"));
}
