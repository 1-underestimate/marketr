//! Tests of what a post carries on its way out: the new statuses, the
//! campaign, files and source, replies and review notes, the composer
//! pages, the checks and the review file.

use super::checks::{self, Finding, FindingKind};
use super::compose::{self, MAX_URL_CHARS};
use super::*;

const PLATFORMS: &[(&str, &str)] = &[
    ("instagram", "Instagram"),
    ("x", "X"),
    ("tiktok", "TikTok"),
    ("threads", "Threads"),
    ("youtube", "YouTube"),
];

fn parse(text: &str) -> PostFile {
    PostFile::parse(text, PLATFORMS).unwrap_or_else(|| panic!("not a post:\n{text}"))
}

fn day(text: &str) -> Day {
    Day::parse(text).unwrap()
}

fn edited(text: &str, edit: impl FnOnce(&mut Post)) -> String {
    let file = parse(text);
    let mut post = file.post().clone();
    edit(&mut post);
    file.render(&post, PLATFORMS)
}

const FULL: &str = "---
type: post
title: 冬のセール
status: review
date: 2026-12-05
platforms: [x, instagram]
campaign: Winter sale
assets: [media/photo 1.png, media/clip.mp4]
from: clips/2026-12-01 note.md
---
冬のセールが始まりました。

## X
X向けの短い文。

### Reply
詳しくはこちら https://example.com/sale

## Instagram
### Reply
リンクはプロフィールから

## Review
Looks good. Shorten the X text a little.
";

#[test]
fn the_new_statuses_read_and_list_in_order() {
    assert_eq!(PostStatus::parse("Review"), Some(PostStatus::Review));
    assert_eq!(PostStatus::parse(" scheduled "), Some(PostStatus::Scheduled));
    let ids: Vec<&str> = PostStatus::ALL.iter().map(|status| status.id()).collect();
    assert_eq!(ids, ["idea", "draft", "review", "ready", "scheduled", "posted"]);
    for status in PostStatus::ALL {
        assert_eq!(PostStatus::parse(status.id()), Some(status));
        let text = edited("---\ntype: post\n---\n", |post| post.status = status);
        assert_eq!(parse(&text).post().status, status);
    }
    // One this version does not know reads as a draft and stays.
    let text = "---\ntype: post\nstatus: approved-by-legal\n---\n";
    assert_eq!(parse(text).post().status, PostStatus::Draft);
    assert_eq!(edited(text, |post| post.title = "t".into()), "---\ntype: post\nstatus: approved-by-legal\ntitle: t\n---\n");
}

#[test]
fn campaign_files_source_replies_and_review_are_read() {
    let file = parse(FULL);
    let post = file.post();
    assert_eq!(post.status, PostStatus::Review);
    assert_eq!(post.campaign, "Winter sale");
    assert_eq!(post.assets, ["media/photo 1.png", "media/clip.mp4"]);
    assert_eq!(post.from, "clips/2026-12-01 note.md");
    assert_eq!(post.version("x"), Some("X向けの短い文。"));
    assert_eq!(post.reply("x"), Some("詳しくはこちら https://example.com/sale"));
    // Instagram has a reply and no text of its own: it posts the base text.
    assert_eq!(post.version("instagram"), None);
    assert_eq!(post.text_for("instagram"), "冬のセールが始まりました。");
    assert_eq!(post.reply("instagram"), Some("リンクはプロフィールから"));
    assert_eq!(post.review.as_deref(), Some("Looks good. Shorten the X text a little."));
    // Unchanged, it is written back byte for byte.
    assert_eq!(file.render(post, PLATFORMS), FULL);
}

#[test]
fn obsidian_block_lists_and_quoted_values_read() {
    let text = "---\ntype: post\ncampaign: \"Launch: day 1\"\nassets:\n  - media/a.png\n  - \"media/b c.jpg\"\n---\n";
    let post = parse(text).post().clone();
    assert_eq!(post.campaign, "Launch: day 1");
    assert_eq!(post.assets, ["media/a.png", "media/b c.jpg"]);
    // A change rewrites the list on one line, in place.
    let written = edited(text, |post| {
        post.remove_asset("media/A.png");
    });
    assert_eq!(written, "---\ntype: post\ncampaign: \"Launch: day 1\"\nassets: [\"media/b c.jpg\"]\n---\n");
}

#[test]
fn new_keys_are_added_last_and_go_when_emptied() {
    let text = "---\ntype: post\ntitle: t\ncustom: 1\n---\nbody\n";
    let written = edited(text, |post| {
        post.campaign = "Spring".into();
        post.add_asset("media/a.png");
        post.add_asset("MEDIA/A.png");
        post.add_asset("media\\sub\\b.png");
        post.from = "notes/idea.md".into();
    });
    assert_eq!(
        written,
        "---\ntype: post\ntitle: t\ncustom: 1\ncampaign: Spring\nassets: [media/a.png, media/sub/b.png]\nfrom: notes/idea.md\n---\nbody\n"
    );
    let emptied = edited(&written, |post| {
        post.campaign.clear();
        post.assets.clear();
        post.from.clear();
    });
    assert_eq!(emptied, text);
}

#[test]
fn replies_are_written_under_their_platform() {
    // A reply on a platform that has its own text.
    let text = "---\ntype: post\n---\nbase\n\n## X\nfor x\n\n## Notes\nmine\n";
    let written = edited(text, |post| post.set_reply("x", "the link"));
    assert_eq!(written, "---\ntype: post\n---\nbase\n\n## X\nfor x\n\n### Reply\nthe link\n\n## Notes\nmine\n");
    assert_eq!(parse(&written).post().reply("x"), Some("the link"));
    // Changed, and taken away again.
    let changed = edited(&written, |post| post.set_reply("x", "another"));
    assert_eq!(changed, "---\ntype: post\n---\nbase\n\n## X\nfor x\n\n### Reply\nanother\n\n## Notes\nmine\n");
    let removed = edited(&changed, |post| post.set_reply("x", "  "));
    assert_eq!(removed, "---\ntype: post\n---\nbase\n\n## X\nfor x\n\n## Notes\nmine\n");

    // A reply on a platform that posts the base text: a section with only
    // the reply.
    let text = "---\ntype: post\n---\nbase\n";
    let written = edited(text, |post| post.set_reply("threads", "返信です"));
    assert_eq!(written, "---\ntype: post\n---\nbase\n\n## Threads\n### Reply\n返信です\n");
    let back = parse(&written).post().clone();
    assert_eq!(back.version("threads"), None);
    assert_eq!(back.text_for("threads"), "base");
    // Its own text comes before the reply; the section goes with both.
    let own = edited(&written, |post| post.set_version("threads", "own"));
    assert_eq!(own, "---\ntype: post\n---\nbase\n\n## Threads\nown\n\n### Reply\n返信です\n");
    let gone = edited(&own, |post| {
        post.remove_version("threads");
        post.set_reply("threads", "");
    });
    assert_eq!(gone, text);
    // A text changed keeps the reply as it was written.
    let text = "---\ntype: post\n---\n## X\nold\n### reply\nkept  as is\n";
    assert_eq!(
        edited(text, |post| post.set_version("x", "new")),
        "---\ntype: post\n---\n## X\nnew\n\n### reply\nkept  as is\n"
    );
}

#[test]
fn only_a_reply_heading_in_a_platform_section_counts() {
    // In the base text, in fenced code and as a second one, `### Reply` is
    // text.
    let text = "---\ntype: post\n---\n### Reply\nbase\n\n## X\n```\n### Reply\n```\nx text\n### Reply\nr1\n### Reply\nr2\n";
    let post = parse(text).post().clone();
    assert_eq!(post.base, "### Reply\nbase");
    assert_eq!(post.version("x"), Some("```\n### Reply\n```\nx text"));
    assert_eq!(post.reply("x"), Some("r1\n### Reply\nr2"));
    assert_eq!(parse(text).render(&post, PLATFORMS), text);
}

#[test]
fn review_notes_are_read_and_never_written() {
    // A review section ends the base text even before any platform.
    let text = "---\ntype: post\n---\nbase\n\n## Review\nok by me\n";
    let file = parse(text);
    assert_eq!(file.post().base, "base");
    assert_eq!(file.post().review.as_deref(), Some("ok by me"));
    // Saves around it leave it alone; a new version goes before it.
    let written = edited(text, |post| {
        post.base = "new base".into();
        post.set_version("x", "for x");
        post.review = Some("changed by the app".into());
    });
    assert_eq!(written, "---\ntype: post\n---\nnew base\n\n## X\nfor x\n\n## Review\nok by me\n");
    // A new file never has one.
    let mut post = parse(text).post().clone();
    post.review = Some("notes".into());
    assert!(!post.to_markdown(PLATFORMS).contains("Review"));
    // An empty one is no notes.
    assert_eq!(parse("---\ntype: post\n---\n## Review\n\n").post().review, None);
}

#[test]
fn a_new_file_has_every_part() {
    let post = Post {
        title: "Launch".into(),
        platforms: vec!["x".into(), "instagram".into()],
        base: "base".into(),
        versions: vec![Version {
            platform: "x".into(),
            text: "for x".into(),
        }],
        replies: vec![
            Version {
                platform: "x".into(),
                text: "x reply".into(),
            },
            Version {
                platform: "instagram".into(),
                text: "ig reply".into(),
            },
        ],
        campaign: "Q1".into(),
        assets: vec!["a.png".into()],
        from: "clips/c.md".into(),
        ..Post::default()
    };
    let text = post.to_markdown(PLATFORMS);
    assert_eq!(
        text,
        "---\ntype: post\ntitle: Launch\nstatus: draft\nplatforms: [x, instagram]\ncampaign: Q1\nassets: [a.png]\nfrom: clips/c.md\n---\nbase\n\n## X\nfor x\n\n### Reply\nx reply\n\n## Instagram\n### Reply\nig reply\n"
    );
    assert_eq!(parse(&text).post(), &post.normalized(PLATFORMS));
}

#[test]
fn every_prefix_with_replies_and_review_round_trips() {
    let sample = "---\ntype: post\ncampaign: 冬\nassets: [a.png]\n---\n本文\n\n## X\nx text\n\n### Reply\nreply 👍🏽\n\n## Review\nnotes\n## Threads\n### Reply\nt\n";
    for (end, _) in sample.char_indices().chain([(sample.len(), ' ')]) {
        let prefix = &sample[..end];
        let Some(file) = PostFile::parse(prefix, PLATFORMS) else {
            continue;
        };
        assert_eq!(file.render(file.post(), PLATFORMS), prefix);
        let mut post = file.post().clone();
        post.set_reply("x", "new reply");
        post.set_reply("threads", "");
        post.set_reply("youtube", "yt\nreply");
        post.campaign = "春".into();
        post.add_asset("b c.png");
        let written = file.render(&post, PLATFORMS);
        let back = parse(&written);
        assert_eq!(back.post(), &post.normalized(PLATFORMS), "{prefix:?}\n---\n{written}");
    }
}

#[test]
fn planning_again_copies_the_texts_into_a_draft() {
    let post = parse(FULL).post().clone();
    let again = post.planned_again("posts/冬のセール.md", day("2027-01-10"));
    assert_eq!(again.status, PostStatus::Draft);
    assert_eq!(again.date, Some(day("2027-01-10")));
    assert_eq!(again.from, "posts/冬のセール.md");
    assert_eq!(again.review, None);
    assert_eq!(again.versions, post.versions);
    assert_eq!(again.replies, post.replies);
    assert_eq!(again.assets, post.assets);
    assert_eq!(again.campaign, post.campaign);
    let text = again.to_markdown(PLATFORMS);
    assert!(text.contains("from: posts/冬のセール.md\n"), "{text}");
    assert!(!text.contains("## Review"), "{text}");
}

#[test]
fn composer_pages_take_the_text_where_they_can() {
    let link = compose::compose_link("x", "新作 #launch\nhttps://e.com/?a=1&b=2").unwrap();
    assert_eq!(
        link.url,
        "https://x.com/intent/post?text=%E6%96%B0%E4%BD%9C%20%23launch%0Ahttps%3A%2F%2Fe.com%2F%3Fa%3D1%26b%3D2"
    );
    assert!(link.prefilled && !link.text_on_clipboard);
    let threads = compose::compose_link("Threads", "hi").unwrap();
    assert_eq!(threads.url, "https://www.threads.net/intent/post?text=hi");
    assert_eq!(compose::compose_link("bluesky", "hi").unwrap().url, "https://bsky.app/intent/compose?text=hi");
    // No address takes a text: the page alone, and the text is the user's
    // to paste.
    for platform in ["instagram", "tiktok", "youtube"] {
        let link = compose::compose_link(platform, "text").unwrap();
        assert!(!link.prefilled && !link.text_on_clipboard, "{platform}");
        assert!(link.url.starts_with("https://"), "{platform}");
    }
    assert_eq!(compose::compose_link("tiktok", "t").unwrap().url, "https://www.tiktok.com/upload");
    // Too long for an address: the empty composer, the text on the
    // clipboard. Japanese grows nine times when encoded.
    let long = "あ".repeat(250);
    let link = compose::compose_link("x", &long).unwrap();
    assert_eq!(link.url, "https://x.com/intent/post");
    assert!(!link.prefilled && link.text_on_clipboard);
    let fits = "a".repeat(MAX_URL_CHARS - "https://x.com/intent/post?text=".len() - 1);
    assert!(compose::compose_link("x", &fits).unwrap().prefilled);
    // A link with a password, a key or a token keeps the text out of the
    // address: the page opens on the platform's server before Post.
    for text in ["see https://example.com/cb?access_token=abc", "https://user:pw@example.com/ ok"] {
        let link = compose::compose_link("x", text).unwrap();
        assert_eq!(link.url, "https://x.com/intent/post", "{text}");
        assert!(!link.prefilled && link.text_on_clipboard && link.secret, "{text}");
    }
    assert!(!compose::compose_link("x", "https://example.com/?keyword=a").unwrap().secret);
    // An empty text opens the page; an unknown platform has none.
    assert!(!compose::compose_link("x", "  ").unwrap().prefilled);
    assert_eq!(compose::compose_link("myspace", "hi"), None);
    // Every site of the app has a composer.
    for (id, _) in PLATFORMS {
        assert!(compose::composer(id).is_some(), "{id}");
    }
}

fn finding(platform: Option<&str>, kind: FindingKind) -> Finding {
    Finding {
        platform: platform.map(str::to_string),
        kind,
    }
}

#[test]
fn checks_find_what_to_look_at() {
    let post = Post {
        title: "t".into(),
        platforms: vec!["x".into(), "instagram".into()],
        base: "見て https://www.instagram.com/p/1/?igshid=abc".into(),
        versions: vec![Version {
            platform: "x".into(),
            text: "あ".repeat(141),
        }],
        replies: vec![Version {
            platform: "x".into(),
            text: "https://user:pw@example.com/".into(),
        }],
        assets: vec!["media/here.png".into(), "media/gone.png".into()],
        ..Post::default()
    };
    let exists = |path: &str| path == "media/here.png";
    let found = checks::check(&post, day("2026-12-03"), &exists, &[]);
    assert_eq!(
        found,
        [
            finding(Some("x"), FindingKind::OverLimit { reply: false }),
            finding(
                Some("x"),
                FindingKind::Secret {
                    link: "https://user:pw@example.com/".into(),
                    reply: true
                }
            ),
            finding(
                Some("instagram"),
                FindingKind::Tracking {
                    link: "https://www.instagram.com/p/1/?igshid=abc".into(),
                    marks: vec!["igshid".into()],
                    reply: false
                }
            ),
            finding(None, FindingKind::NoDate),
            finding(None, FindingKind::MissingAsset("media/gone.png".into())),
        ]
    );
    // A clean post with a day has nothing to say.
    let clean = Post {
        date: Some(day("2026-12-05")),
        platforms: vec!["x".into()],
        base: "ok".into(),
        ..Post::default()
    };
    assert_eq!(checks::check(&clean, day("2026-12-03"), &|_| true, &[]), []);
}

#[test]
fn the_same_text_posted_lately_is_a_finding() {
    let posted = |date: &str, text: &str, platform: &str| Post {
        title: format!("posted {date}"),
        status: PostStatus::Posted,
        date: Some(day(date)),
        platforms: vec![platform.into()],
        base: text.into(),
        ..Post::default()
    };
    let post = Post {
        date: Some(day("2026-12-20")),
        platforms: vec!["x".into()],
        base: "同じ文  です\n".into(),
        ..Post::default()
    };
    let lately = posted("2026-11-25", "同じ文 です", "x");
    let latest = posted("2026-12-01", "同じ文\nです", "x");
    let too_old = posted("2026-11-19", "同じ文 です", "x");
    let elsewhere = posted("2026-12-01", "同じ文 です", "instagram");
    let mut planned = posted("2026-12-01", "同じ文 です", "x");
    planned.status = PostStatus::Ready;
    let others = [&lately, &latest, &too_old, &elsewhere, &planned];
    let found = checks::check(&post, day("2026-12-03"), &|_| true, &others);
    assert_eq!(
        found,
        [finding(
            Some("x"),
            FindingKind::PostedBefore {
                title: "posted 2026-12-01".into(),
                day: day("2026-12-01")
            }
        )]
    );
    // Thirty days back is still a repeat; thirty-one is not.
    let edge = posted("2026-11-20", "同じ文 です", "x");
    assert_eq!(checks::check(&post, day("2026-12-03"), &|_| true, &[&edge]).len(), 1);
    assert_eq!(checks::check(&post, day("2026-12-03"), &|_| true, &[&too_old]), []);
    // Without a day, today counts; and it says so.
    let undated = Post { date: None, ..post.clone() };
    let found = checks::check(&undated, day("2026-12-03"), &|_| true, &[&latest]);
    assert_eq!(found.len(), 2);
}

#[test]
fn the_review_file_shows_what_goes_out() {
    let post = parse(FULL).post().clone();
    let text = review_markdown(&post, "posts/冬のセール.md", PLATFORMS);
    assert_eq!(
        text,
        "---\ntype: review\npost: \"posts/冬のセール.md\"\n---\n# 冬のセール\n\nDay: 2026-12-05\nCampaign: Winter sale\n\n\
         ## X\nX向けの短い文。\n\n_15 / 280 characters, hashtags: 0_\n\n\
         ### Reply\n詳しくはこちら https://example.com/sale\n\n_38 / 280 characters, hashtags: 0_\n\n\
         ## Instagram\n冬のセールが始まりました。\n\n_13 / 2200 characters, hashtags: 0_\n\n\
         ### Reply\nリンクはプロフィールから\n\n_12 / 2200 characters, hashtags: 0_\n\n\
         ## Files\n- media/photo 1.png\n- media/clip.mp4\n\n## Review\n\n"
    );
}

#[test]
fn review_files_never_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    let first = workspace.create_review("Launch", "one").unwrap();
    let second = workspace.create_review("Launch", "two").unwrap();
    assert_eq!(first.as_str(), "exports/review/Launch.md");
    assert_eq!(second.as_str(), "exports/review/Launch 2.md");
    assert_eq!(workspace.read_text(&first).unwrap().text, "one");
    assert_eq!(workspace.read_text(&second).unwrap().text, "two");
}
