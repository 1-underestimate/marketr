//! Posting through the user's own Postiz, worked out without a window or a
//! network: what goes to which channel, when, with what settings, how many
//! requests that takes, and what came back.
//!
//! Postiz (https://postiz.com) is a scheduling service the user runs or
//! subscribes to. It holds the connections to the platforms and keeps the
//! schedule; the app hands it a post, only when the user pressed a button
//! for it and confirmed what goes where and when. The app never drives a
//! web page and never talks to a platform itself. The user's address and
//! key are theirs: the key lives in the Windows Credential Manager (`key`)
//! and in no file, log line or error text.
//!
//! The service is reached through [`Postiz`]: `http` is the real one
//! (WinHTTP), tests use a fake. Everything here is plain data in, plain data
//! out: per channel, accepted with an id, or refused with the service's
//! message. Built from the Postiz public API documentation as read on
//! 2026-12-03 (see `api`).

pub mod api;
#[cfg(windows)]
pub mod http;
pub mod key;

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use app_core::posts::{Day, Post, count};
use chrono::{DateTime, Local, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use serde_json::{Map, Value, json};

use crate::social;
use api::{CreatePost, IntegrationRef, ListedPost, Media, PostContent, PostItem, PostType};

/// Requests Postiz takes in an hour, counted here so the app does not send
/// one it would refuse. The documentation gives two figures: 90 (100 on
/// the cloud) for creating posts only, on its overview page, and "30
/// requests per hour" on every endpoint's page. The lower one, for every
/// request, is the one that is never wrong.
pub const REQUESTS_PER_HOUR: usize = 30;
/// Longest time a request may take.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest time an upload may take.
pub const UPLOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// Biggest answer read; a bigger one is refused.
pub const MAX_ANSWER_BYTES: usize = 4 * 1024 * 1024;
/// Biggest file uploaded.
pub const MAX_UPLOAD_BYTES: u64 = 1024 * 1024 * 1024;
/// The address of Postiz's cloud, as the documentation gives it. A
/// self-hosted Postiz has no one address: the API reference writes it as
/// `https://<your domain>/api/public/v1` (read 2026-12-04), and the guide's
/// Postiz page says how to find it.
pub const CLOUD_ADDRESS: &str = "https://api.postiz.com/public/v1";

// --- The key ----------------------------------------------------------------

/// The user's Postiz API key, in memory only while it is needed. It prints
/// as `***`, has no `Display` and no `Serialize`, and its bytes are zeroed
/// when it goes.
pub struct ApiKey(String);

impl ApiKey {
    /// `None` for an empty key. Spaces around it are dropped.
    pub fn new(key: impl Into<String>) -> Option<ApiKey> {
        let mut key = key.into();
        let trimmed = key.trim().to_string();
        zero(&mut key);
        (!trimmed.is_empty()).then_some(ApiKey(trimmed))
    }

    /// The key itself, for the `Authorization` header and the credential.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(***)")
    }
}

impl Drop for ApiKey {
    fn drop(&mut self) {
        zero(&mut self.0);
    }
}

/// Overwrites a string's bytes with zeros.
fn zero(text: &mut String) {
    // Zero bytes are valid UTF-8, so the string stays a string.
    // SAFETY: only ASCII NUL bytes are written.
    unsafe { text.as_bytes_mut() }.fill(0);
    text.clear();
}

// --- The address --------------------------------------------------------------

/// A Postiz address the app will talk to: `https://` anywhere, `http://`
/// only to this machine (a self-hosted Postiz on it). Without a trailing
/// slash, so paths are appended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    /// `/public/v1`, `/api/public/v1`, or empty.
    pub base_path: String,
}

impl Address {
    /// Reads what the user typed. Says in plain words what is wrong.
    pub fn parse(text: &str) -> Result<Address, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Enter your Postiz address.".to_string());
        }
        let (secure, rest) = if let Some(rest) = strip_prefix_ignore_case(text, "https://") {
            (true, rest)
        } else if let Some(rest) = strip_prefix_ignore_case(text, "http://") {
            (false, rest)
        } else {
            return Err("The address starts with https:// (or http:// for a Postiz on this computer).".to_string());
        };
        if rest.contains(['?', '#', '@', '\\']) || rest.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("The address has characters an address cannot have.".to_string());
        }
        let (authority, path) = match rest.find('/') {
            Some(at) => (&rest[..at], &rest[at..]),
            None => (rest, ""),
        };
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) if !host.contains(']') || host.ends_with(']') => {
                let port: u16 = port.parse().map_err(|_| "The port in the address is not a number.".to_string())?;
                if port == 0 {
                    return Err("The port in the address is not a number.".to_string());
                }
                (host, port)
            }
            _ => (authority, if secure { 443 } else { 80 }),
        };
        let host = host.to_ascii_lowercase();
        let valid_host = !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':'));
        if !valid_host {
            return Err("The address has no host name.".to_string());
        }
        if !secure && !is_this_machine(&host) {
            return Err("Use https:// for a Postiz on another computer. Only localhost may use http://.".to_string());
        }
        let base_path = path.trim_end_matches('/').to_string();
        Ok(Address {
            secure,
            host,
            port,
            base_path,
        })
    }

    /// The path of `endpoint` (`/posts`) under this address.
    pub fn path(&self, endpoint: &str) -> String {
        format!("{}{endpoint}", self.base_path)
    }

    /// As the user would type it.
    pub fn display(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        let default = if self.secure { 443 } else { 80 };
        if self.port == default {
            format!("{scheme}://{}{}", self.host, self.base_path)
        } else {
            format!("{scheme}://{}:{}{}", self.host, self.port, self.base_path)
        }
    }
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

/// `localhost` and the loopback addresses.
fn is_this_machine(host: &str) -> bool {
    host == "localhost" || host == "127.0.0.1" || host == "[::1]"
}

// --- What went wrong ------------------------------------------------------------

/// Why a request did not get its answer, in words for the user: what
/// failed and what to check. Never holds the key: the client takes it out
/// of anything it puts here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiError {
    /// Not on Windows: there is no client and no credential store.
    #[cfg_attr(windows, allow(dead_code))]
    NotAvailable,
    /// No key is saved.
    NoKey,
    BadAddress(String),
    /// No connection: the name, the network, a time-out, the certificate.
    Network(String),
    /// The service answered with an error.
    Status { code: u16, message: String },
    /// The service answered with a redirect, which the app does not follow.
    Redirect(String),
    /// The answer was bigger than [`MAX_ANSWER_BYTES`].
    TooLarge,
    /// The answer could not be read.
    BadAnswer(String),
    /// A file to upload could not be read.
    File(String),
}

impl ApiError {
    /// The service says there is no such thing (or not any more).
    pub fn is_not_found(&self) -> bool {
        matches!(self, ApiError::Status { code: 404, .. })
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::NotAvailable => f.write_str("Posting through Postiz is not available on this system."),
            ApiError::NoKey => f.write_str("No Postiz key is saved. Add it in Settings, under Posting."),
            ApiError::BadAddress(why) => write!(f, "The Postiz address is not usable. {why}"),
            ApiError::Network(why) => write!(f, "Could not reach Postiz: {why} Check the address and your connection."),
            ApiError::Status { code: 401, .. } => {
                f.write_str("Postiz did not accept the key (401). Check the key in Postiz's settings and save it again.")
            }
            ApiError::Status { code: 403, message } => {
                write!(f, "Postiz refused: this key may not do that (403). {message}")
            }
            ApiError::Status { code: 404, message } => write!(
                f,
                "Postiz has no such thing here (404). Check that the address ends where the API is (/public/v1 on the cloud, /api/public/v1 self-hosted). {message}"
            ),
            ApiError::Status { code: 413, .. } => f.write_str("Postiz refused: the request is too big (413)."),
            ApiError::Status { code: 429, .. } => {
                f.write_str("Postiz says too many requests this hour (429). Try again later.")
            }
            ApiError::Status { code, message } if *code >= 500 => {
                write!(f, "Postiz had a problem ({code}). Try again in a while. {message}")
            }
            ApiError::Status { code, message } => write!(f, "Postiz refused ({code}). {message}"),
            ApiError::Redirect(to) => write!(
                f,
                "Postiz answered with a redirect to {to}, which the app does not follow. Use that address in Settings if it is yours."
            ),
            ApiError::TooLarge => f.write_str("Postiz's answer was too big to read."),
            ApiError::BadAnswer(why) => write!(f, "Postiz's answer could not be read: {why}. Check the address."),
            ApiError::File(why) => write!(f, "A file could not be read: {why}"),
        }
    }
}

// --- The service -----------------------------------------------------------------

/// What the app asks of Postiz. Each call is one request and blocks: call
/// it off the UI thread.
pub trait Postiz {
    fn channels(&self) -> Result<Vec<Channel>, ApiError>;
    fn upload(&self, file: &std::path::Path) -> Result<Media, ApiError>;
    fn create(&self, post: &CreatePost) -> Result<Vec<api::Created>, ApiError>;
    fn delete(&self, id: &str) -> Result<(), ApiError>;
    /// The posts from `start` to `end` (UTC, as the API writes dates).
    fn posts(&self, start: &str, end: &str) -> Result<Vec<ListedPost>, ApiError>;
}

// --- Channels ---------------------------------------------------------------------

/// An account connected in Postiz: a "channel" in its screens, an
/// "integration" in its API.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub name: String,
    /// Postiz's name of the platform: `x`, `instagram-standalone`, ...
    pub identifier: String,
    pub profile: Option<String>,
    pub disabled: bool,
}

impl Channel {
    pub fn from_api(integration: api::Integration) -> Channel {
        let clean = |text: &str| -> String { text.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string() };
        Channel {
            id: integration.id.trim().to_string(),
            name: clean(&integration.name),
            identifier: clean(&integration.identifier).to_ascii_lowercase(),
            profile: integration.profile.as_deref().map(clean).filter(|profile| !profile.is_empty()),
            disabled: integration.disabled,
        }
    }

    /// The app's platform id, when the app knows the platform.
    pub fn platform(&self) -> Option<&'static str> {
        platform_of(&self.identifier)
    }

    /// As lists show it: `Nevo David (@nevodavid)`, or the name alone.
    pub fn label(&self) -> String {
        let name = if self.name.is_empty() { self.identifier.as_str() } else { self.name.as_str() };
        match &self.profile {
            Some(profile) if !profile.eq_ignore_ascii_case(name) => format!("{name} (@{})", profile.trim_start_matches('@')),
            _ => name.to_string(),
        }
    }

    /// The platform's name: the app's for a platform it knows, else as
    /// Postiz's documentation names it, else Postiz's identifier.
    pub fn platform_name(&self) -> String {
        match self.platform().and_then(social::site) {
            Some(site) => site.name.to_string(),
            None => postiz_name(&self.identifier).unwrap_or(&self.identifier).to_string(),
        }
    }
}

/// A platform's name as the Postiz documentation's list of platforms
/// writes it.
fn postiz_name(identifier: &str) -> Option<&'static str> {
    Some(match identifier {
        "linkedin" => "LinkedIn",
        "linkedin-page" => "LinkedIn Page",
        "facebook" => "Facebook",
        "bluesky" => "Bluesky",
        "mastodon" => "Mastodon",
        "warpcast" => "Warpcast",
        "nostr" => "Nostr",
        "vk" => "VK",
        "reddit" => "Reddit",
        "lemmy" => "Lemmy",
        "discord" => "Discord",
        "slack" => "Slack",
        "telegram" => "Telegram",
        "kick" => "Kick",
        "twitch" => "Twitch",
        "pinterest" => "Pinterest",
        "dribbble" => "Dribbble",
        "medium" => "Medium",
        "devto" => "Dev.to",
        "hashnode" => "Hashnode",
        "wordpress" => "WordPress",
        "gmb" => "Google My Business",
        "listmonk" => "Listmonk",
        _ => return None,
    })
}

/// The app's platform id for a Postiz platform name.
pub fn platform_of(identifier: &str) -> Option<&'static str> {
    match identifier {
        "x" => Some("x"),
        "instagram" | "instagram-standalone" => Some("instagram"),
        "tiktok" => Some("tiktok"),
        "threads" => Some("threads"),
        "youtube" => Some("youtube"),
        _ => None,
    }
}

/// The channels as listed: by platform name, then by name.
pub fn sorted(mut channels: Vec<Channel>) -> Vec<Channel> {
    channels.sort_by(|a, b| {
        a.platform_name()
            .to_lowercase()
            .cmp(&b.platform_name().to_lowercase())
            .then_with(|| a.label().to_lowercase().cmp(&b.label().to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    channels
}

/// The channels a platform can post to: not disabled, by name.
pub fn channels_for<'a>(channels: &'a [Channel], platform: &str) -> Vec<&'a Channel> {
    let mut found: Vec<&Channel> = channels
        .iter()
        .filter(|channel| !channel.disabled && channel.platform() == Some(platform))
        .collect();
    found.sort_by(|a, b| a.label().to_lowercase().cmp(&b.label().to_lowercase()).then_with(|| a.id.cmp(&b.id)));
    found
}

/// Channels of platforms the app does not know, listed under their own
/// names; they can still be chosen.
pub fn other_channels(channels: &[Channel]) -> Vec<&Channel> {
    channels
        .iter()
        .filter(|channel| !channel.disabled && channel.platform().is_none())
        .collect()
}

// --- What goes where ----------------------------------------------------------

/// The user's choices for one post, kept while the app runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picks {
    /// Where a platform has several channels: the one it posts to, by
    /// platform id. Without a pick, the first by name.
    pub channel: BTreeMap<String, String>,
    /// Channels of platforms the app does not know, chosen for this post.
    pub extra: Vec<String>,
}

/// A channel the post goes to, with what it gets.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub channel: Channel,
    /// The app's platform, when it knows it.
    pub platform: Option<&'static str>,
    /// What the post says there, as it goes out.
    pub text: String,
    /// The platform's settings (`__type` and what it requires).
    pub settings: Map<String, Value>,
    /// Settings the app filled, as the confirmation names them.
    pub filled: Vec<String>,
    /// Whether the first reply goes along.
    pub reply: bool,
}

/// A platform or channel the post does not go to, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub name: String,
    pub reason: String,
}

/// What a press of Post now or Schedule sends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub targets: Vec<Target>,
    pub left_out: Vec<LeftOut>,
    /// Uploaded once, used by every channel.
    pub files: Vec<PathBuf>,
    pub first_reply: Option<String>,
}

impl Plan {
    /// Requests the send takes: an upload per file and a post per channel
    /// (each channel is its own post, so one refusal does not stop the
    /// others).
    pub fn requests(&self) -> usize {
        if self.targets.is_empty() { 0 } else { self.files.len() + self.targets.len() }
    }
}

/// Settings the app can never fill, by platform: what Postiz requires and
/// the post file does not say. Such a channel is not sent to.
const NEEDS_OPTIONS: &str = "Needs options set in Postiz";

/// Platforms that take no post without a picture or a video.
fn needs_media(identifier: &str) -> bool {
    matches!(
        identifier,
        "instagram" | "instagram-standalone" | "tiktok" | "youtube" | "pinterest" | "dribbble"
    )
}

/// Platforms whose thread takes a first reply as Postiz's second value.
fn takes_reply(identifier: &str) -> bool {
    matches!(identifier, "x" | "threads" | "bluesky" | "mastodon")
}

/// The settings a channel's platform requires, filled from the post, or
/// why they cannot be. From the provider pages of the documentation
/// (https://docs.postiz.com/public-api/providers/x.md and the pages beside
/// it), read 2026-12-03. A privacy setting is never guessed.
///
/// Returns the settings and the names of what was filled.
pub fn settings_for(identifier: &str, text: &str) -> Result<(Map<String, Value>, Vec<String>), String> {
    let only_type = || -> Map<String, Value> {
        let mut map = Map::new();
        map.insert("__type".into(), Value::String(identifier.to_string()));
        map
    };
    match identifier {
        // Only `__type` is required.
        "threads" | "bluesky" | "mastodon" | "telegram" | "nostr" | "vk" | "kick" | "linkedin" | "linkedin-page"
        | "facebook" | "warpcast" | "gmb" => Ok((only_type(), Vec::new())),
        // `who_can_reply_post` is required: everyone, as X itself and
        // Postiz's own composer start. Not a privacy setting: the post is
        // public on X either way. Shown in the confirmation.
        "x" => {
            let mut map = only_type();
            map.insert("who_can_reply_post".into(), json!("everyone"));
            Ok((map, vec!["Replies: everyone".to_string()]))
        }
        // The title is the first line (as the counting rule has it), but
        // the visibility is the user's to choose.
        "youtube" => {
            let title = text.lines().next().unwrap_or_default().trim();
            if title.chars().count() < 2 {
                return Err(format!("{NEEDS_OPTIONS}: a title (the first line, 2 to 100 characters) and the visibility"));
            }
            Err(format!("{NEEDS_OPTIONS}: the visibility (public, unlisted or private)"))
        }
        "tiktok" => Err(format!("{NEEDS_OPTIONS}: who can watch, and duets, stitches and comments")),
        "instagram" | "instagram-standalone" => Err(format!("{NEEDS_OPTIONS}: post or story")),
        "reddit" | "lemmy" => Err(format!("{NEEDS_OPTIONS}: the community and a title")),
        "pinterest" => Err(format!("{NEEDS_OPTIONS}: the board")),
        "discord" | "slack" => Err(format!("{NEEDS_OPTIONS}: the channel")),
        "dribbble" | "devto" | "medium" | "hashnode" | "wordpress" => Err(format!("{NEEDS_OPTIONS}: a title and more")),
        _ => Err(format!("{NEEDS_OPTIONS}: settings this app does not know")),
    }
}

/// What the post sends, to which channels, with what left out and why.
/// `files` are uploaded once for every channel; `first_reply` goes as the
/// second part of a thread where the platform has threads.
pub fn plan(post: &Post, files: &[PathBuf], first_reply: Option<&str>, channels: &[Channel], picks: &Picks) -> Plan {
    let first_reply = first_reply.map(str::trim).filter(|reply| !reply.is_empty()).map(str::to_string);
    let mut out = Plan {
        targets: Vec::new(),
        left_out: Vec::new(),
        files: files.to_vec(),
        first_reply: first_reply.clone(),
    };
    for platform in &post.platforms {
        let Some(site) = social::site(&platform.to_ascii_lowercase()) else {
            out.left_out.push(LeftOut {
                name: platform.clone(),
                reason: "This app does not know this platform".to_string(),
            });
            continue;
        };
        let options = channels_for(channels, site.id);
        let Some(first) = options.first() else {
            out.left_out.push(LeftOut {
                name: site.name.to_string(),
                reason: "No channel for it in Postiz".to_string(),
            });
            continue;
        };
        let chosen = picks
            .channel
            .get(site.id)
            .and_then(|id| options.iter().find(|channel| &channel.id == id))
            .unwrap_or(first);
        out.push(chosen, Some(site.id), post.text_for(site.id));
    }
    for id in &picks.extra {
        if let Some(channel) = other_channels(channels).into_iter().find(|channel| &channel.id == id)
            && !out.targets.iter().any(|target| target.channel.id == channel.id)
        {
            out.push(channel, None, trim_text(&post.base));
        }
    }
    out
}

impl Plan {
    fn push(&mut self, channel: &Channel, platform: Option<&'static str>, text: &str) {
        let name = format!("{}: {}", channel.platform_name(), channel.label());
        let leave = |reason: String| LeftOut { name: name.clone(), reason };
        if text.trim().is_empty() && self.files.is_empty() {
            self.left_out.push(leave("Nothing to post: the text is empty".to_string()));
            return;
        }
        if needs_media(&channel.identifier) && self.files.is_empty() {
            self.left_out.push(leave("Needs a picture or a video".to_string()));
            return;
        }
        match settings_for(&channel.identifier, text) {
            Ok((settings, filled)) => self.targets.push(Target {
                channel: channel.clone(),
                platform,
                text: text.to_string(),
                settings,
                filled,
                reply: self.first_reply.is_some() && takes_reply(&channel.identifier),
            }),
            Err(reason) => self.left_out.push(leave(reason)),
        }
    }
}

/// The plan that schedules again what went to `old` (post ids): the same
/// channels, as Postiz lists them for those posts, and no others. `None`
/// when Postiz does not list one of them (it cannot be moved as it was).
pub fn replan(
    post: &Post,
    files: &[PathBuf],
    first_reply: Option<&str>,
    channels: &[Channel],
    old: &[String],
    listed: &[ListedPost],
) -> Option<Plan> {
    let mut ids: Vec<String> = Vec::new();
    for id in old {
        let channel = listed.iter().find(|post| &post.id == id)?.integration.as_ref()?.id.clone();
        if !ids.contains(&channel) {
            ids.push(channel);
        }
    }
    let mut picks = Picks::default();
    for id in &ids {
        let channel = channels.iter().find(|channel| &channel.id == id)?;
        match channel.platform() {
            Some(platform) => {
                picks.channel.insert(platform.to_string(), id.clone());
            }
            None => picks.extra.push(id.clone()),
        }
    }
    let mut plan = plan(post, files, first_reply, channels, &picks);
    plan.targets.retain(|target| ids.contains(&target.channel.id));
    plan.left_out.clear();
    // A channel the post no longer goes to (its platform switched off, or
    // its settings no longer fillable): not moved as it was.
    (plan.targets.len() == ids.len()).then_some(plan)
}

/// `text` without blank lines before it and white space after it.
fn trim_text(text: &str) -> &str {
    text.trim_start_matches(['\n', '\r']).trim_end()
}

// --- When ----------------------------------------------------------------------------

/// When a post goes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Now,
    /// At this moment; shown on the user's clock.
    At(DateTime<Utc>),
}

impl When {
    pub fn post_type(self) -> PostType {
        match self {
            When::Now => PostType::Now,
            When::At(_) => PostType::Schedule,
        }
    }

    /// The `date` of the request: the moment, or now (which `now` posts
    /// ignore but the API requires).
    pub fn api_date(self, now: DateTime<Utc>) -> String {
        let at = match self {
            When::Now => now,
            When::At(at) => at,
        };
        api_time(at)
    }
}

/// A moment as the API writes it: `2024-12-14T10:00:00.000Z`.
pub fn api_time(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// A moment as the post file keeps it: the user's clock with its offset,
/// `2026-12-05T10:00:00+09:00`.
pub fn file_time<Tz: TimeZone>(at: DateTime<Utc>, zone: &Tz) -> String
where
    Tz::Offset: fmt::Display,
{
    at.with_timezone(zone).format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

/// A time the file keeps, read back; `None` for anything else.
pub fn read_file_time(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim();
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|at| at.with_timezone(&Utc))
        .or_else(|| {
            // Without an offset, as a person might type it: the user's clock.
            let naive = NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
                .or_else(|_| NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M"))
                .ok()?;
            Local.from_local_datetime(&naive).earliest().map(|at| at.with_timezone(&Utc))
        })
}

/// `10:00`, `9:30`, `21:05` read as a time of day.
pub fn parse_clock(text: &str) -> Option<NaiveTime> {
    let (hours, minutes) = text.trim().split_once(':')?;
    let (hours, minutes): (u32, u32) = (hours.trim().parse().ok()?, minutes.trim().parse().ok()?);
    (minutes < 60).then(|| NaiveTime::from_hms_opt(hours, minutes, 0))?
}

/// The moment `day` at `time` on the clock of `zone` is, if it is after
/// `now`. Says in plain words why not: a time the clock skips (daylight
/// saving), or one already past. Of a time the clock passes twice, the
/// first.
pub fn schedule_at<Tz: TimeZone>(day: Day, time: NaiveTime, zone: &Tz, now: DateTime<Utc>) -> Result<DateTime<Utc>, String> {
    let date = NaiveDate::from_ymd_opt(day.year(), day.month(), day.day()).ok_or("That day does not exist.")?;
    let local = date.and_time(time);
    let at = match zone.from_local_datetime(&local) {
        LocalResult::Single(at) => at,
        LocalResult::Ambiguous(first, _) => first,
        LocalResult::None => return Err("That time does not exist on your clock (it is skipped for daylight saving).".to_string()),
    }
    .with_timezone(&Utc);
    if at <= now {
        return Err("That time has passed. Choose a later one.".to_string());
    }
    Ok(at)
}

/// A moment on the user's clock as the app says it: `Dec 5, 10:00`, with
/// the year when it is not this one.
pub fn say_time<Tz: TimeZone>(at: DateTime<Utc>, zone: &Tz, now: DateTime<Utc>) -> String {
    use chrono::Datelike as _;
    let local = at.with_timezone(zone).naive_local();
    let this_year = now.with_timezone(zone).naive_local().year();
    let day = Day::new(local.year(), local.month(), local.day());
    let date = match day {
        Some(day) => {
            let today = Day::new(this_year, 1, 1).unwrap_or(day);
            crate::post_plan::short_date(day, today)
        }
        None => local.format("%Y-%m-%d").to_string(),
    };
    format!("{date}, {}", local.format("%H:%M"))
}

// --- How many requests --------------------------------------------------------

/// The requests made in the last hour, to keep under Postiz's limit.
#[derive(Clone, Debug)]
pub struct RateLimit {
    per_hour: usize,
    made: VecDeque<SystemTime>,
}

impl Default for RateLimit {
    fn default() -> Self {
        RateLimit::new(REQUESTS_PER_HOUR)
    }
}

const HOUR: Duration = Duration::from_secs(3600);

impl RateLimit {
    pub fn new(per_hour: usize) -> RateLimit {
        RateLimit {
            per_hour: per_hour.max(1),
            made: VecDeque::new(),
        }
    }

    fn forget_old(&mut self, now: SystemTime) {
        while let Some(first) = self.made.front() {
            match now.duration_since(*first) {
                Ok(age) if age >= HOUR => {
                    self.made.pop_front();
                }
                // A clock set back: the entry stays until an hour passes.
                _ => break,
            }
        }
    }

    /// Whether `needed` requests can be made at `now`; if not, the moment
    /// they can (`None` when they never can in one hour).
    pub fn check(&mut self, now: SystemTime, needed: usize) -> Result<(), Option<SystemTime>> {
        self.forget_old(now);
        if needed > self.per_hour {
            return Err(None);
        }
        let room = self.per_hour - self.made.len().min(self.per_hour);
        if needed <= room {
            return Ok(());
        }
        // The oldest that must age out first.
        let must_go = needed - room;
        let at = self.made.get(must_go - 1).map(|made| *made + HOUR);
        Err(at)
    }

    /// Counts `n` requests made at `now`.
    pub fn record(&mut self, now: SystemTime, n: usize) {
        self.forget_old(now);
        for _ in 0..n {
            self.made.push_back(now);
        }
    }

    /// What the user reads when `needed` requests cannot be made now.
    pub fn message(&self, needed: usize, next: Option<SystemTime>) -> String {
        match next {
            Some(at) => {
                let at: DateTime<Local> = at.into();
                format!(
                    "Postiz allows {} requests an hour; next one at {}.",
                    self.per_hour,
                    at.format("%H:%M")
                )
            }
            None => format!(
                "This needs {needed} requests and Postiz allows {} an hour. Send to fewer channels at a time.",
                self.per_hour
            ),
        }
    }
}

// --- Sending -------------------------------------------------------------------------

/// What happened at one channel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub channel: Channel,
    /// Accepted with this post id, or refused with what the service said.
    pub result: Result<String, String>,
}

/// What a send did, channel by channel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub outcomes: Vec<Outcome>,
}

impl Report {
    pub fn accepted(&self) -> Vec<String> {
        self.outcomes
            .iter()
            .filter_map(|outcome| outcome.result.as_ref().ok().cloned())
            .collect()
    }

    pub fn refused(&self) -> Vec<&Outcome> {
        self.outcomes.iter().filter(|outcome| outcome.result.is_err()).collect()
    }
}

/// The body that creates the post for `target`.
pub fn request_for(target: &Target, media: &[Media], first_reply: Option<&str>, when: When, now: DateTime<Utc>) -> CreatePost {
    let mut value = vec![PostContent {
        content: target.text.clone(),
        image: media.to_vec(),
    }];
    if target.reply
        && let Some(reply) = first_reply
    {
        value.push(PostContent {
            content: reply.to_string(),
            image: Vec::new(),
        });
    }
    CreatePost {
        kind: when.post_type(),
        date: when.api_date(now),
        short_link: false,
        tags: Vec::new(),
        posts: vec![PostItem {
            integration: IntegrationRef {
                id: target.channel.id.clone(),
            },
            value,
            settings: target.settings.clone(),
        }],
    }
}

/// Sends the plan: the files once, then one post per channel. A file that
/// cannot be uploaded stops the send before any post is made.
pub fn send(api: &dyn Postiz, plan: &Plan, when: When, now: DateTime<Utc>) -> Report {
    let mut media = Vec::new();
    for file in &plan.files {
        match api.upload(file) {
            Ok(uploaded) => media.push(uploaded),
            Err(error) => {
                let name = file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                let reason = format!("Not sent: {name} could not be uploaded. {error}");
                return Report {
                    outcomes: plan
                        .targets
                        .iter()
                        .map(|target| Outcome {
                            channel: target.channel.clone(),
                            result: Err(reason.clone()),
                        })
                        .collect(),
                };
            }
        }
    }
    let outcomes = plan
        .targets
        .iter()
        .map(|target| {
            let request = request_for(target, &media, plan.first_reply.as_deref(), when, now);
            let result = match api.create(&request) {
                Ok(created) => created
                    .iter()
                    .find(|item| item.integration == target.channel.id)
                    .or(created.first())
                    .map(|item| item.post_id.clone())
                    .ok_or_else(|| "Postiz answered without a post id.".to_string()),
                Err(error) => Err(error.to_string()),
            };
            Outcome {
                channel: target.channel.clone(),
                result,
            }
        })
        .collect();
    Report { outcomes }
}

/// Takes the posts with these ids out of Postiz. One already gone counts
/// as taken out. Per id: done, or what the service said.
pub fn unschedule(api: &dyn Postiz, ids: &[String]) -> Vec<(String, Result<(), String>)> {
    ids.iter()
        .map(|id| {
            let result = match api.delete(id) {
                Ok(()) => Ok(()),
                Err(error) if error.is_not_found() => Ok(()),
                Err(error) => Err(error.to_string()),
            };
            (id.clone(), result)
        })
        .collect()
}

/// Where a post is in Postiz.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Out on the platform.
    Published,
    /// Waiting for its time.
    Waiting,
    /// The platform refused it; what it said.
    Failed(String),
    /// Postiz does not list it (deleted there?).
    Missing,
}

/// The range `GET /posts` is asked for to find a post set for `at`: a day
/// either side.
pub fn refresh_range(at: DateTime<Utc>) -> (String, String) {
    let day = chrono::Duration::days(1);
    (api_time(at - day), api_time(at + day))
}

/// The state of each of `ids` in what Postiz listed.
pub fn states(ids: &[String], listed: &[ListedPost]) -> Vec<(String, State)> {
    ids.iter()
        .map(|id| {
            let state = match listed.iter().find(|post| &post.id == id) {
                None => State::Missing,
                Some(post) => match post.state.as_deref().map(str::to_ascii_uppercase).as_deref() {
                    Some("PUBLISHED") => State::Published,
                    Some("ERROR") => State::Failed(
                        post.error
                            .as_deref()
                            .map(api::error_message)
                            .filter(|message| !message.is_empty())
                            .unwrap_or_else(|| "The platform refused it; Postiz gives no reason.".to_string()),
                    ),
                    _ => State::Waiting,
                },
            };
            (id.clone(), state)
        })
        .collect()
}

/// How a move of a scheduled post to another day ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    /// Scheduled again at the new time; the old posts are gone. The new
    /// ids.
    Done(Vec<String>),
    /// Nothing changed in Postiz; why.
    NotMoved(String),
    /// Both the old and the new posts may still be in Postiz: these ids,
    /// and why.
    Both { ids: Vec<String>, why: String },
}

/// Moves a scheduled post: the plan is scheduled at `when`, then the old
/// posts are taken out. Either both happen or neither: a refusal takes the
/// new posts out again. Only if that fails too are both left, said so.
pub fn move_scheduled(api: &dyn Postiz, plan: &Plan, old: &[String], when: When, now: DateTime<Utc>) -> Moved {
    let report = send(api, plan, when, now);
    let new = report.accepted();
    let undo = |why: String| -> Moved {
        let left: Vec<String> = unschedule(api, &new)
            .into_iter()
            .filter(|(_, result)| result.is_err())
            .map(|(id, _)| id)
            .collect();
        if left.is_empty() {
            Moved::NotMoved(why)
        } else {
            let mut ids = old.to_vec();
            ids.extend(left);
            Moved::Both { ids, why }
        }
    };
    if let Some(refused) = report.refused().first() {
        let why = refused.result.clone().err().unwrap_or_default();
        return undo(format!("{} refused: {why}", refused.channel.label()));
    }
    if new.is_empty() {
        return Moved::NotMoved("Nothing to schedule.".to_string());
    }
    let failed: Vec<String> = unschedule(api, old)
        .into_iter()
        .filter_map(|(_, result)| result.err())
        .collect();
    match failed.first() {
        None => Moved::Done(new),
        Some(why) => undo(format!("The old post could not be taken out: {why}")),
    }
}

// --- The confirmation --------------------------------------------------------------

/// What the confirmation lists before anything is sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmation {
    pub title: String,
    /// One line per channel: `X: Nevo David (@nevodavid)` and what goes.
    pub lines: Vec<(String, String, bool)>,
    /// When, in words.
    pub when: String,
    /// What is not included, and why.
    pub left_out: Vec<String>,
    /// What "Before it goes out" (the post flow's checks) finds in the
    /// post, as its sentences; filled by the caller, which knows the post's
    /// files on disk and the folder's other posts.
    pub findings: Vec<String>,
    /// The button that sends: it names the action.
    pub button: String,
}

/// The confirmation for `plan` at `when` (`when_text` is how `when` reads
/// on the user's clock, `Dec 5, 10:00`).
pub fn confirmation(plan: &Plan, when: When, when_text: &str) -> Confirmation {
    let n = plan.targets.len();
    let channels = if n == 1 { "1 channel".to_string() } else { format!("{n} channels") };
    let (title, button, when_line) = match when {
        When::Now => (
            "Post now?".to_string(),
            format!("Post to {channels} now"),
            "Now: each platform gets it within a minute or two.".to_string(),
        ),
        When::At(_) => (
            "Schedule this post?".to_string(),
            format!("Schedule for {when_text}"),
            format!("{when_text}, your time. Postiz posts it then; the app does not need to be open."),
        ),
    };
    let files = match plan.files.len() {
        0 => String::new(),
        1 => ", 1 file".to_string(),
        k => format!(", {k} files"),
    };
    let lines = plan
        .targets
        .iter()
        .map(|target| {
            let (length, over) = match target.platform.and_then(|platform| count::limits(platform).map(|_| platform)) {
                Some(platform) => {
                    let measured = count::count(platform, &target.text);
                    let over = measured.is_over();
                    let first = measured
                        .measures
                        .first()
                        .map(|measure| format!("{} / {} characters", measure.used, measure.max))
                        .unwrap_or_else(|| format!("{} characters", count::characters(&target.text)));
                    (if over { format!("{first}, over the limit") } else { first }, over)
                }
                None => (format!("{} characters", count::characters(&target.text)), false),
            };
            let mut detail = format!("{length}{files}");
            if target.reply {
                detail.push_str(", first reply");
            }
            for filled in &target.filled {
                detail.push_str(", ");
                detail.push_str(filled);
            }
            (format!("{}: {}", target.channel.platform_name(), target.channel.label()), detail, over)
        })
        .collect();
    let mut left_out: Vec<String> = plan
        .left_out
        .iter()
        .map(|left| format!("{}: {}", left.name, left.reason))
        .collect();
    if plan.first_reply.is_some() {
        for target in plan.targets.iter().filter(|target| !target.reply) {
            left_out.push(format!("First reply on {}: not sent (no threads there)", target.channel.platform_name()));
        }
    }
    Confirmation {
        title,
        lines,
        when: when_line,
        left_out,
        findings: Vec::new(),
        button,
    }
}

/// What the post holds that does not go through Postiz yet: its files and
/// its first replies (the post flow's `assets:` and `### Reply`). Listed
/// as not included, so the confirmation never lets them seem to go along.
pub fn not_carried(post: &Post, plan: &Plan) -> Vec<LeftOut> {
    let mut out = Vec::new();
    let files = post.assets.len();
    if files > 0 && plan.files.is_empty() {
        let these = if files == 1 { "1 file is".to_string() } else { format!("{files} files are") };
        out.push(LeftOut {
            name: "Files".to_string(),
            reason: format!("{these} not sent through Postiz yet; add them there, or post this one by hand"),
        });
    }
    for target in &plan.targets {
        if let Some(platform) = target.platform
            && !target.reply
            && post.reply(platform).is_some_and(|reply| !reply.trim().is_empty())
        {
            out.push(LeftOut {
                name: format!("First reply on {}", target.channel.platform_name()),
                reason: "not sent through Postiz yet; copy it under the post once it is up".to_string(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests;
