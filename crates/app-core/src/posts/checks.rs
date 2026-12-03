//! What to look at before a post goes out. The findings inform; nothing
//! here stops a post. Pure: the caller says which files exist, what day it
//! is and which other posts there are.

use super::count;
use super::links::find_links;
use super::{Day, Post, PostStatus};

/// How far back a post with the same text counts as a repeat, in days.
pub const REPEAT_DAYS: i64 = 30;

/// Something to look at before a post goes out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The platform it is about; `None` for the whole post.
    pub platform: Option<String>,
    pub kind: FindingKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FindingKind {
    /// The text (or with `reply`, the first reply) is longer than the
    /// platform allows, or has more hashtags.
    OverLimit { reply: bool },
    /// The post has no day.
    NoDate,
    /// A file of the post is not in the folder (moved, renamed or deleted).
    MissingAsset(String),
    /// A link carries marks a share button added; `link` is as written.
    Tracking { link: String, marks: Vec<String>, reply: bool },
    /// A link carries a user name and password, a key or a token.
    Secret { link: String, reply: bool },
    /// The same text went out on the same platform not long ago.
    PostedBefore { title: String, day: Day },
}

/// The findings for `post`, platform by platform in the post's order, then
/// those about the whole post. `exists` says whether a path inside the
/// folder is a file there; `others` are the folder's other posts (not this
/// one); `today` is the user's day, which a post without a day of its own
/// is measured from.
pub fn check(post: &Post, today: Day, exists: &dyn Fn(&str) -> bool, others: &[&Post]) -> Vec<Finding> {
    let mut out = Vec::new();
    let day = post.date.unwrap_or(today);
    for platform in &post.platforms {
        let id = platform.as_str();
        let found = |kind| Finding {
            platform: Some(platform.clone()),
            kind,
        };
        let text = post.text_for(id);
        let reply = post.reply(id).map(str::trim).filter(|reply| !reply.is_empty());
        for (part, is_reply) in [(Some(text), false), (reply, true)] {
            let Some(part) = part else {
                continue;
            };
            if count::count(id, part).is_over() {
                out.push(found(FindingKind::OverLimit { reply: is_reply }));
            }
            for link in find_links(part) {
                if !link.marks.is_empty() {
                    out.push(found(FindingKind::Tracking {
                        link: link.link.clone(),
                        marks: link.marks.clone(),
                        reply: is_reply,
                    }));
                }
                if link.secret {
                    out.push(found(FindingKind::Secret {
                        link: link.link,
                        reply: is_reply,
                    }));
                }
            }
        }
        if let Some(earlier) = posted_before(id, text, day, others) {
            out.push(found(FindingKind::PostedBefore {
                title: earlier.title.clone(),
                day: earlier.date.unwrap_or(day),
            }));
        }
    }
    if post.date.is_none() {
        out.push(Finding {
            platform: None,
            kind: FindingKind::NoDate,
        });
    }
    for asset in &post.assets {
        if !exists(asset) {
            out.push(Finding {
                platform: None,
                kind: FindingKind::MissingAsset(asset.clone()),
            });
        }
    }
    out
}

/// The latest other post that went out on `platform` with the same text
/// (white space aside) in the [`REPEAT_DAYS`] up to `day`.
fn posted_before<'a>(platform: &str, text: &str, day: Day, others: &[&'a Post]) -> Option<&'a Post> {
    let text = same_form(text);
    if text.is_empty() {
        return None;
    }
    let from = day.add_days(-REPEAT_DAYS)?;
    others
        .iter()
        .filter(|other| other.status == PostStatus::Posted && other.has_platform(platform))
        .filter(|other| other.date.is_some_and(|posted| (from..=day).contains(&posted)))
        .filter(|other| same_form(other.text_for(platform)) == text)
        .max_by_key(|other| other.date)
        .copied()
}

/// A text with its runs of white space as one space, for comparing.
fn same_form(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
