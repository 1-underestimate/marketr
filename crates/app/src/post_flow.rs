//! What the Post Draft view shows on a post's way out, worked out without a
//! window: the campaigns of the folder, which posts a campaign filter keeps,
//! the sentences for links and findings, what the status bar says after
//! composers open, and when a post needs a yes first.
//!
//! The rules themselves (links, composer pages, checks) are app-core's
//! `posts`. Nothing here sends anything anywhere.

use app_core::natural_cmp;
use app_core::posts::checks::{Finding, FindingKind};
use app_core::posts::links::Link;
use app_core::posts::{Day, Post, PostEntry, PostStatus};

use crate::post_plan;
use crate::social;

/// Icons the flow's buttons use (all from the bundled set; a test checks).
pub const ICON_OPEN: &str = "icons/external-link.svg";
pub const ICON_OPEN_ALL: &str = "icons/square-arrow-out-up-right.svg";
pub const ICON_COPY: &str = "icons/copy.svg";
pub const ICON_REPLY: &str = "icons/message-square-reply.svg";
pub const ICON_FILES: &str = "icons/folder-open.svg";
pub const ICON_POSTED: &str = "icons/check.svg";
pub const ICON_CAMPAIGN: &str = "icons/tag.svg";
pub const ICON_ADD: &str = "icons/plus.svg";
pub const ICON_REMOVE: &str = "icons/x.svg";
pub const ICON_CLEAN: &str = "icons/eraser.svg";
pub const ICON_UTM: &str = "icons/link.svg";
pub const ICON_REVIEW: &str = "icons/user-check.svg";
pub const ICON_APPROVE: &str = "icons/badge-check.svg";
pub const ICON_AGAIN: &str = "icons/calendar-plus.svg";
pub const ICON_FINDING: &str = "icons/triangle-alert.svg";
pub const ICON_MENU: &str = "icons/chevron-down.svg";
/// A file of a kind the app has no icon for.
pub const ICON_FILE: &str = "icons/file.svg";

/// What a post open in a Post Draft pane needs to know of the folder and
/// the settings. Made by the shell when the posts are listed; shared.
#[derive(Clone, Debug, Default)]
pub struct PostFacts {
    /// The campaign names used in the folder (see [`campaigns`]).
    pub campaigns: Vec<String>,
    /// Every post of the folder, for the checks.
    pub posts: Vec<PostEntry>,
    /// The setting: a post goes out by hand only after a yes.
    pub need_approval: bool,
}

/// The campaign names the posts use, each once (case aside, the first
/// spelling met), in natural order.
pub fn campaigns(entries: &[PostEntry]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for entry in entries {
        let name = entry.post.campaign.trim();
        if !name.is_empty() && !names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            names.push(name.to_string());
        }
    }
    names.sort_by(|a, b| natural_cmp(a, b));
    names
}

/// Whether a filter by `campaign` keeps `post`: no filter keeps all.
pub fn in_campaign(post: &Post, campaign: Option<&str>) -> bool {
    campaign.is_none_or(|campaign| post.campaign.trim().eq_ignore_ascii_case(campaign.trim()))
}

/// The name a platform shows under: the site's, else its id.
pub fn platform_name(id: &str) -> &str {
    social::SITES
        .iter()
        .find(|site| site.id.eq_ignore_ascii_case(id))
        .map_or(id, |site| site.name)
}

/// Who a tracking mark tells who shared the link: the service that adds
/// it, or the site the link goes to.
pub fn mark_owner(mark: &str, link: &str) -> &'static str {
    let host = link.to_ascii_lowercase();
    match mark.to_ascii_lowercase().as_str() {
        "igshid" | "igsh" => "Instagram",
        "fbclid" => "Facebook",
        "gclid" | "gbraid" | "wbraid" | "dclid" => "Google",
        "msclkid" => "Microsoft",
        "twclid" | "ref_src" | "ref_url" | "s" | "t" => "X",
        "ttclid" => "TikTok",
        "mc_eid" | "mc_cid" => "Mailchimp",
        "_hsenc" | "_hsmi" => "HubSpot",
        _ if host.contains("youtu") => "YouTube",
        _ if host.contains("spotify") => "Spotify",
        _ if host.contains("instagram") => "Instagram",
        _ if host.contains("tiktok") => "TikTok",
        _ => "the site",
    }
}

/// The quiet line under a text whose link carries tracking marks.
pub fn tracking_line(link: &Link) -> String {
    let owner = link
        .marks
        .first()
        .map_or("the site", |mark| mark_owner(mark, &link.link));
    format!("This link carries a mark that tells {owner} who shared it.")
}

/// A finding as one sentence. Dates read short against `today`.
pub fn finding_line(finding: &Finding, today: Day) -> String {
    let on = finding.platform.as_deref().map(platform_name);
    let place = |reply: bool| match (on, reply) {
        (Some(name), true) => format!("{name}, the reply"),
        (Some(name), false) => name.to_string(),
        (None, _) => "The post".to_string(),
    };
    match &finding.kind {
        FindingKind::OverLimit { reply } => format!("{}: over the limit.", place(*reply)),
        FindingKind::NoDate => "No day is set.".to_string(),
        FindingKind::MissingAsset(path) => format!("Not in the folder: {path}"),
        FindingKind::Tracking { link, marks, reply } => {
            let owner = marks.first().map_or("the site", |mark| mark_owner(mark, link));
            format!("{}: a link carries a mark that tells {owner} who shared it.", place(*reply))
        }
        FindingKind::Secret { reply, .. } => {
            format!("{}: a link carries a password, a key or a token.", place(*reply))
        }
        FindingKind::PostedBefore { title, day } => {
            let title = if title.trim().is_empty() { "another post" } else { title.trim() };
            format!(
                "{}: the same text went out on {} ({title}).",
                place(false),
                post_plan::short_date(*day, today)
            )
        }
    }
}

/// The name of a post's review file: its own file name without `.md`.
pub fn review_name(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

/// `Open X`.
pub fn open_label(platform: &str) -> String {
    format!("Open {}", platform_name(platform))
}

/// What the status bar says once composers opened: which, whose text is on
/// the clipboard, and that posting is the user's step.
pub fn opened_note(opened: &[&str], copied: Option<&str>) -> String {
    let names: Vec<&str> = opened.iter().map(|id| platform_name(id)).collect();
    let copied = match copied {
        Some(id) => format!(" The {} text is on the clipboard.", platform_name(id)),
        None => String::new(),
    };
    match names.as_slice() {
        [] => "Nothing to open: choose a platform first.".to_string(),
        [one] => format!("Opened {one}.{copied} Pressing Post there is your step."),
        _ => format!(
            "Opened {}.{copied} Pressing Post on each is your step.",
            names.join(", ")
        ),
    }
}

/// What the status bar says when texts stayed out of their pages' address
/// because a link in them carries a secret.
pub fn secret_note(platforms: &[&str]) -> String {
    let names: Vec<&str> = platforms.iter().map(|id| platform_name(id)).collect();
    format!(
        "A link in the {} text carries a password, a key or a token, so the page opened without the text.",
        names.join(", ")
    )
}

/// Whether going out by hand asks first: the setting is on and the post
/// has no yes (it is not ready).
pub fn asks_first(need_approval: bool, status: PostStatus) -> bool {
    need_approval && status != PostStatus::Ready
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use app_core::RelPath;
    use app_core::posts::links::find_links;

    use super::*;

    fn entry(path: &str, campaign: &str) -> PostEntry {
        PostEntry {
            path: RelPath::new(path).unwrap(),
            post: Post {
                campaign: campaign.into(),
                ..Post::default()
            },
            modified: Some(SystemTime::UNIX_EPOCH),
        }
    }

    #[test]
    fn campaigns_are_listed_once_in_natural_order() {
        let entries = [
            entry("posts/a.md", "Sale 10"),
            entry("posts/b.md", "sale 2"),
            entry("posts/c.md", ""),
            entry("posts/d.md", "SALE 10"),
            entry("posts/e.md", "  冬のキャンペーン "),
        ];
        assert_eq!(campaigns(&entries), ["sale 2", "Sale 10", "冬のキャンペーン"]);
        assert!(in_campaign(&entries[0].post, None));
        assert!(in_campaign(&entries[3].post, Some("sale 10")));
        assert!(!in_campaign(&entries[1].post, Some("Sale 10")));
        assert!(!in_campaign(&entries[2].post, Some("Sale 10")));
    }

    #[test]
    fn a_tracking_line_names_who_the_mark_tells() {
        let line = |text: &str| tracking_line(&find_links(text)[0]);
        assert_eq!(
            line("https://www.instagram.com/p/1/?igshid=abc"),
            "This link carries a mark that tells Instagram who shared it."
        );
        assert_eq!(line("https://youtu.be/a?si=1"), "This link carries a mark that tells YouTube who shared it.");
        assert_eq!(line("https://x.com/a/status/1?s=20"), "This link carries a mark that tells X who shared it.");
        assert_eq!(line("https://example.com/?fbclid=1"), "This link carries a mark that tells Facebook who shared it.");
        assert_eq!(line("https://example.com/?si=1"), "This link carries a mark that tells the site who shared it.");
    }

    #[test]
    fn findings_read_as_sentences() {
        let today = Day::parse("2026-12-03").unwrap();
        let found = |platform: Option<&str>, kind| Finding {
            platform: platform.map(str::to_string),
            kind,
        };
        let lines: Vec<String> = [
            found(Some("x"), FindingKind::OverLimit { reply: false }),
            found(Some("instagram"), FindingKind::OverLimit { reply: true }),
            found(None, FindingKind::NoDate),
            found(None, FindingKind::MissingAsset("media/a.png".into())),
            found(
                Some("threads"),
                FindingKind::Tracking {
                    link: "https://e.com/?igsh=1".into(),
                    marks: vec!["igsh".into()],
                    reply: false,
                },
            ),
            found(
                Some("x"),
                FindingKind::Secret {
                    link: "https://u:p@e.com/".into(),
                    reply: true,
                },
            ),
            found(
                Some("x"),
                FindingKind::PostedBefore {
                    title: "Launch".into(),
                    day: Day::parse("2026-12-01").unwrap(),
                },
            ),
        ]
        .iter()
        .map(|finding| finding_line(finding, today))
        .collect();
        assert_eq!(
            lines,
            [
                "X: over the limit.",
                "Instagram, the reply: over the limit.",
                "No day is set.",
                "Not in the folder: media/a.png",
                "Threads: a link carries a mark that tells Instagram who shared it.",
                "X, the reply: a link carries a password, a key or a token.",
                "X: the same text went out on Dec 1 (Launch).",
            ]
        );
    }

    #[test]
    fn notes_names_and_asking_first() {
        assert_eq!(review_name("posts/sub/冬のセール.md"), "冬のセール");
        assert_eq!(review_name("Launch.md"), "Launch");
        assert_eq!(open_label("x"), "Open X");
        assert_eq!(open_label("youtube"), "Open YouTube");
        assert_eq!(
            opened_note(&["x"], None),
            "Opened X. Pressing Post there is your step."
        );
        assert_eq!(
            opened_note(&["x", "threads", "instagram"], Some("x")),
            "Opened X, Threads, Instagram. The X text is on the clipboard. Pressing Post on each is your step."
        );
        assert!(opened_note(&[], None).starts_with("Nothing to open"));
        assert_eq!(
            secret_note(&["x", "threads"]),
            "A link in the X, Threads text carries a password, a key or a token, so the page opened without the text."
        );
        assert!(asks_first(true, PostStatus::Draft));
        assert!(asks_first(true, PostStatus::Review));
        assert!(!asks_first(true, PostStatus::Ready));
        assert!(!asks_first(false, PostStatus::Draft));
    }

    #[test]
    fn every_icon_is_in_the_bundled_set() {
        use gpui_kit::AssetSource as _;
        for path in [
            ICON_OPEN,
            ICON_OPEN_ALL,
            ICON_COPY,
            ICON_REPLY,
            ICON_FILES,
            ICON_POSTED,
            ICON_CAMPAIGN,
            ICON_ADD,
            ICON_REMOVE,
            ICON_CLEAN,
            ICON_UTM,
            ICON_REVIEW,
            ICON_APPROVE,
            ICON_AGAIN,
            ICON_FINDING,
            ICON_MENU,
            ICON_FILE,
        ] {
            let found = crate::assets::Assets.load(path).ok().flatten();
            assert!(found.is_some(), "no icon at {path}");
        }
    }
}
