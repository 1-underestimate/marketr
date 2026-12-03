//! The Postiz public API's requests and answers as Rust types, with the
//! JSON they turn into and come from. Built from the documentation as read
//! on 2026-12-03 (https://docs.postiz.com/public-api/introduction.md and
//! the pages under it); the tests hold the documentation's own examples.
//!
//! Answers are read leniently: a field that is missing or of another type
//! gets its default, and one bad entry of a list does not lose the others.
//! Paths, as the documentation names them, relative to the base address:
//!
//! | What                | Request                                   |
//! |---------------------|-------------------------------------------|
//! | List the channels   | `GET /integrations`                       |
//! | Upload a file       | `POST /upload` (multipart, field `file`)  |
//! | Create a post       | `POST /posts`                             |
//! | Delete a post       | `DELETE /posts/{id}`                      |
//! | List posts          | `GET /posts?startDate=..&endDate=..`      |

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// `GET /integrations`.
pub const INTEGRATIONS: &str = "/integrations";
/// `POST /upload`.
pub const UPLOAD: &str = "/upload";
/// `POST /posts`, `GET /posts`, `DELETE /posts/{id}`.
pub const POSTS: &str = "/posts";

/// `type` of a new post: published at once, at `date`, or kept as a draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PostType {
    Now,
    Schedule,
    // Part of the API; the app does not make drafts.
    #[allow(dead_code)]
    Draft,
}

/// The body of `POST /posts`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CreatePost {
    #[serde(rename = "type")]
    pub kind: PostType,
    /// UTC, `2024-12-14T10:00:00.000Z`; required even for `now`, which
    /// ignores it.
    pub date: String,
    /// Whether Postiz shortens the links: never, the user's links stay.
    #[serde(rename = "shortLink")]
    pub short_link: bool,
    pub tags: Vec<Tag>,
    pub posts: Vec<PostItem>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub value: String,
    pub label: String,
}

/// One channel's part of a new post.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PostItem {
    pub integration: IntegrationRef,
    /// The post, then its replies (a thread), in order.
    pub value: Vec<PostContent>,
    /// The platform's own settings; `__type` names the platform.
    pub settings: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IntegrationRef {
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PostContent {
    pub content: String,
    pub image: Vec<Media>,
}

/// An uploaded file as a post refers to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Media {
    pub id: String,
    pub path: String,
}

/// One entry of the answer to `POST /posts`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Created {
    #[serde(rename = "postId")]
    pub post_id: String,
    /// The channel's id.
    pub integration: String,
}

/// A channel as `GET /integrations` lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Integration {
    pub id: String,
    pub name: String,
    /// The platform: `x`, `instagram-standalone`, `youtube`, ...
    pub identifier: String,
    pub picture: Option<String>,
    pub disabled: bool,
    /// The account's handle.
    pub profile: Option<String>,
}

/// The answer to `POST /upload`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct MediaFile {
    pub id: String,
    pub path: String,
    pub name: Option<String>,
    /// `ready`, or `processing` while Postiz adjusts the file.
    pub status: Option<String>,
}

/// The answer to `GET /posts`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct PostsAnswer {
    pub posts: Vec<Value>,
}

/// A post as `GET /posts` lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ListedPost {
    pub id: String,
    #[serde(rename = "publishDate")]
    pub publish_date: Option<String>,
    /// `QUEUE`, `PUBLISHED`, `ERROR` or `DRAFT`.
    pub state: Option<String>,
    /// What the platform said when it refused the post.
    pub error: Option<String>,
    #[serde(rename = "releaseURL")]
    pub release_url: Option<String>,
    pub integration: Option<ListedIntegration>,
}

/// The channel of a listed post.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ListedIntegration {
    pub id: String,
    pub name: String,
    #[serde(rename = "providerIdentifier")]
    pub provider_identifier: String,
}

/// The answer to `DELETE /posts/{id}`. The app needs only its status; kept
/// with the others the documentation shows.
#[allow(dead_code)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Deleted {
    pub id: String,
}

/// The entries of a JSON list that read as `T`; anything else is skipped.
pub fn lenient_list<T: for<'de> Deserialize<'de>>(body: &str) -> Result<Vec<T>, String> {
    let values: Vec<Value> = serde_json::from_str(body).map_err(|_| "the answer is not a list".to_string())?;
    Ok(values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

/// The channels in the answer to `GET /integrations`.
pub fn read_integrations(body: &str) -> Result<Vec<Integration>, String> {
    Ok(lenient_list::<Integration>(body)?
        .into_iter()
        .filter(|integration| !integration.id.trim().is_empty())
        .collect())
}

/// The answer to `POST /posts`.
pub fn read_created(body: &str) -> Result<Vec<Created>, String> {
    Ok(lenient_list::<Created>(body)?
        .into_iter()
        .filter(|created| !created.post_id.trim().is_empty())
        .collect())
}

/// The answer to `POST /upload`.
pub fn read_media(body: &str) -> Result<MediaFile, String> {
    let media: MediaFile = serde_json::from_str(body).map_err(|_| "the answer is not a file".to_string())?;
    if media.id.trim().is_empty() || media.path.trim().is_empty() {
        return Err("the answer names no file".to_string());
    }
    Ok(media)
}

/// The posts in the answer to `GET /posts`.
pub fn read_posts(body: &str) -> Result<Vec<ListedPost>, String> {
    let refused = || "the answer is not a list of posts".to_string();
    let value: Value = serde_json::from_str(body).map_err(|_| refused())?;
    if !value.get("posts").is_some_and(Value::is_array) {
        return Err(refused());
    }
    let answer: PostsAnswer = serde_json::from_value(value).map_err(|_| refused())?;
    Ok(answer
        .posts
        .into_iter()
        .filter_map(|value| serde_json::from_value::<ListedPost>(value).ok())
        .filter(|post| !post.id.trim().is_empty())
        .collect())
}

/// What an error answer says, for the user: its `message` (or `error`, or
/// the text itself), on one line, without control characters, cut short.
pub fn error_message(body: &str) -> String {
    const MAX: usize = 300;
    let from_json = serde_json::from_str::<Value>(body).ok().and_then(|value| {
        let pick = |value: &Value| -> Option<String> {
            match value {
                Value::String(text) => Some(text.clone()),
                Value::Array(items) => Some(
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect::<Vec<_>>()
                        .join("; "),
                ),
                _ => None,
            }
        };
        ["message", "error", "msg"]
            .iter()
            .find_map(|key| value.get(*key).and_then(pick))
    });
    let text = from_json.unwrap_or_else(|| body.to_string());
    let line: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    if line.chars().count() > MAX {
        let cut: String = line.chars().take(MAX).collect();
        format!("{cut}...")
    } else {
        line
    }
}
