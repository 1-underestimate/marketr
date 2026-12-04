//! Posting as data. The JSON examples are copied from the Postiz public API
//! documentation, read on 2026-12-03; each names the page it came from
//! (the OpenAPI examples there are YAML: they are written here as the JSON
//! they stand for).

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use app_core::posts::{Day, Post};
use chrono::{FixedOffset, NaiveTime, TimeZone, Utc};
use serde_json::{Value, json};

use super::api::{self, Created, ListedPost, Media};
use super::*;

// --- The documentation's examples --------------------------------------------

/// https://docs.postiz.com/public-api/introduction.md, "Schedule a post to X
/// (Twitter)".
const DOC_SCHEDULE_X: &str = r#"{
  "type": "schedule",
  "date": "2024-12-14T10:00:00.000Z",
  "shortLink": false,
  "tags": [],
  "posts": [
    {
      "integration": { "id": "your-integration-id" },
      "value": [
        {
          "content": "Hello from the Postiz API! 🚀",
          "image": []
        }
      ],
      "settings": {
        "__type": "x",
        "who_can_reply_post": "everyone"
      }
    }
  ]
}"#;

/// https://docs.postiz.com/public-api/introduction.md, "Post immediately to
/// LinkedIn".
const DOC_NOW_LINKEDIN: &str = r#"{
  "type": "now",
  "date": "2024-12-14T10:00:00.000Z",
  "shortLink": false,
  "tags": [],
  "posts": [
    {
      "integration": { "id": "your-linkedin-id" },
      "value": [
        {
          "content": "Exciting announcement! 🎉",
          "image": []
        }
      ],
      "settings": {
        "__type": "linkedin"
      }
    }
  ]
}"#;

/// https://docs.postiz.com/public-api/integrations/list.md, the example
/// answer.
const DOC_INTEGRATIONS: &str = r#"[
  {
    "id": "cm4ean69r0003w8w1cdomox9n",
    "name": "Nevo David",
    "identifier": "x",
    "picture": "https://uploads.postiz.com/avatar.jpg",
    "disabled": false,
    "profile": "nevodavid",
    "customer": { "id": "customer-id", "name": "My Company" }
  }
]"#;

/// https://docs.postiz.com/public-api/posts/create.md, the example answer.
const DOC_CREATED: &str = r#"[{ "postId": "post-123", "integration": "integration-456" }]"#;

/// https://docs.postiz.com/public-api/uploads/upload-file.md, "Example
/// response".
const DOC_UPLOADED: &str = r#"{
  "id": "01HXYZ123ABCDEF",
  "path": "https://uploads.postiz.com/photo.jpg",
  "status": "ready"
}"#;

/// https://docs.postiz.com/public-api/uploads/upload-file.md, the schema's
/// example (`MediaFile`).
const DOC_MEDIA_FILE: &str = r#"{
  "id": "e639003b-f727-4a1e-87bd-74a2c48ae41e",
  "name": "image.png",
  "path": "https://uploads.postiz.com/image.png",
  "organizationId": "85460a39-6329-4cf4-a252-187ce89a3480",
  "createdAt": "2024-12-14T08:18:54.274Z",
  "updatedAt": "2024-12-14T08:18:54.274Z"
}"#;

/// https://docs.postiz.com/public-api/posts/delete.md, the example answer.
const DOC_DELETED: &str = r#"{ "id": "deleted-post-id" }"#;

/// https://docs.postiz.com/public-api/posts/list.md: the `Post` schema's
/// fields with its examples (`settings`, `error`); the page gives no whole
/// example answer.
const DOC_POSTS: &str = r#"{
  "posts": [
    {
      "id": "p-error",
      "content": "Hello",
      "settings": { "content_posting_method": "DIRECT_POST" },
      "publishDate": "2024-12-14T10:00:00.000Z",
      "releaseURL": "",
      "state": "ERROR",
      "error": "Account banned from posting, please check TikTok account status",
      "integration": { "id": "i1", "providerIdentifier": "tiktok", "name": "Me", "picture": "" }
    },
    {
      "id": "p-done",
      "content": "Hi",
      "settings": {},
      "publishDate": "2024-12-14T10:00:00.000Z",
      "releaseURL": "https://x.com/me/status/1",
      "state": "PUBLISHED",
      "error": null,
      "integration": { "id": "i2", "providerIdentifier": "x", "name": "Me", "picture": "" }
    },
    { "id": "p-wait", "state": "QUEUE" },
    { "no": "id" }
  ]
}"#;

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[test]
fn a_post_request_is_the_json_the_documentation_shows() {
    let channel = Channel {
        id: "your-integration-id".into(),
        name: "Me".into(),
        identifier: "x".into(),
        profile: None,
        disabled: false,
    };
    let (settings, _) = settings_for("x", "Hello from the Postiz API! 🚀").unwrap();
    let target = Target {
        channel,
        platform: Some("x"),
        text: "Hello from the Postiz API! 🚀".into(),
        settings,
        filled: Vec::new(),
        reply: false,
    };
    let at = Utc.with_ymd_and_hms(2024, 12, 14, 10, 0, 0).unwrap();
    let request = request_for(&target, &[], None, When::At(at), Utc::now());
    assert_eq!(serde_json::to_value(&request).unwrap(), json(DOC_SCHEDULE_X));

    let linkedin = Target {
        channel: Channel {
            id: "your-linkedin-id".into(),
            name: "Me".into(),
            identifier: "linkedin".into(),
            profile: None,
            disabled: false,
        },
        platform: None,
        text: "Exciting announcement! 🎉".into(),
        settings: settings_for("linkedin", "").unwrap().0,
        filled: Vec::new(),
        reply: false,
    };
    // `now` still carries a date, which the service ignores.
    let request = request_for(&linkedin, &[], None, When::Now, at);
    assert_eq!(serde_json::to_value(&request).unwrap(), json(DOC_NOW_LINKEDIN));
}

#[test]
fn answers_read_as_the_documentation_shows_them() {
    let channels = api::read_integrations(DOC_INTEGRATIONS).unwrap();
    assert_eq!(channels.len(), 1);
    let channel = Channel::from_api(channels[0].clone());
    assert_eq!(channel.id, "cm4ean69r0003w8w1cdomox9n");
    assert_eq!(channel.platform(), Some("x"));
    assert_eq!(channel.label(), "Nevo David (@nevodavid)");
    assert!(!channel.disabled);

    let created = api::read_created(DOC_CREATED).unwrap();
    assert_eq!(
        created,
        [Created {
            post_id: "post-123".into(),
            integration: "integration-456".into()
        }]
    );
    let uploaded = api::read_media(DOC_UPLOADED).unwrap();
    assert_eq!((uploaded.id.as_str(), uploaded.status.as_deref()), ("01HXYZ123ABCDEF", Some("ready")));
    let media = api::read_media(DOC_MEDIA_FILE).unwrap();
    assert_eq!(media.path, "https://uploads.postiz.com/image.png");
    let deleted: api::Deleted = serde_json::from_str(DOC_DELETED).unwrap();
    assert_eq!(deleted.id, "deleted-post-id");

    let posts = api::read_posts(DOC_POSTS).unwrap();
    // The entry without an id is skipped.
    assert_eq!(posts.len(), 3);
    let ids = ["p-error", "p-done", "p-wait", "p-gone"].map(String::from);
    assert_eq!(
        states(&ids, &posts),
        [
            ("p-error".into(), State::Failed("Account banned from posting, please check TikTok account status".into())),
            ("p-done".into(), State::Published),
            ("p-wait".into(), State::Waiting),
            ("p-gone".into(), State::Missing),
        ]
    );
}

#[test]
fn odd_answers_are_read_leniently_or_refused_in_words() {
    // A bad entry does not lose the others; a channel without an id is none.
    let channels = api::read_integrations(r#"[{"id":"a","identifier":"threads"}, 7, {"name":"no id"}, {"id":"b","disabled":"yes"}]"#).unwrap();
    assert_eq!(channels.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a"]);
    assert!(api::read_integrations("{}").is_err());
    assert!(api::read_integrations("<html>").is_err());
    assert!(api::read_media(r#"{"id":""}"#).is_err());
    assert!(api::read_created("[]").unwrap().is_empty());
    assert!(api::read_posts("[]").is_err());
    // What an error answer says, on one line and cut short.
    assert_eq!(api::error_message(r#"{"message":"Bad\nthing"}"#), "Bad thing");
    assert_eq!(api::error_message(r#"{"message":["a","b"],"statusCode":400}"#), "a; b");
    assert_eq!(api::error_message("plain text"), "plain text");
    assert!(api::error_message(&"x".repeat(1000)).ends_with("..."));
}

// --- Channels and platforms -------------------------------------------------------

fn channel(id: &str, identifier: &str, name: &str) -> Channel {
    Channel {
        id: id.into(),
        name: name.into(),
        identifier: identifier.into(),
        profile: None,
        disabled: false,
    }
}

#[test]
fn postiz_platforms_map_to_the_apps() {
    assert_eq!(platform_of("x"), Some("x"));
    assert_eq!(platform_of("instagram"), Some("instagram"));
    assert_eq!(platform_of("instagram-standalone"), Some("instagram"));
    assert_eq!(platform_of("tiktok"), Some("tiktok"));
    assert_eq!(platform_of("threads"), Some("threads"));
    assert_eq!(platform_of("youtube"), Some("youtube"));
    assert_eq!(platform_of("linkedin"), None);
    // Every platform the app knows has a Postiz name.
    for site in crate::social::SITES {
        assert!(
            ["x", "instagram", "tiktok", "threads", "youtube"].contains(&site.id),
            "no Postiz name for {}",
            site.id
        );
    }
    let all = vec![
        channel("3", "x", "Zed"),
        channel("1", "x", "Alpha"),
        Channel {
            disabled: true,
            ..channel("2", "x", "Aardvark")
        },
        channel("4", "linkedin", "Work"),
    ];
    // Several of one platform: by name, the disabled one left out.
    let x: Vec<&str> = channels_for(&all, "x").iter().map(|c| c.id.as_str()).collect();
    assert_eq!(x, ["1", "3"]);
    // One the app does not know is listed under its own name.
    let others: Vec<String> = other_channels(&all).iter().map(|c| c.platform_name()).collect();
    assert_eq!(others, ["LinkedIn"]);
    let listed = sorted(all.clone());
    let listed: Vec<&str> = listed.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(listed, ["4", "2", "1", "3"]);
}

#[test]
fn settings_are_filled_only_where_the_post_says_them() {
    let (x, filled) = settings_for("x", "Hi").unwrap();
    assert_eq!(Value::Object(x), json!({"__type": "x", "who_can_reply_post": "everyone"}));
    assert_eq!(filled, ["Replies: everyone"]);
    for plain in ["threads", "bluesky", "mastodon", "linkedin", "linkedin-page", "facebook", "telegram"] {
        let (settings, filled) = settings_for(plain, "Hi").unwrap();
        assert_eq!(Value::Object(settings), json!({"__type": plain}));
        assert!(filled.is_empty());
    }
    // A privacy setting is never guessed; nor what the app does not know.
    for needs in ["youtube", "tiktok", "instagram", "instagram-standalone", "reddit", "pinterest", "discord", "medium", "something-new"] {
        let why = settings_for(needs, "A title\nText").unwrap_err();
        assert!(why.starts_with("Needs options set in Postiz"), "{needs}: {why}");
    }
    assert!(settings_for("youtube", "").unwrap_err().contains("title"));
}

fn make_post(platforms: &[&str], base: &str) -> Post {
    Post {
        title: "Launch".into(),
        platforms: platforms.iter().map(|p| (*p).to_string()).collect(),
        base: base.into(),
        ..Post::default()
    }
}

#[test]
fn a_plan_lists_what_goes_where_and_what_does_not() {
    let channels = vec![
        channel("x1", "x", "Brand"),
        channel("x2", "x", "Alt"),
        channel("t1", "threads", "Brand"),
        channel("y1", "youtube", "Channel"),
        channel("l1", "linkedin", "Work"),
    ];
    let mut post = make_post(&["x", "threads", "youtube", "tiktok", "myspace"], "Base text");
    post.set_version("threads", "Threads text");
    let mut picks = Picks::default();
    let plan = plan(&post, &[], None, &channels, &picks);
    let to: Vec<(&str, &str)> = plan.targets.iter().map(|t| (t.channel.id.as_str(), t.text.as_str())).collect();
    // X's first channel by name; Threads its own text.
    assert_eq!(to, [("x2", "Base text"), ("t1", "Threads text")]);
    let left: Vec<(&str, &str)> = plan.left_out.iter().map(|l| (l.name.as_str(), l.reason.as_str())).collect();
    assert_eq!(
        left,
        [
            ("YouTube: Channel", "Needs a picture or a video"),
            ("TikTok", "No channel for it in Postiz"),
            ("myspace", "This app does not know this platform"),
        ]
    );
    assert_eq!(plan.requests(), 2);

    // The post picks another X channel and a LinkedIn channel too.
    picks.channel.insert("x".into(), "x1".into());
    picks.extra.push("l1".into());
    // A pick that is gone falls back to the first.
    picks.channel.insert("threads".into(), "gone".into());
    let files = [PathBuf::from("a.png")];
    let plan2 = super::plan(&post, &files, Some("Reply"), &channels, &picks);
    let to: Vec<(&str, bool)> = plan2.targets.iter().map(|t| (t.channel.id.as_str(), t.reply)).collect();
    // A first reply goes where there are threads.
    assert_eq!(to, [("x1", true), ("t1", true), ("l1", false)]);
    // YouTube has its video now, but still needs its visibility.
    assert!(plan2.left_out[0].reason.starts_with("Needs options set in Postiz"));
    assert_eq!(plan2.requests(), 4);

    // Nothing typed: nothing goes.
    let empty = super::plan(&make_post(&["x"], "  \n"), &[], None, &channels, &Picks::default());
    assert!(empty.targets.is_empty());
    assert_eq!(empty.left_out[0].reason, "Nothing to post: the text is empty");
    assert_eq!(empty.requests(), 0);
}

#[test]
fn files_and_replies_of_the_post_flow_are_said_not_to_go() {
    let channels = vec![channel("x1", "x", "Brand"), channel("t1", "threads", "Brand")];
    let mut post = make_post(&["x", "threads"], "Base text");
    // Nothing of the post flow: nothing to say.
    let plain = plan(&post, &[], None, &channels, &Picks::default());
    assert!(not_carried(&post, &plain).is_empty());

    post.assets = vec!["media/a.png".into(), "media/b.mp4".into()];
    post.set_reply("x", "Link in the reply");
    post.set_reply("threads", "  ");
    let with = plan(&post, &[], None, &channels, &Picks::default());
    let said: Vec<(String, String)> = not_carried(&post, &with)
        .into_iter()
        .map(|left| (left.name, left.reason))
        .collect();
    assert_eq!(
        said,
        [
            (
                "Files".to_string(),
                "2 files are not sent through Postiz yet; add them there, or post this one by hand".to_string()
            ),
            (
                "First reply on X".to_string(),
                "not sent through Postiz yet; copy it under the post once it is up".to_string()
            ),
        ]
    );
    // In the confirmation, under Not included; its findings start empty.
    let mut with = with;
    with.left_out.extend(not_carried(&post, &with));
    let confirmation = confirmation(&with, When::Now, "");
    assert!(confirmation.left_out.iter().any(|line| line.starts_with("Files: 2 files are not sent")));
    assert!(confirmation.left_out.iter().any(|line| line.starts_with("First reply on X: not sent")));
    assert!(confirmation.findings.is_empty());

    // A first reply that does go is not listed.
    let carried = plan(&post, &[], Some("Link in the reply"), &channels, &Picks::default());
    assert!(!not_carried(&post, &carried).iter().any(|left| left.name.starts_with("First reply")));
}

// --- When -----------------------------------------------------------------------

#[test]
fn a_time_on_the_users_clock_becomes_the_moment_the_api_wants() {
    let tokyo = FixedOffset::east_opt(9 * 3600).unwrap();
    let now = Utc.with_ymd_and_hms(2026, 12, 3, 0, 0, 0).unwrap();
    let day = Day::parse("2026-12-05").unwrap();
    let ten = NaiveTime::from_hms_opt(10, 0, 0).unwrap();
    let at = schedule_at(day, ten, &tokyo, now).unwrap();
    assert_eq!(api_time(at), "2026-12-05T01:00:00.000Z");
    assert_eq!(file_time(at, &tokyo), "2026-12-05T10:00:00+09:00");
    assert_eq!(read_file_time("2026-12-05T10:00:00+09:00"), Some(at));
    assert_eq!(read_file_time("not a time"), None);
    assert_eq!(say_time(at, &tokyo, now), "Dec 5, 10:00");
    let next_year = schedule_at(Day::parse("2027-01-02").unwrap(), ten, &tokyo, now).unwrap();
    assert_eq!(say_time(next_year, &tokyo, now), "Jan 2, 2027, 10:00");
    assert_eq!(When::At(at).api_date(now), "2026-12-05T01:00:00.000Z");
    assert_eq!(When::Now.api_date(now), "2026-12-03T00:00:00.000Z");
    assert_eq!(When::Now.post_type(), api::PostType::Now);

    // Not in the past, nor this very minute.
    let today = Day::parse("2026-12-03").unwrap();
    assert!(schedule_at(today, NaiveTime::from_hms_opt(8, 0, 0).unwrap(), &tokyo, now).is_err());
    assert!(schedule_at(today, NaiveTime::from_hms_opt(9, 0, 0).unwrap(), &tokyo, now).is_err());
    assert!(schedule_at(today, NaiveTime::from_hms_opt(9, 1, 0).unwrap(), &tokyo, now).is_ok());

    assert_eq!(parse_clock("10:00"), NaiveTime::from_hms_opt(10, 0, 0));
    assert_eq!(parse_clock(" 9:5 "), NaiveTime::from_hms_opt(9, 5, 0));
    for bad in ["", "10", "24:00", "10:60", "a:b", "-1:00"] {
        assert_eq!(parse_clock(bad), None, "{bad}");
    }
}

#[test]
fn a_time_the_clock_skips_is_refused_and_one_it_repeats_is_the_first() {
    /// A zone that skips 02:00-03:00 on Mar 29 and repeats 02:00-03:00 on
    /// Oct 25, as central Europe does.
    #[derive(Clone)]
    struct Summer;
    impl TimeZone for Summer {
        type Offset = FixedOffset;
        fn from_offset(_: &FixedOffset) -> Self {
            Summer
        }
        fn offset_from_local_date(&self, _: &chrono::NaiveDate) -> LocalResult<FixedOffset> {
            LocalResult::Single(FixedOffset::east_opt(3600).unwrap())
        }
        fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<FixedOffset> {
            use chrono::{Datelike, Timelike};
            let (winter, summer) = (FixedOffset::east_opt(3600).unwrap(), FixedOffset::east_opt(7200).unwrap());
            match (local.month(), local.day(), local.hour()) {
                (3, 29, 2) => LocalResult::None,
                (10, 25, 2) => LocalResult::Ambiguous(summer, winter),
                _ => LocalResult::Single(winter),
            }
        }
        fn offset_from_utc_date(&self, _: &chrono::NaiveDate) -> FixedOffset {
            FixedOffset::east_opt(3600).unwrap()
        }
        fn offset_from_utc_datetime(&self, _: &NaiveDateTime) -> FixedOffset {
            FixedOffset::east_opt(3600).unwrap()
        }
    }
    let now = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
    let half_two = NaiveTime::from_hms_opt(2, 30, 0).unwrap();
    let skipped = schedule_at(Day::parse("2026-03-29").unwrap(), half_two, &Summer, now);
    assert!(skipped.unwrap_err().contains("daylight saving"));
    let twice = schedule_at(Day::parse("2026-10-25").unwrap(), half_two, &Summer, now).unwrap();
    assert_eq!(api_time(twice), "2026-10-25T00:30:00.000Z");
}

// --- The limit ---------------------------------------------------------------------

#[test]
fn requests_are_counted_against_the_hourly_limit() {
    use std::time::{Duration, UNIX_EPOCH};
    let start = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let mut limit = RateLimit::new(3);
    assert_eq!(limit.check(start, 3), Ok(()));
    limit.record(start, 2);
    limit.record(start + Duration::from_secs(600), 1);
    // Full: the next one when the first ages out, an hour after it.
    assert_eq!(limit.check(start + Duration::from_secs(700), 1), Err(Some(start + Duration::from_secs(3600))));
    // Two need the two oldest gone.
    assert_eq!(limit.check(start + Duration::from_secs(700), 2), Err(Some(start + Duration::from_secs(3600))));
    assert_eq!(limit.check(start + Duration::from_secs(700), 3), Err(Some(start + Duration::from_secs(4200))));
    // More than an hour allows: never.
    assert_eq!(limit.check(start, 4), Err(None));
    assert!(limit.message(4, None).contains("allows 3 an hour"));
    let message = limit.message(1, Some(start + Duration::from_secs(3600)));
    assert!(message.starts_with("Postiz allows 3 requests an hour; next one at "), "{message}");
    // An hour on, there is room again.
    assert_eq!(limit.check(start + Duration::from_secs(3600), 2), Ok(()));
    assert_eq!(RateLimit::default().check(start, REQUESTS_PER_HOUR), Ok(()));
}

// --- Sending, with a fake Postiz --------------------------------------------------

/// A Postiz in memory: it records what it is asked and answers as told.
#[derive(Default)]
struct Fake {
    /// What each call was, in order.
    calls: RefCell<Vec<String>>,
    /// The bodies of created posts.
    created: RefCell<Vec<Value>>,
    /// Channel ids whose posts are refused, with the message.
    refuse: Vec<(String, String)>,
    /// Ids whose delete fails.
    undeletable: Vec<String>,
    /// Ids already gone.
    gone: Vec<String>,
    fail_upload: bool,
    listed: Vec<ListedPost>,
}

impl Postiz for Fake {
    fn channels(&self) -> Result<Vec<Channel>, ApiError> {
        self.calls.borrow_mut().push("channels".into());
        Ok(vec![channel("x1", "x", "Brand")])
    }

    fn upload(&self, file: &Path) -> Result<Media, ApiError> {
        self.calls.borrow_mut().push(format!("upload {}", file.display()));
        if self.fail_upload {
            return Err(ApiError::Status {
                code: 400,
                message: "bad file".into(),
            });
        }
        Ok(Media {
            id: format!("m-{}", file.display()),
            path: format!("https://uploads.example/{}", file.display()),
        })
    }

    fn create(&self, post: &api::CreatePost) -> Result<Vec<Created>, ApiError> {
        let channel = post.posts[0].integration.id.clone();
        self.calls.borrow_mut().push(format!("create {channel}"));
        self.created.borrow_mut().push(serde_json::to_value(post).unwrap());
        if let Some((_, message)) = self.refuse.iter().find(|(id, _)| *id == channel) {
            return Err(ApiError::Status {
                code: 400,
                message: message.clone(),
            });
        }
        let n = self.created.borrow().len();
        Ok(vec![Created {
            post_id: format!("post-{channel}-{n}"),
            integration: channel,
        }])
    }

    fn delete(&self, id: &str) -> Result<(), ApiError> {
        self.calls.borrow_mut().push(format!("delete {id}"));
        if self.gone.iter().any(|gone| gone == id) {
            return Err(ApiError::Status {
                code: 404,
                message: String::new(),
            });
        }
        if self.undeletable.iter().any(|bad| bad == id) {
            return Err(ApiError::Status {
                code: 500,
                message: "oops".into(),
            });
        }
        Ok(())
    }

    fn posts(&self, start: &str, end: &str) -> Result<Vec<ListedPost>, ApiError> {
        self.calls.borrow_mut().push(format!("posts {start} {end}"));
        Ok(self.listed.clone())
    }
}

fn three_channels() -> (Vec<Channel>, Post) {
    let channels = vec![
        channel("x1", "x", "Brand"),
        channel("t1", "threads", "Brand"),
        channel("b1", "bluesky", "Brand"),
    ];
    let mut picks_post = make_post(&["x", "threads"], "Hello");
    picks_post.set_version("x", "Hello X");
    (channels, picks_post)
}

#[test]
fn a_send_uploads_once_and_makes_one_post_per_channel() {
    let (channels, post) = three_channels();
    let picks = Picks {
        extra: vec!["b1".into()],
        ..Picks::default()
    };
    let files = [PathBuf::from("pic.png")];
    let plan = plan(&post, &files, Some("More below"), &channels, &picks);
    assert_eq!(plan.requests(), 4);
    let fake = Fake::default();
    let at = Utc.with_ymd_and_hms(2026, 12, 5, 1, 0, 0).unwrap();
    let report = send(&fake, &plan, When::At(at), Utc::now());
    assert_eq!(*fake.calls.borrow(), ["upload pic.png", "create x1", "create t1", "create b1"]);
    assert_eq!(report.accepted(), ["post-x1-1", "post-t1-2", "post-b1-3"]);
    assert!(report.refused().is_empty());
    let first = &fake.created.borrow()[0];
    assert_eq!(first["type"], "schedule");
    assert_eq!(first["date"], "2026-12-05T01:00:00.000Z");
    assert_eq!(first["shortLink"], false);
    assert_eq!(first["posts"][0]["value"][0]["content"], "Hello X");
    assert_eq!(first["posts"][0]["value"][0]["image"][0]["id"], "m-pic.png");
    // The first reply is the thread's second part.
    assert_eq!(first["posts"][0]["value"][1]["content"], "More below");
    assert_eq!(first["posts"][0]["settings"]["__type"], "x");
    let bluesky = &fake.created.borrow()[2];
    assert_eq!(bluesky["posts"][0]["value"][0]["content"], "Hello");
}

#[test]
fn one_channel_refused_does_not_stop_the_others() {
    let (channels, post) = three_channels();
    let plan = plan(&post, &[], None, &channels, &Picks::default());
    let fake = Fake {
        refuse: vec![("t1".into(), "Threads is down".into())],
        ..Fake::default()
    };
    let report = send(&fake, &plan, When::Now, Utc::now());
    assert_eq!(report.accepted(), ["post-x1-1"]);
    let refused = report.refused();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].channel.id, "t1");
    assert!(refused[0].result.as_ref().unwrap_err().contains("Threads is down"));
    assert_eq!(fake.created.borrow()[0]["type"], "now");
}

#[test]
fn a_file_that_cannot_be_uploaded_stops_the_send_before_any_post() {
    let (channels, post) = three_channels();
    let files = [PathBuf::from("a.png"), PathBuf::from("b.png")];
    let plan = plan(&post, &files, None, &channels, &Picks::default());
    let fake = Fake {
        fail_upload: true,
        ..Fake::default()
    };
    let report = send(&fake, &plan, When::Now, Utc::now());
    assert_eq!(*fake.calls.borrow(), ["upload a.png"]);
    assert!(report.accepted().is_empty());
    assert_eq!(report.refused().len(), 2);
    assert!(report.outcomes[0].result.as_ref().unwrap_err().contains("a.png could not be uploaded"));
}

#[test]
fn unscheduling_counts_a_post_already_gone_as_done() {
    let fake = Fake {
        gone: vec!["b".into()],
        undeletable: vec!["c".into()],
        ..Fake::default()
    };
    let ids = ["a", "b", "c"].map(String::from);
    let results = unschedule(&fake, &ids);
    assert_eq!(results[0], ("a".into(), Ok(())));
    assert_eq!(results[1], ("b".into(), Ok(())));
    assert!(results[2].1.as_ref().unwrap_err().contains("Postiz had a problem (500)"));
}

#[test]
fn a_move_does_both_or_neither() {
    let (channels, post) = three_channels();
    let plan = plan(&post, &[], None, &channels, &Picks::default());
    let old = ["old1".to_string(), "old2".to_string()];
    let at = When::At(Utc.with_ymd_and_hms(2026, 12, 7, 1, 0, 0).unwrap());

    // Accepted: the old posts go.
    let fake = Fake::default();
    assert_eq!(
        move_scheduled(&fake, &plan, &old, at, Utc::now()),
        Moved::Done(vec!["post-x1-1".into(), "post-t1-2".into()])
    );
    assert_eq!(*fake.calls.borrow(), ["create x1", "create t1", "delete old1", "delete old2"]);

    // One channel refused: the new post that was made goes again, the old
    // ones stay.
    let fake = Fake {
        refuse: vec![("t1".into(), "no".into())],
        ..Fake::default()
    };
    let moved = move_scheduled(&fake, &plan, &old, at, Utc::now());
    assert!(matches!(&moved, Moved::NotMoved(why) if why.contains("no")), "{moved:?}");
    assert_eq!(*fake.calls.borrow(), ["create x1", "create t1", "delete post-x1-1"]);

    // The old one cannot be taken out: the new ones go, nothing moved.
    let fake = Fake {
        undeletable: vec!["old2".into()],
        ..Fake::default()
    };
    let moved = move_scheduled(&fake, &plan, &old, at, Utc::now());
    assert!(matches!(&moved, Moved::NotMoved(why) if why.contains("old post")), "{moved:?}");

    // And if the new ones cannot be taken out either: both, said so.
    let fake = Fake {
        undeletable: vec!["old2".into(), "post-x1-1".into()],
        ..Fake::default()
    };
    match move_scheduled(&fake, &plan, &old, at, Utc::now()) {
        Moved::Both { ids, .. } => assert_eq!(ids, ["old1", "old2", "post-x1-1"]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_move_schedules_again_on_the_very_channels_it_was_on() {
    let channels = vec![
        channel("x-alt", "x", "Alt"),
        channel("x-brand", "x", "Brand"),
        channel("t1", "threads", "Brand"),
        channel("b1", "bluesky", "Brand"),
    ];
    let post = make_post(&["x", "threads"], "Hello");
    let listed = |pairs: &[(&str, &str)]| -> Vec<ListedPost> {
        pairs
            .iter()
            .map(|(id, channel)| ListedPost {
                id: (*id).into(),
                integration: Some(api::ListedIntegration {
                    id: (*channel).into(),
                    ..Default::default()
                }),
                ..Default::default()
            })
            .collect()
    };
    // Scheduled on X's second account and Bluesky (Threads was refused):
    // moved there, and only there, whatever the row picks by default.
    let old = ["p1".to_string(), "p2".to_string()];
    let plan = replan(&post, &[], None, &channels, &old, &listed(&[("p1", "x-brand"), ("p2", "b1")])).unwrap();
    let to: Vec<&str> = plan.targets.iter().map(|target| target.channel.id.as_str()).collect();
    assert_eq!(to, ["x-brand", "b1"]);
    assert!(plan.left_out.is_empty());
    // One Postiz no longer lists, or a channel the post no longer goes to:
    // not moved.
    assert!(replan(&post, &[], None, &channels, &old, &listed(&[("p1", "x-brand")])).is_none());
    let no_x = make_post(&["threads"], "Hello");
    assert!(replan(&no_x, &[], None, &channels, &old, &listed(&[("p1", "x-brand"), ("p2", "b1")])).is_none());
}

#[test]
fn a_refresh_reads_the_posts_around_their_time() {
    let at = Utc.with_ymd_and_hms(2026, 12, 5, 1, 0, 0).unwrap();
    assert_eq!(
        refresh_range(at),
        ("2026-12-04T01:00:00.000Z".to_string(), "2026-12-06T01:00:00.000Z".to_string())
    );
}

// --- The confirmation ---------------------------------------------------------

#[test]
fn the_confirmation_lists_each_channel_and_names_the_action() {
    let (channels, mut post) = three_channels();
    post.set_platform("youtube", true);
    let picks = Picks {
        extra: vec!["b1".into()],
        ..Picks::default()
    };
    let plan = plan(&post, &[PathBuf::from("a.png")], None, &channels, &picks);
    let now = confirmation(&plan, When::Now, "");
    assert_eq!(now.title, "Post now?");
    assert_eq!(now.button, "Post to 3 channels now");
    assert_eq!(
        now.lines,
        [
            ("X: Brand".to_string(), "7 / 280 characters, 1 file, Replies: everyone".to_string(), false),
            ("Threads: Brand".to_string(), "5 / 500 characters, 1 file".to_string(), false),
            ("Bluesky: Brand".to_string(), "5 characters, 1 file".to_string(), false),
        ]
    );
    assert_eq!(now.left_out, ["YouTube: No channel for it in Postiz"]);

    let at = Utc.with_ymd_and_hms(2026, 12, 5, 1, 0, 0).unwrap();
    let later = confirmation(&plan, When::At(at), "Dec 5, 10:00");
    assert_eq!(later.title, "Schedule this post?");
    assert_eq!(later.button, "Schedule for Dec 5, 10:00");
    assert!(later.when.starts_with("Dec 5, 10:00, your time."));

    // One channel, over its limit, with a first reply that goes nowhere.
    let long = post_over_limit();
    let plan = super::plan(&long, &[], Some("reply"), &[channel("l1", "linkedin", "Work"), channel("x1", "x", "Brand")], &Picks {
        extra: vec!["l1".into()],
        ..Picks::default()
    });
    let one = confirmation(&plan, When::Now, "");
    assert_eq!(one.button, "Post to 2 channels now");
    assert!(one.lines[0].1.contains("over the limit") && one.lines[0].2);
    assert!(one.lines[0].1.contains("first reply"));
    assert_eq!(one.left_out, ["First reply on LinkedIn: not sent (no threads there)"]);
    let single = super::plan(&make_post(&["x"], "Hi"), &[], None, &[channel("x1", "x", "Brand")], &Picks::default());
    assert_eq!(confirmation(&single, When::Now, "").button, "Post to 1 channel now");
}

fn post_over_limit() -> Post {
    make_post(&["x"], &"a".repeat(281))
}

// --- The key ------------------------------------------------------------------------

#[test]
fn the_key_never_shows_in_text() {
    let secret = "sk-live-0123456789abcdef";
    let key = ApiKey::new(secret).unwrap();
    assert_eq!(format!("{key:?}"), "ApiKey(***)");
    assert!(!format!("{:?}", Some(&key)).contains(secret));
    // Every error the app can show, formatted both ways.
    let errors = [
        ApiError::NotAvailable,
        ApiError::NoKey,
        ApiError::BadAddress("x".into()),
        ApiError::Network("the request timed out.".into()),
        ApiError::Status {
            code: 401,
            message: String::new(),
        },
        ApiError::Status {
            code: 403,
            message: "m".into(),
        },
        ApiError::Status {
            code: 404,
            message: "m".into(),
        },
        ApiError::Status {
            code: 413,
            message: "m".into(),
        },
        ApiError::Status {
            code: 429,
            message: "m".into(),
        },
        ApiError::Status {
            code: 500,
            message: "m".into(),
        },
        ApiError::Status {
            code: 418,
            message: "m".into(),
        },
        ApiError::Redirect("evil.example".into()),
        ApiError::TooLarge,
        ApiError::BadAnswer("x".into()),
        ApiError::File("x".into()),
    ];
    for error in &errors {
        for text in [error.to_string(), format!("{error:?}")] {
            assert!(!text.contains(secret), "{text}");
            assert!(!text.is_empty());
        }
    }
    // What the app keeps and logs holds no key: the plan, the report, the
    // confirmation.
    let (channels, post) = three_channels();
    let plan = plan(&post, &[], None, &channels, &Picks::default());
    let report = send(&Fake::default(), &plan, When::Now, Utc::now());
    for text in [
        format!("{plan:?}"),
        format!("{report:?}"),
        format!("{:?}", confirmation(&plan, When::Now, "")),
    ] {
        assert!(!text.contains(secret));
    }
}

// --- The address ---------------------------------------------------------------------

#[test]
fn only_https_or_this_machine_is_an_address() {
    let cloud = Address::parse(CLOUD_ADDRESS).unwrap();
    assert_eq!(
        cloud,
        Address {
            secure: true,
            host: "api.postiz.com".into(),
            port: 443,
            base_path: "/public/v1".into()
        }
    );
    assert_eq!(cloud.path("/posts"), "/public/v1/posts");
    assert_eq!(cloud.display(), CLOUD_ADDRESS);
    // A self-hosted Postiz on this machine (the port is whatever it runs on).
    const LOCAL_ADDRESS: &str = "http://localhost:5000/api/public/v1";
    let local = Address::parse(LOCAL_ADDRESS).unwrap();
    assert_eq!((local.secure, local.host.as_str(), local.port), (false, "localhost", 5000));
    assert_eq!(local.display(), LOCAL_ADDRESS);
    let own = Address::parse(" HTTPS://Postiz.Example.com:8443/api/public/v1/ ").unwrap();
    assert_eq!((own.host.as_str(), own.port, own.base_path.as_str()), ("postiz.example.com", 8443, "/api/public/v1"));
    assert!(Address::parse("http://127.0.0.1:5000/api/public/v1").is_ok());
    for bad in [
        "",
        "api.postiz.com",
        "ftp://x",
        "http://postiz.example.com/api",
        "https://user:pass@x.com",
        "https://x.com/?a=b",
        "https://x .com",
        "https://:443",
        "https://x.com:0",
        "https://x.com:99999",
    ] {
        assert!(Address::parse(bad).is_err(), "{bad}");
    }
}
