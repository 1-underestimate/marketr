use super::*;
use crate::clips::CUT_LINE;

/// 2026-11-29T07:12:00Z.
fn at() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_795_936_320)
}

/// Tokyo, +09:00.
const OFFSET: i32 = 540;

fn post(json: &str) -> PostClip {
    PostClip::from_page(json, at(), OFFSET).unwrap_or_else(|e| panic!("refused ({e}):\n{json}"))
}

/// The smallest post the page can send.
fn minimal() -> serde_json::Value {
    serde_json::json!({ "site": "x", "url": "https://x.com/alice_ex/status/1795936320123456789" })
}

fn with(mut base: serde_json::Value, key: &str, value: serde_json::Value) -> String {
    base[key] = value;
    base.to_string()
}

const FULL: &str = r#"{"v":1,"site":"x","n":3,
 "url":"https://x.com/alice_ex/status/1795936320123456789",
 "name":"Alice Example","handle":"alice_ex",
 "text":"First line of the post\nsecond line https://example.com/real?utm_source=x.\n\nafter a blank",
 "cut":true,
 "time":"2026-11-29T06:00:30.000Z",
 "images":["https://pbs.twimg.com/media/AAA?format=jpg&name=small","https://pbs.twimg.com/media/BBB?format=png&name=small"],
 "video":true,
 "quote":{"url":"https://twitter.com/carol/status/42","name":"Carol","handle":"carol","text":"Quoted line\nsecond","cut":false},
 "repost":{"name":"Bob","handle":"bob"},
 "counts":{"replies":12,"reposts":1,"likes":3456,"views":1234567,"bookmarks":0},
 "unknown":{"kept":"out"}}"#;

#[test]
fn a_post_becomes_a_clip_note() {
    let note = post(FULL);
    assert_eq!(note.status, "1795936320123456789");
    assert_eq!(note.handle_label(), "@alice_ex");
    assert_eq!(note.file_name(), "2026-11-29 Alice Example (@alice_ex) First line of the post.md");
    let expected = "\
---
type: clip
url: \"https://x.com/alice_ex/status/1795936320123456789\"
title: \"Alice Example (@alice_ex): First line of the post\"
clipped: 2026-11-29T16:12:00+09:00
author: \"Alice Example (@alice_ex)\"
posted: 2026-11-29T15:00:30+09:00
score: 0.08
---

# Alice Example (@alice_ex): First line of the post

> First line of the post
> second line https://example.com/real.
>
> after a blank
> [The timeline showed only this much of the post.]

Reposted by Bob (@bob).

Quoting:

> > Carol (@carol)
> > Quoted line
> > second
> > [The quoted post](https://x.com/carol/status/42)

Pictures:

- [Picture 1](https://pbs.twimg.com/media/AAA?format=jpg&name=small)
- [Picture 2](https://pbs.twimg.com/media/BBB?format=png&name=small)

The post has a video. The video itself was not saved.

Counts when clipped: 12 replies, 1 repost, 3,456 likes, 0 bookmarks, 1,234,567 views. Engagement score: 0.08.

[Alice Example (@alice_ex): First line of the post](https://x.com/alice_ex/status/1795936320123456789)
";
    assert_eq!(note.to_markdown(), expected);
}

#[test]
fn a_post_note_reads_back_as_a_clip_with_its_keys() {
    let note = post(FULL);
    let md = note.to_markdown();
    // The clip part: address, title, the text as the quote, cut, time.
    let clip = Clip::from_markdown(&md).expect("a clip");
    assert_eq!(clip, note.page);
    assert!(clip.truncated);
    assert_eq!(clip.selection, "First line of the post\nsecond line https://example.com/real.\n\nafter a blank");
    // The two keys of a post.
    let (author, posted) = PostClip::note_keys(&md).expect("a post's note");
    assert_eq!(author, "Alice Example (@alice_ex)");
    assert_eq!(posted, Some((note.posted.unwrap(), OFFSET)));
    assert_eq!(note.posted, Some(UNIX_EPOCH + Duration::from_secs(1_795_936_320 - 4_290)));
    assert_eq!(PostClip::status_of_note(&md).as_deref(), Some("1795936320123456789"));
    // Writing the same post again gives the same bytes.
    assert_eq!(post(FULL).to_markdown(), md);
}

#[test]
fn the_smallest_post_is_a_heading_and_a_link() {
    let note = post(&minimal().to_string());
    assert_eq!(note.page.title, "@alice_ex");
    assert_eq!(note.page.selection, "");
    assert!(!note.page.truncated);
    // No time from the page: the post's number holds it (2024-05-29T21:52:40.257Z).
    assert_eq!(note.posted, Some(UNIX_EPOCH + Duration::from_secs(1_717_019_560)));
    assert_eq!(
        note.to_markdown(),
        "---\ntype: clip\nurl: \"https://x.com/alice_ex/status/1795936320123456789\"\ntitle: \"@alice_ex\"\n\
         clipped: 2026-11-29T16:12:00+09:00\nauthor: \"@alice_ex\"\nposted: 2024-05-30T06:52:40+09:00\n---\n\n\
         # @alice_ex\n\n[@alice_ex](https://x.com/alice_ex/status/1795936320123456789)\n"
    );
    let clip = Clip::from_markdown(&note.to_markdown()).unwrap();
    assert_eq!(clip, note.page);
    let keys = PostClip::note_keys(&note.to_markdown()).unwrap();
    assert_eq!(keys, ("@alice_ex".to_owned(), Some((UNIX_EPOCH + Duration::from_secs(1_717_019_560), OFFSET))));
    // A number from before 2010 holds no time: no `posted`.
    let old = post(&with(minimal(), "url", serde_json::json!("https://x.com/jack/status/20")));
    assert_eq!(old.posted, None);
    assert!(!old.to_markdown().contains("posted:"));
    assert_eq!(snowflake_time("29700859246"), None);
    assert_eq!(snowflake_time("99999999999999999999"), None);
    assert_eq!(snowflake_time("29700859247"), Some(UNIX_EPOCH + Duration::from_secs(1_288_834_981)));
}

#[test]
fn an_older_clip_reads_as_before_and_is_not_a_post() {
    let old = "---\ntype: clip\nurl: \"https://x.com/alice/status/1\"\ntitle: \"A page\"\n\
               clipped: 2026-11-29T07:12:00Z\n---\n\n# A page\n\n> chosen\n> [The selection was cut here.]\n\n\
               [A page](https://x.com/alice/status/1)\n";
    let clip = Clip::from_markdown(old).unwrap();
    assert_eq!((clip.title.as_str(), clip.selection.as_str(), clip.truncated), ("A page", "chosen", true));
    // Written again, it is the same text: nothing of the post's was added.
    assert_eq!(clip.to_markdown(), old);
    assert_eq!(CUT_LINE, "[The selection was cut here.]");
    // A page clip of a post's address is not a clip of the post.
    assert_eq!(PostClip::note_keys(old), None);
    assert_eq!(PostClip::status_of_note(old), None);
    assert_eq!(PostClip::note_score(old), None);
    // Keys this version does not know are read past.
    let unknown = old.replace("clipped:", "mood: \"calm\"\nclipped:");
    assert_eq!(Clip::from_markdown(&unknown), Some(clip));
}

#[test]
fn the_page_must_give_the_address_of_a_post_on_x() {
    for url in [
        "https://x.com/alice/status/1",
        "https://twitter.com/alice/status/123",
        "https://www.x.com/a_b/status/1",
        "https://mobile.twitter.com/A1/status/1",
        "HTTPS://X.COM/alice/status/1",
        "https://x.com/abcdefghijklmno/status/12345678901234567890",
    ] {
        assert!(x_post(url).is_some(), "{url}");
        let json = with(minimal(), "url", serde_json::json!(url));
        let note = post(&json);
        assert!(note.page.url.starts_with("https://x.com/"), "{}", note.page.url);
    }
    for url in [
        "",
        "http://x.com/alice/status/1",
        "https://x.com.example.com/alice/status/1",
        "https://evilx.com/alice/status/1",
        "https://example.com/alice/status/1",
        "https://user@x.com/alice/status/1",
        "https://x.com:443/alice/status/1",
        "https://x.com/alice/status/1?s=20",
        "https://x.com/alice/status/1#top",
        "https://x.com/alice/status/1/",
        "https://x.com/alice/status/1/photo/1",
        "https://x.com/alice/status/",
        "https://x.com/alice/status/12a",
        "https://x.com/alice/statuses/1",
        "https://x.com/i/web/status/1",
        "https://x.com/al ice/status/1",
        "https://x.com/alice-b/status/1",
        "https://x.com/abcdefghijklmnop/status/1",
        "https://x.com/alice/status/123456789012345678901",
        "https://x.com/%61lice/status/1",
        "https://x.com/alice/status/\u{0661}",
        "https://x.com/alice/status/1\n",
        "javascript:alert(1)//x.com/alice/status/1",
        "file:///x.com/alice/status/1",
    ] {
        assert_eq!(x_post(url), None, "{url:?}");
        let json = with(minimal(), "url", serde_json::json!(url));
        assert_eq!(PostClip::from_page(&json, at(), 0), Err(PostClipError::NotAPost), "{url:?}");
    }
    // No address, or one of the wrong type.
    for value in [serde_json::Value::Null, serde_json::json!(5), serde_json::json!(["https://x.com/a/status/1"])] {
        let json = with(minimal(), "url", value);
        assert_eq!(PostClip::from_page(&json, at(), 0), Err(PostClipError::NotAPost));
    }
}

#[test]
fn what_is_not_a_post_of_x_is_refused() {
    for json in ["", "not json", "[]", "null", "\"text\"", "{\"site\":\"x\",\"url\":"] {
        assert_eq!(PostClip::from_page(json, at(), 0), Err(PostClipError::Unreadable), "{json}");
    }
    for site in [serde_json::json!("threads"), serde_json::json!(null), serde_json::json!(1)] {
        let json = with(minimal(), "site", site);
        assert_eq!(PostClip::from_page(&json, at(), 0), Err(PostClipError::OtherSite));
    }
    let huge = with(minimal(), "text", serde_json::json!("x".repeat(MAX_POST_PAGE_BYTES)));
    assert_eq!(PostClip::from_page(&huge, at(), 0), Err(PostClipError::TooBig));
    // Every refusal says why in a sentence.
    for error in [PostClipError::TooBig, PostClipError::Unreadable, PostClipError::OtherSite, PostClipError::NotAPost] {
        let said = error.to_string();
        assert!(said.ends_with('.') && said.chars().next().unwrap().is_uppercase(), "{said}");
    }
}

#[test]
fn every_field_has_a_limit() {
    // A long name is cut; line breaks and control characters in it go.
    let json = with(minimal(), "name", serde_json::json!(format!("A\nB\u{7}\u{202e}{}", "n".repeat(500))));
    let note = post(&json);
    assert_eq!(note.author.name.chars().count(), MAX_NAME_CHARS);
    assert!(note.author.name.starts_with("A B") && !note.author.name.contains('\u{202e}'));
    // A long text is cut and the note says so.
    let json = with(minimal(), "text", serde_json::json!("あ".repeat(MAX_POST_TEXT_CHARS + 5)));
    let note = post(&json);
    assert_eq!(note.page.selection.chars().count(), MAX_POST_TEXT_CHARS);
    assert!(note.page.truncated);
    assert!(note.to_markdown().contains(&format!("\n> {POST_CUT_LINE}\n")));
    // Pictures: https only, cleaned, at most eight, each once.
    let mut images: Vec<String> = vec![
        "http://pbs.twimg.com/media/plain".into(),
        "javascript:alert(1)".into(),
        "data:image/png;base64,AAAA".into(),
        format!("https://pbs.twimg.com/media/{}", "l".repeat(MAX_URL_CHARS)),
        "https://pbs.twimg.com/media/A?name=small&token=secret".into(),
        "https://pbs.twimg.com/media/A?name=small".into(),
        "https://pbs.twimg.com/media/with space".into(),
    ];
    images.extend((0..20).map(|i| format!("https://pbs.twimg.com/media/{i}")));
    let json = with(minimal(), "images", serde_json::json!(images));
    let note = post(&json);
    assert_eq!(note.pictures.len(), MAX_PICTURES);
    assert_eq!(note.pictures[0], "https://pbs.twimg.com/media/A?name=small");
    assert_eq!(note.pictures[1], "https://pbs.twimg.com/media/0");
    assert!(note.pictures.iter().all(|url| url.starts_with("https://pbs.twimg.com/media/")));
    // Something that is not a list of strings is no pictures.
    for value in [serde_json::json!("https://a.example/x"), serde_json::json!([1, null, {}])] {
        assert!(post(&with(minimal(), "images", value)).pictures.is_empty());
    }
    // Counts: whole and not negative, not absurd; the others are left out.
    let counts = serde_json::json!({"replies": -1, "reposts": 1.5, "likes": "12", "views": MAX_COUNT + 1, "bookmarks": 7});
    let note = post(&with(minimal(), "counts", counts));
    assert_eq!(note.counts, PostCounts { bookmarks: Some(7), ..PostCounts::default() });
    assert!(note.to_markdown().contains("\nCounts when clipped: 7 bookmarks.\n"));
    // A time the page wrote some other way is no time: the post's number
    // gives it.
    let from_number = snowflake_time("1795936320123456789");
    for time in ["yesterday", "2026-11-29", "2026-11-29T06:00:30.Z", "2026-11-29T06:00:30.0000000000Z", "2026-02-30T00:00:00Z"] {
        assert_eq!(post(&with(minimal(), "time", serde_json::json!(time))).posted, from_number, "{time}");
    }
    for (time, secs) in [("2026-11-29T06:00:30Z", 0), ("2026-11-29T06:00:30.5Z", 0), ("2026-11-29T15:00:30+09:00", 0)] {
        let posted = post(&with(minimal(), "time", serde_json::json!(time))).posted;
        assert_eq!(posted, Some(UNIX_EPOCH + Duration::from_secs(1_795_932_030 + secs)), "{time}");
    }
}

#[test]
fn the_page_text_stays_text() {
    let text = "![img](https://e.example/x.png) <script>alert(1)</script>\n[[Secret note]] #tag | a | b |\n> not a quote\n\u{202e}reversed\u{7}";
    let json = with(minimal(), "text", serde_json::json!(text));
    let json = with(serde_json::from_str(&json).unwrap(), "name", serde_json::json!("<b>[Eve]</b> #x"));
    let md = post(&json).to_markdown();
    assert!(md.contains("\n> !\\[img\\](https://e.example/x.png) \\<script>alert(1)\\</script>\n"), "{md}");
    assert!(md.contains("\n> \\[\\[Secret note\\]\\] \\#tag \\| a \\| b \\|\n"), "{md}");
    assert!(md.contains("\n> > not a quote\n"), "{md}");
    assert!(!md.contains('\u{202e}') && !md.contains('\u{7}'));
    // The name in the heading and the link is escaped as titles are.
    assert!(md.contains("\n# \\<b>\\[Eve\\]\\</b> \\#x (@alice_ex): !\\[img\\](https://e.example/x.png) \\<script>alert(1)\\</script>\n"), "{md}");
    // The note still reads back as one clip of this address.
    let clip = Clip::from_markdown(&md).unwrap();
    assert_eq!(clip.url, "https://x.com/alice_ex/status/1795936320123456789");
    assert!(clip.selection.starts_with("![img]"));
}

#[test]
fn addresses_in_the_text_are_cleaned() {
    for (text, cleaned) in [
        ("see https://e.example/a?utm_source=x&q=1 now", "see https://e.example/a?q=1 now"),
        ("(https://e.example/a?token=s)", "(https://e.example/a)"),
        ("HTTPS://E.EXAMPLE/?fbclid=1。次", "HTTPS://E.EXAMPLE/。次"),
        ("http and https: words, httpx://no", "http and https: words, httpx://no"),
        ("https://u:p@e.example/x", "https://e.example/x"),
    ] {
        let note = post(&with(minimal(), "text", serde_json::json!(text)));
        assert_eq!(note.page.selection, cleaned, "{text}");
    }
    // Many addresses take no longer than a few.
    let many = "https://e.example/?utm_a=1 ".repeat(1_000);
    let note = post(&with(minimal(), "text", serde_json::json!(many)));
    assert_eq!(note.page.selection.matches("https://e.example/").count(), 1_000);
    assert!(!note.page.selection.contains("utm_"));
}

#[test]
fn a_quote_and_a_repost_are_taken_when_they_have_the_right_shape() {
    // A quoted post without an address keeps its text; one with a bad
    // address loses the address only.
    let quote = serde_json::json!({"url": "https://example.com/x", "name": "Q", "handle": "@q_1", "text": "  \nquoted\n"});
    let note = post(&with(minimal(), "quote", quote));
    let q = note.quote.clone().unwrap();
    assert_eq!((q.url, q.author.label(), q.text.as_str(), q.cut), (None, "Q (@q_1)".to_owned(), "quoted", false));
    assert!(note.to_markdown().contains("Quoting:\n\n> > Q (@q_1)\n> > quoted\n\n"));
    // The handle comes from the quoted post's address when there is one.
    let quote = serde_json::json!({"url": "https://x.com/real/status/9", "handle": "fake", "text": "", "cut": true});
    let q = post(&with(minimal(), "quote", quote)).quote.unwrap();
    assert_eq!((q.url.as_deref(), q.author.handle.as_str(), q.cut), (Some("https://x.com/real/status/9"), "real", true));
    // Nothing to show: no quote.
    for quote in [serde_json::json!({"name": "Q"}), serde_json::json!("text"), serde_json::json!({"text": " \n "})] {
        assert_eq!(post(&with(minimal(), "quote", quote)).quote, None);
    }
    // A reposter with a bad handle keeps the name.
    let repost = serde_json::json!({"name": "Bob\nB", "handle": "b o b"});
    let note = post(&with(minimal(), "repost", repost));
    assert_eq!(note.reposted_by, Some(PostAuthor { name: "Bob B".into(), handle: String::new() }));
    assert!(note.to_markdown().contains("\nReposted by Bob B.\n"));
    for repost in [serde_json::json!({}), serde_json::json!({"name": " "}), serde_json::json!(true)] {
        assert_eq!(post(&with(minimal(), "repost", repost)).reposted_by, None);
    }
}

#[test]
fn a_post_is_saved_once() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let note = post(FULL);
    let SavedPost::New(first) = ws.save_post_clip(&note).unwrap() else {
        panic!("not saved");
    };
    assert_eq!(first.as_str(), "clips/2026-11-29 Alice Example (@alice_ex) First line of the post.md");
    let text = std::fs::read_to_string(dir.path().join(first.as_str())).unwrap();
    assert_eq!(text, note.to_markdown());
    // Again, also clipped later with other counts: the note is named,
    // nothing is written.
    let later = PostClip::from_page(&FULL.replace("\"likes\":3456", "\"likes\":9999"), at() + Duration::from_secs(60), OFFSET).unwrap();
    assert_eq!(ws.save_post_clip(&later).unwrap(), SavedPost::Already(first.clone()));
    // The same post at twitter.com is the same post.
    let other_host = FULL.replace("https://x.com/alice_ex/status/", "https://twitter.com/alice_ex/status/");
    assert_eq!(ws.save_post_clip(&post(&other_host)).unwrap(), SavedPost::Already(first.clone()));
    assert_eq!(std::fs::read_dir(dir.path().join("clips")).unwrap().count(), 1);
    assert_eq!(std::fs::read_to_string(dir.path().join(first.as_str())).unwrap(), text);
    // Another post of the same author on the same day: a second file.
    let another = FULL.replace("1795936320123456789", "1795936320123456790");
    let SavedPost::New(second) = ws.save_post_clip(&post(&another)).unwrap() else {
        panic!("not saved");
    };
    assert_eq!(second.as_str(), "clips/2026-11-29 Alice Example (@alice_ex) First line of the post copy.md");
    // A page clip of the post's address is not the post: the post is saved.
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    let page = Clip::new("https://x.com/alice_ex/status/1795936320123456789", "Alice on X", "", at(), 0);
    ws.save_clip(&page).unwrap();
    assert!(matches!(ws.save_post_clip(&note).unwrap(), SavedPost::New(_)));
}

#[test]
fn looking_for_a_post_passes_over_what_is_not_a_clip() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    // No clips folder: nothing found, and nothing made.
    assert_eq!(ws.find_post_clip("1").unwrap(), None);
    assert!(!dir.path().join("clips").exists());
    let note = post(&minimal().to_string());
    let clips = dir.path().join("clips");
    std::fs::create_dir(&clips).unwrap();
    // Hidden, in a folder below, not Markdown, or too big: not looked at.
    std::fs::write(clips.join(".hidden.md"), note.to_markdown()).unwrap();
    std::fs::write(clips.join("note.txt"), note.to_markdown()).unwrap();
    std::fs::create_dir(clips.join("below")).unwrap();
    std::fs::write(clips.join("below").join("x.md"), note.to_markdown()).unwrap();
    let big = format!("{}{}", note.to_markdown(), "x".repeat(MAX_NOTE_BYTES as usize));
    std::fs::write(clips.join("big.md"), big).unwrap();
    std::fs::write(clips.join("broken.md"), [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(ws.find_post_clip(&note.status).unwrap(), None);
    // A file named `clips`: no clips, and saving says why.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("clips"), "x").unwrap();
    let ws = Workspace::open(dir.path()).unwrap();
    assert_eq!(ws.find_post_clip("1").unwrap(), None);
    assert!(ws.save_post_clip(&note).is_err());
}

#[test]
fn the_title_names_the_author_and_starts_the_text() {
    let long = "word ".repeat(40);
    let note = post(&with(serde_json::from_str(&with(minimal(), "text", serde_json::json!(long))).unwrap(), "name", serde_json::json!("Al")));
    assert!(note.page.title.starts_with("Al (@alice_ex): word word"));
    assert!(note.page.title.ends_with("word\u{2026}"), "{}", note.page.title);
    assert!(note.page.title.chars().count() <= "Al (@alice_ex): ".len() + TITLE_TEXT_CHARS + 1);
    // Blank first lines are passed over.
    let note = post(&with(minimal(), "text", serde_json::json!("\n \nsecond")));
    assert_eq!(note.page.title, "@alice_ex: second");
    assert_eq!(PostAuthor { name: "N".into(), handle: String::new() }.label(), "N");
}

#[test]
fn a_post_keeps_its_engagement_score() {
    // FULL says no length for the score: its text's is taken.
    let note = post(FULL);
    let md = note.to_markdown();
    assert_eq!(note.score.map(|s| s.to_string()).as_deref(), Some("0.08"));
    assert_eq!(PostClip::note_score(&md), note.score);
    assert_eq!(
        note.score,
        engagement_score(&ScoreInput {
            text_units: js_length(&note.page.selection),
            likes: 3456,
            replies: 12,
            reposts: 1,
            views: 1_234_567,
            has_media: true,
            has_video: true,
            verified: false,
        })
    );
    // The length the page measured, the pictures it saw and the verified
    // mark are what the score reads.
    let page = |chars: serde_json::Value, verified: bool| {
        let mut base = minimal();
        base["text"] = serde_json::json!("short");
        base["chars"] = chars;
        base["verified"] = serde_json::json!(verified);
        base["counts"] = serde_json::json!({"likes": 120, "replies": 30, "reposts": 15, "views": 9000});
        post(&base.to_string())
    };
    let measured = page(serde_json::json!(539), false);
    assert_eq!(measured.score.map(|s| s.to_string()).as_deref(), Some("3.61"));
    assert_eq!(page(serde_json::json!(539), true).score.map(|s| s.to_string()).as_deref(), Some("7.23"));
    // A length that is not one is not taken: the text's is.
    for bad in [serde_json::json!(-1), serde_json::json!("539"), serde_json::json!(1.5), serde_json::json!(MAX_TEXT_UNITS + 1)] {
        let fallback = page(bad.clone(), false);
        let own = engagement_score(&ScoreInput {
            text_units: 5,
            likes: 120,
            replies: 30,
            reposts: 15,
            views: 9000,
            ..Default::default()
        });
        assert_eq!(fallback.score, own, "{bad}");
    }
    let md = measured.to_markdown();
    assert!(md.contains("\nscore: 3.61\n---\n"), "{md}");
    assert!(md.contains("\nCounts when clipped: 30 replies, 15 reposts, 120 likes, 9,000 views. Engagement score: 3.61.\n"), "{md}");
    // No count shown: no score, and no line.
    let bare = post(&with(minimal(), "text", serde_json::json!("words")));
    assert_eq!(bare.score, None);
    assert!(!bare.to_markdown().contains("score"));
    // A score key that does not read as one is none.
    for value in ["abc", "1.234", "-3", "\"\""] {
        let written = md.replace("score: 3.61", &format!("score: {value}"));
        assert_eq!(PostClip::note_score(&written), None, "{value}");
    }
    let quoted = md.replace("score: 3.61", "score: \"3.61\"");
    assert_eq!(PostClip::note_score(&quoted).map(|s| s.to_string()).as_deref(), Some("3.61"));
}
