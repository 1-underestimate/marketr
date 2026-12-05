//! Posts as Markdown files in the workspace's `posts/` folder.
//!
//! A post is written once, fitted to each platform, planned for a day and
//! then posted by hand: nothing here posts, schedules or talks to a
//! service. The file reads and edits in Obsidian:
//!
//! ```markdown
//! ---
//! type: post
//! title: Launch teaser
//! status: draft
//! date: 2026-12-05
//! platforms: [x, instagram]
//! ---
//! The text every platform starts from.
//!
//! ## X
//! A shorter version for X. #launch
//! ```
//!
//! The body before the first platform heading is the base text; a
//! `## <Platform name>` section is that platform's own version, and a
//! platform without one uses the base text. [`PostFile`] reads a file and
//! writes it back with only what changed rewritten: keys and headings this
//! version does not know, and anything else the user wrote, stay where they
//! are. A file whose `type` is not `post` is not a post and is left alone.
//!
//! The platforms are passed in as `(id, heading name)` pairs (the app's
//! list of sites): app-core does not know them. [`count`] measures a text
//! the way each platform does.
//!
//! Optional keys, all kept as they are by a version that does not know
//! them: `campaign:` (a name posts that belong together share), `assets:`
//! (files of the folder that go with the post) and `from:` (the note or
//! clip it was made from). Under a platform's heading, `### Reply` holds
//! the first reply there; `## Review` holds a reviewer's notes, which the
//! app reads and never writes. [`links`] finds the marks a share button
//! adds to a link and adds campaign tags, [`compose`] knows each
//! platform's own page for writing a post, and [`checks`] lists what to
//! look at before a post goes out. [`Workspace::create_review`] writes a
//! post out for someone to review. `## Results` holds how the post did, as
//! the user writes it down ([`results`]): read like the review notes, and
//! written only a row at a time.

pub mod checks;
pub mod compose;
pub mod count;
pub mod links;
pub mod results;
mod review;
pub mod sent;

pub use review::{REVIEW_DIR, review_markdown};

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs;
use std::ops::Range;
use std::time::SystemTime;

use crate::error::{FsError, Result};
use crate::name::{name_len, natural_cmp, validate_name};
use crate::notes::frontmatter;
use crate::path::RelPath;
use crate::text_file::TextFile;
use crate::workspace::{EntryKind, MAX_COPY_ATTEMPTS, Workspace};

/// The folder posts are saved in, relative to the workspace root.
pub const POSTS_DIR: &str = "posts";

/// Files bigger than this are not read as posts.
const MAX_POST_BYTES: u64 = 1_000_000;
/// How deep below [`POSTS_DIR`] posts are looked for.
const MAX_DEPTH: usize = 8;
/// Most characters of the title kept in a file name.
const MAX_NAME_TITLE_CHARS: usize = 80;
/// Most `name_len` units of the title in a file name: room for a number
/// and `.md`.
const MAX_NAME_TITLE_UNITS: usize = 255 - " 10000".len() - ".md".len();
/// The name of a post that has no title (or none that makes a name).
const UNTITLED: &str = "Untitled post";

// --- Days -------------------------------------------------------------------

/// A calendar day (proleptic Gregorian), years 1 to 9999: what `date:`
/// holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    year: u16,
    month: u8,
    day: u8,
}

impl Day {
    /// `None` for a day that does not exist (Feb 30, month 13, year 0).
    pub fn new(year: i32, month: u32, day: u32) -> Option<Day> {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        if day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Day {
            year: u16::try_from(year).ok()?,
            month: u8::try_from(month).ok()?,
            day: u8::try_from(day).ok()?,
        })
    }

    /// Exactly `YYYY-MM-DD` with ASCII digits; spaces around it are
    /// ignored. Anything else (a time after it, `2026-1-5`) is not a day.
    pub fn parse(text: &str) -> Option<Day> {
        let s = text.trim();
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let num = |range: Range<usize>| -> Option<u32> {
            let part = s.get(range)?;
            part.bytes()
                .all(|c| c.is_ascii_digit())
                .then(|| part.parse().ok())?
        };
        Day::new(i32::try_from(num(0..4)?).ok()?, num(5..7)?, num(8..10)?)
    }

    pub fn year(self) -> i32 {
        i32::from(self.year)
    }

    /// 1 to 12.
    pub fn month(self) -> u32 {
        u32::from(self.month)
    }

    /// 1 to 31.
    pub fn day(self) -> u32 {
        u32::from(self.day)
    }

    /// 0 for Monday through 6 for Sunday.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday.
        u32::try_from((self.days() + 3).rem_euclid(7)).unwrap_or(0)
    }

    /// The day `n` days later (earlier for a negative `n`); `None` past the
    /// years 1 to 9999.
    pub fn add_days(self, n: i64) -> Option<Day> {
        let (y, m, d) = civil_from_days(self.days().checked_add(n)?);
        Day::new(i32::try_from(y).ok()?, u32::try_from(m).ok()?, u32::try_from(d).ok()?)
    }

    /// Days since 1970-01-01.
    fn days(self) -> i64 {
        days_from_civil(i64::from(self.year), i64::from(self.month), i64::from(self.day))
    }
}

impl fmt::Display for Day {
    /// `YYYY-MM-DD`, as the file writes it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A month of a year, for the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    year: u16,
    month: u8,
}

impl Month {
    pub fn new(year: i32, month: u32) -> Option<Month> {
        let first = Day::new(year, month, 1)?;
        Some(Month::of(first))
    }

    /// The month `day` is in.
    pub fn of(day: Day) -> Month {
        Month {
            year: day.year,
            month: day.month,
        }
    }

    pub fn year(self) -> i32 {
        i32::from(self.year)
    }

    /// 1 to 12.
    pub fn number(self) -> u32 {
        u32::from(self.month)
    }

    /// The month's English name.
    pub fn name(self) -> &'static str {
        const NAMES: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        NAMES[usize::from(self.month.clamp(1, 12)) - 1]
    }

    pub fn first(self) -> Day {
        Day {
            year: self.year,
            month: self.month,
            day: 1,
        }
    }

    pub fn last(self) -> Day {
        let days = days_in_month(self.year(), self.number());
        Day {
            year: self.year,
            month: self.month,
            day: u8::try_from(days).unwrap_or(28),
        }
    }

    pub fn contains(self, day: Day) -> bool {
        Month::of(day) == self
    }

    /// The month after this one; December 9999 stays.
    pub fn next(self) -> Month {
        self.last().add_days(1).map_or(self, Month::of)
    }

    /// The month before this one; January of year 1 stays.
    pub fn previous(self) -> Month {
        self.first().add_days(-1).map_or(self, Month::of)
    }

    /// Whole weeks, Monday to Sunday, that cover the month: four to six,
    /// with days of the months before and after it. `None` only for days
    /// past the end of year 9999.
    pub fn weeks(self) -> Vec<[Option<Day>; 7]> {
        let first = self.first();
        let start = -i64::from(first.weekday());
        let last = self.last();
        let mut weeks = Vec::new();
        let mut offset = start;
        loop {
            let mut week = [None; 7];
            for (slot, n) in week.iter_mut().zip(offset..) {
                *slot = first.add_days(n);
            }
            weeks.push(week);
            offset += 7;
            // The week holding the last day ends the month.
            if week.iter().flatten().any(|day| *day >= last) || weeks.len() >= 6 {
                break;
            }
        }
        weeks
    }
}

/// Days in `month` of `year`.
fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Year, month and day of a day count since 1970-01-01 (proleptic
/// Gregorian; Howard Hinnant's `civil_from_days`, public domain).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// The inverse of [`civil_from_days`].
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

// --- Posts ------------------------------------------------------------------

/// Where a post is on its way out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PostStatus {
    Idea,
    #[default]
    Draft,
    /// Waiting for someone's yes.
    Review,
    Ready,
    /// Handed to a service that sends it later (set by the app's posting
    /// through the user's own service, never by hand here).
    Scheduled,
    Posted,
}

impl PostStatus {
    /// In the order a post goes through them, as the app lists them.
    pub const ALL: [PostStatus; 6] = [
        PostStatus::Idea,
        PostStatus::Draft,
        PostStatus::Review,
        PostStatus::Ready,
        PostStatus::Scheduled,
        PostStatus::Posted,
    ];

    /// As the file writes it.
    pub fn id(self) -> &'static str {
        match self {
            PostStatus::Idea => "idea",
            PostStatus::Draft => "draft",
            PostStatus::Review => "review",
            PostStatus::Ready => "ready",
            PostStatus::Scheduled => "scheduled",
            PostStatus::Posted => "posted",
        }
    }

    /// As the app shows it.
    pub fn label(self) -> &'static str {
        match self {
            PostStatus::Idea => "Idea",
            PostStatus::Draft => "Draft",
            PostStatus::Review => "Review",
            PostStatus::Ready => "Ready",
            PostStatus::Scheduled => "Scheduled",
            PostStatus::Posted => "Posted",
        }
    }

    /// Case and spaces around it do not matter.
    pub fn parse(text: &str) -> Option<PostStatus> {
        let text = text.trim();
        PostStatus::ALL
            .into_iter()
            .find(|status| status.id().eq_ignore_ascii_case(text))
    }
}

/// A platform's own text for a post.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// The platform id, as the list of platforms has it.
    pub platform: String,
    pub text: String,
}

/// What a post says. Texts are kept as typed; a file holds them without
/// blank lines around them (see [`PostFile`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Post {
    pub title: String,
    pub status: PostStatus,
    /// The day it is planned for, or went out.
    pub date: Option<Day>,
    /// Platform ids as the file lists them, unknown ones too.
    pub platforms: Vec<String>,
    /// The text every platform starts from.
    pub base: String,
    /// The platforms' own texts, in the order of the file, one per
    /// platform. A version may be there for a platform that is not chosen
    /// (it was switched off): it stays in the file.
    pub versions: Vec<Version>,
    /// The name posts that belong together share (`campaign:`); empty for
    /// none.
    pub campaign: String,
    /// Files of the open folder that go with the post (`assets:`), as paths
    /// inside the folder. Referred to, never copied.
    pub assets: Vec<String>,
    /// The note or clip the post was made from (`from:`), as a path inside
    /// the folder; empty for none.
    pub from: String,
    /// The first reply on a platform, under `### Reply` in its section, one
    /// per platform. A platform with a reply and no text of its own posts
    /// the base text.
    pub replies: Vec<Version>,
    /// What the `## Review` section says: notes from whoever reviewed the
    /// post. Read only: a save never rewrites it, a new file never has it.
    pub review: Option<String>,
    /// What the `## Results` table says: how the post did. Read only here:
    /// a save never rewrites it, a new file never has it; a row is added by
    /// [`PostFile::with_result`].
    pub results: results::Results,
}

impl Post {
    /// Whether `platform` is one of the post's platforms (case does not
    /// matter).
    pub fn has_platform(&self, platform: &str) -> bool {
        self.platforms.iter().any(|id| id.eq_ignore_ascii_case(platform))
    }

    /// Chooses `platform` or leaves it out.
    pub fn set_platform(&mut self, platform: &str, on: bool) {
        if on {
            if !self.has_platform(platform) {
                self.platforms.push(platform.to_owned());
            }
        } else {
            self.platforms.retain(|id| !id.eq_ignore_ascii_case(platform));
        }
    }

    /// The platform's own text, if it has one.
    pub fn version(&self, platform: &str) -> Option<&str> {
        self.versions
            .iter()
            .find(|version| version.platform.eq_ignore_ascii_case(platform))
            .map(|version| version.text.as_str())
    }

    /// Gives `platform` its own text (added after the others).
    pub fn set_version(&mut self, platform: &str, text: impl Into<String>) {
        let text = text.into();
        match self
            .versions
            .iter_mut()
            .find(|version| version.platform.eq_ignore_ascii_case(platform))
        {
            Some(version) => version.text = text,
            None => self.versions.push(Version {
                platform: platform.to_owned(),
                text,
            }),
        }
    }

    /// Takes the platform's own text away: it uses the base text again.
    /// Returns the text it had.
    pub fn remove_version(&mut self, platform: &str) -> Option<String> {
        let at = self
            .versions
            .iter()
            .position(|version| version.platform.eq_ignore_ascii_case(platform))?;
        Some(self.versions.remove(at).text)
    }

    /// What goes out on `platform`: its own text, else the base text,
    /// without blank lines around it.
    pub fn text_for(&self, platform: &str) -> &str {
        trim_block(self.version(platform).unwrap_or(&self.base))
    }

    /// The first reply on `platform`, if it has one.
    pub fn reply(&self, platform: &str) -> Option<&str> {
        self.replies
            .iter()
            .find(|reply| reply.platform.eq_ignore_ascii_case(platform))
            .map(|reply| reply.text.as_str())
    }

    /// Sets the first reply on `platform`; an empty text takes it away.
    pub fn set_reply(&mut self, platform: &str, text: impl Into<String>) {
        let text = text.into();
        if text.trim().is_empty() {
            self.replies.retain(|reply| !reply.platform.eq_ignore_ascii_case(platform));
            return;
        }
        match self
            .replies
            .iter_mut()
            .find(|reply| reply.platform.eq_ignore_ascii_case(platform))
        {
            Some(reply) => reply.text = text,
            None => self.replies.push(Version {
                platform: platform.to_owned(),
                text,
            }),
        }
    }

    /// Whether `path` is one of the post's files (case does not matter, as
    /// on Windows).
    pub fn has_asset(&self, path: &str) -> bool {
        self.assets.iter().any(|asset| asset.eq_ignore_ascii_case(path))
    }

    /// Adds a file to the post, after the others; false if it is there.
    pub fn add_asset(&mut self, path: &str) -> bool {
        let path = path.trim();
        if path.is_empty() || self.has_asset(path) {
            return false;
        }
        self.assets.push(path.to_owned());
        true
    }

    /// Takes a file away from the post; false if it was not there.
    pub fn remove_asset(&mut self, path: &str) -> bool {
        let before = self.assets.len();
        self.assets.retain(|asset| !asset.eq_ignore_ascii_case(path));
        self.assets.len() != before
    }

    /// A new draft of this post for `day`: the same title, platforms,
    /// texts, replies, campaign and files, made from the post at `path`. The
    /// review notes and the results stay with the old post.
    pub fn planned_again(&self, path: &str, day: Day) -> Post {
        Post {
            status: PostStatus::Draft,
            date: Some(day),
            from: path.to_owned(),
            review: None,
            results: results::Results::default(),
            ..self.clone()
        }
    }

    /// Whether there is anything typed: a title or some text.
    pub fn has_content(&self) -> bool {
        !self.title.trim().is_empty()
            || !self.base.trim().is_empty()
            || self.versions.iter().any(|version| !version.text.trim().is_empty())
    }

    /// Whether the title or any text holds `query`, ignoring case. An
    /// empty query matches every post.
    pub fn contains(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        let has = |text: &str| text.to_lowercase().contains(&query);
        has(&self.title)
            || has(&self.base)
            || has(&self.campaign)
            || self.versions.iter().any(|version| has(&version.text))
    }

    /// The file name for a new post: the title made safe for a file name
    /// (`Launch teaser.md`), or `Untitled post.md`.
    ///
    /// Version one: the name is given once, when the file is made. A title
    /// changed later does not rename the file (the file tree can).
    pub fn file_name(&self) -> String {
        let part = name_part(&self.title);
        let name = format!("{part}.md");
        if part.is_empty() || validate_name(&name).is_err() {
            format!("{UNTITLED}.md")
        } else {
            name
        }
    }

    /// The text of a new file for this post: the frontmatter with every
    /// key, the base text and a section per version.
    pub fn to_markdown(&self, platforms: &[(&str, &str)]) -> String {
        let post = self.normalized(platforms);
        let mut out = String::from("---\ntype: post\n");
        for key in Key::ALL {
            out.push_str(&key.line(&post));
        }
        out.push_str("---\n");
        // Whether the body has anything yet: a heading straight after the
        // frontmatter needs no blank line before it.
        let mut body = false;
        if !post.base.is_empty() {
            out.push_str(&post.base);
            out.push('\n');
            body = true;
        }
        for platform in section_platforms(&post) {
            if body {
                out.push('\n');
            }
            out.push_str(&section_block(&post, platform, platforms));
            body = true;
        }
        out
    }

    /// As a file holds it: the title on one line without spaces around it,
    /// texts without blank lines around them, each platform once and named
    /// as the list of platforms names it, a reply only where it says
    /// something (and then no empty text of the platform's own), the files
    /// once each with `/` between folders.
    pub(crate) fn normalized(&self, platforms: &[(&str, &str)]) -> Post {
        let mut seen = HashSet::new();
        let platforms_kept = self
            .platforms
            .iter()
            .map(|id| canonical_id(id, platforms).unwrap_or(id.trim()).to_owned())
            .filter(|id| !id.is_empty() && seen.insert(id.to_lowercase()))
            .collect();
        let tidy = |list: &[Version], keep: &dyn Fn(&Version) -> bool| -> Vec<Version> {
            let mut seen = HashSet::new();
            list.iter()
                .filter(|version| keep(version))
                .filter(|version| seen.insert(version.platform.to_lowercase()))
                .map(|version| Version {
                    platform: canonical_id(&version.platform, platforms)
                        .unwrap_or(&version.platform)
                        .to_owned(),
                    text: trim_block(&version.text).to_owned(),
                })
                .collect()
        };
        let replies = tidy(&self.replies, &|reply| !trim_block(&reply.text).is_empty());
        let has_reply = |id: &str| replies.iter().any(|reply| reply.platform.eq_ignore_ascii_case(id));
        // An empty text of its own beside a reply reads back as the base
        // text: a file can not tell them apart.
        let versions = tidy(&self.versions, &|_| true)
            .into_iter()
            .filter(|version| !(version.text.is_empty() && has_reply(&version.platform)))
            .collect();
        let mut seen = HashSet::new();
        let assets = self
            .assets
            .iter()
            .map(|path| path.trim().replace('\\', "/"))
            .filter(|path| !path.is_empty() && seen.insert(path.to_lowercase()))
            .collect();
        Post {
            title: one_line(&self.title),
            status: self.status,
            date: self.date,
            platforms: platforms_kept,
            base: trim_block(&self.base).to_owned(),
            versions,
            campaign: one_line(&self.campaign),
            assets,
            from: one_line(&self.from),
            replies,
            review: self.review.clone(),
            results: self.results.clone(),
        }
    }
}

/// The platforms that have a section in a file of `post` (a text of their
/// own or a reply), in the order a new file writes them: the texts' order,
/// then the platforms with only a reply.
fn section_platforms(post: &Post) -> Vec<&str> {
    let mut out: Vec<&str> = post.versions.iter().map(|version| version.platform.as_str()).collect();
    for reply in &post.replies {
        if !out.iter().any(|id| id.eq_ignore_ascii_case(&reply.platform)) {
            out.push(&reply.platform);
        }
    }
    out
}

/// A known key of the frontmatter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Title,
    Status,
    Date,
    Platforms,
    Campaign,
    Assets,
    From,
}

impl Key {
    /// In the order a new file writes them.
    const ALL: [Key; 7] = [
        Key::Title,
        Key::Status,
        Key::Date,
        Key::Platforms,
        Key::Campaign,
        Key::Assets,
        Key::From,
    ];

    fn name(self) -> &'static str {
        match self {
            Key::Title => "title",
            Key::Status => "status",
            Key::Date => "date",
            Key::Platforms => "platforms",
            Key::Campaign => "campaign",
            Key::Assets => "assets",
            Key::From => "from",
        }
    }

    fn of(name: &str) -> Option<Key> {
        Key::ALL.into_iter().find(|key| key.name() == name)
    }

    /// Whether `a` and `b` (both normalized) hold the same value here.
    fn same(self, a: &Post, b: &Post) -> bool {
        match self {
            Key::Title => a.title == b.title,
            Key::Status => a.status == b.status,
            Key::Date => a.date == b.date,
            Key::Platforms => a.platforms == b.platforms,
            Key::Campaign => a.campaign == b.campaign,
            Key::Assets => a.assets == b.assets,
            Key::From => a.from == b.from,
        }
    }

    /// The key's line for `post`, with its line break; empty for a date, a
    /// campaign, files or a source that are not set.
    fn line(self, post: &Post) -> String {
        match self {
            Key::Title => format!("title: {}\n", yaml_scalar(&post.title)),
            Key::Status => format!("status: {}\n", post.status.id()),
            Key::Date => post
                .date
                .map(|day| format!("date: {day}\n"))
                .unwrap_or_default(),
            Key::Platforms => {
                let ids: Vec<String> = post.platforms.iter().map(|id| yaml_list_item(id)).collect();
                format!("platforms: [{}]\n", ids.join(", "))
            }
            Key::Campaign if post.campaign.is_empty() => String::new(),
            Key::Campaign => format!("campaign: {}\n", yaml_scalar(&post.campaign)),
            Key::Assets if post.assets.is_empty() => String::new(),
            Key::Assets => {
                let paths: Vec<String> = post.assets.iter().map(|path| yaml_list_item(path)).collect();
                format!("assets: [{}]\n", paths.join(", "))
            }
            Key::From if post.from.is_empty() => String::new(),
            Key::From => format!("from: {}\n", yaml_scalar(&post.from)),
        }
    }
}

/// A known key's lines in the frontmatter.
#[derive(Clone, Debug)]
struct FieldSpan {
    key: Key,
    /// The key's line and the lines that continue it, each with its line
    /// break.
    range: Range<usize>,
}

/// A section of the body from a heading of level one or two.
#[derive(Clone, Debug)]
struct SectionSpan {
    /// The platform whose version this is; `None` for any other heading.
    platform: Option<String>,
    /// From the heading line to the next such heading or the end.
    range: Range<usize>,
    /// After the heading line, up to a platform's `### Reply` or the end.
    text: Range<usize>,
    /// A platform's first `### Reply`: from its heading line to the end of
    /// the section, and the reply's text after the heading line.
    reply: Option<(Range<usize>, Range<usize>)>,
    /// The first `## Review` section.
    review: bool,
    /// The first `## Results` section.
    results: bool,
}

/// A post file as read: what it says, and where each part of it is in the
/// text, so that a save rewrites only what changed.
#[derive(Clone, Debug)]
pub struct PostFile {
    /// The file's text, with `\n` line breaks.
    text: String,
    /// The values, normalized.
    post: Post,
    /// The lines between the frontmatter's delimiters.
    frontmatter: Range<usize>,
    fields: Vec<FieldSpan>,
    /// The body before the first platform heading.
    base: Range<usize>,
    sections: Vec<SectionSpan>,
}

impl PostFile {
    /// Reads a post file. `None` unless it starts with frontmatter that
    /// says `type: post`. Never panics, whatever the text.
    ///
    /// Read leniently: a `status` this version does not know reads as
    /// draft, a `date` that is not `YYYY-MM-DD` as no date; either is kept
    /// in the file as written until the user sets it.
    pub fn parse(text: &str, platforms: &[(&str, &str)]) -> Option<PostFile> {
        let text = text.replace("\r\n", "\n");
        let start = if text.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        };
        let block = frontmatter::find(&text, start)?;
        let scalars = frontmatter::scalar_fields(&text[block.inner.clone()]);
        let scalar = |key: &str| {
            scalars
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, value)| value.as_str())
        };
        if !scalar("type")?.trim().eq_ignore_ascii_case("post") {
            return None;
        }
        let fields = field_spans(&text, block.inner.clone());
        let list = |key: Key| {
            fields
                .iter()
                .find(|field| field.key == key)
                .map(|field| parse_list(&text[field.range.clone()]))
                .unwrap_or_default()
        };
        let platform_ids = list(Key::Platforms);
        let assets = list(Key::Assets);

        let (base, sections) = body_spans(&text, block.range.end, platforms);
        let mut versions = Vec::new();
        let mut replies = Vec::new();
        for section in &sections {
            let Some(platform) = &section.platform else {
                continue;
            };
            let own = &text[section.text.clone()];
            let reply = section.reply.as_ref().map(|(_, reply)| &text[reply.clone()]);
            if let Some(reply) = reply.filter(|reply| !reply.trim().is_empty()) {
                replies.push(Version {
                    platform: platform.clone(),
                    text: reply.to_owned(),
                });
            }
            versions.push(Version {
                platform: platform.clone(),
                text: own.to_owned(),
            });
        }
        let review = sections
            .iter()
            .find(|section| section.review)
            .map(|section| trim_block(&text[section.text.clone()]).to_owned())
            .filter(|review| !review.is_empty());
        let results = sections
            .iter()
            .find(|section| section.results)
            .map(|section| results::read(&text[section.text.clone()], platforms))
            .unwrap_or_default();
        let post = Post {
            title: scalar("title").unwrap_or_default().to_owned(),
            status: scalar("status").and_then(PostStatus::parse).unwrap_or_default(),
            date: scalar("date").and_then(date_of),
            platforms: platform_ids,
            base: text[base.clone()].to_owned(),
            versions,
            campaign: scalar("campaign").unwrap_or_default().to_owned(),
            assets,
            from: scalar("from").unwrap_or_default().to_owned(),
            replies,
            review,
            results,
        }
        .normalized(platforms);
        Some(PostFile {
            frontmatter: block.inner,
            fields,
            base,
            sections,
            post,
            text,
        })
    }

    /// What the file says.
    pub fn post(&self) -> &Post {
        &self.post
    }

    /// The file's text with `post`'s values. What did not change is
    /// written as it was, byte for byte; a changed key is rewritten in its
    /// place (a new one goes last in the frontmatter); a changed text
    /// replaces only that text; a new version goes after the last one; a
    /// removed version goes with its heading. Everything else stays.
    pub fn render(&self, post: &Post, platforms: &[(&str, &str)]) -> String {
        let new = post.normalized(platforms);
        let old = &self.post;
        let t = &self.text;
        let mut out = String::with_capacity(t.len() + 64);

        // The frontmatter: known keys in place, new ones at its end.
        out.push_str(&t[..self.frontmatter.start]);
        let mut at = self.frontmatter.start;
        for field in &self.fields {
            out.push_str(&t[at..field.range.start]);
            if field.key.same(&new, old) {
                out.push_str(&t[field.range.clone()]);
            } else {
                out.push_str(&field.key.line(&new));
            }
            at = field.range.end;
        }
        out.push_str(&t[at..self.frontmatter.end]);
        for key in Key::ALL {
            let present = self.fields.iter().any(|field| field.key == key);
            if !present && !key.same(&new, old) {
                out.push_str(&key.line(&new));
            }
        }
        out.push_str(&t[self.frontmatter.end..self.base.start]);
        // A file that ends right after the closing `---` has no line break
        // there and no body; one is needed before a body is written.
        if !out.ends_with('\n') && (!new.base.is_empty() || !new.versions.is_empty() || !new.replies.is_empty()) {
            out.push('\n');
        }
        let body_start = out.len();

        // The base text. `generated`: the last thing written is ours and
        // ends with one line break.
        let mut generated = false;
        if new.base == old.base {
            out.push_str(&t[self.base.clone()]);
        } else if !new.base.is_empty() {
            out.push_str(&new.base);
            out.push('\n');
            generated = true;
        }

        let known: Vec<&str> = self
            .sections
            .iter()
            .filter_map(|section| section.platform.as_deref())
            .collect();
        let added: Vec<&str> = section_platforms(&new)
            .into_iter()
            .filter(|platform| !known.iter().any(|id| id.eq_ignore_ascii_case(platform)))
            .collect();
        let last_platform = self.sections.iter().rposition(|section| section.platform.is_some());
        let append_added = |out: &mut String, generated: &mut bool| {
            for platform in &added {
                separate(out, body_start);
                out.push_str(&section_block(&new, platform, platforms));
                *generated = true;
            }
        };
        if last_platform.is_none() {
            append_added(&mut out, &mut generated);
        }
        let mut removed = false;
        for (index, section) in self.sections.iter().enumerate() {
            let Some(id) = &section.platform else {
                // Any other section, the review too, stays as it is.
                if generated {
                    separate(&mut out, body_start);
                    generated = false;
                }
                out.push_str(&t[section.range.clone()]);
                continue;
            };
            let (text, reply) = (new.version(id), new.reply(id));
            let same_text = text == old.version(id);
            let same_reply = reply == old.reply(id);
            if text.is_none() && reply.is_none() {
                // Taken away: the heading goes with it.
                removed = true;
            } else if same_text && same_reply {
                if generated {
                    separate(&mut out, body_start);
                    generated = false;
                }
                out.push_str(&t[section.range.clone()]);
            } else {
                if generated {
                    separate(&mut out, body_start);
                }
                out.push_str(&t[section.range.start..section.text.start]);
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                let heading_end = out.len();
                generated = false;
                if same_text {
                    out.push_str(&t[section.text.clone()]);
                } else if let Some(text) = text.filter(|text| !text.is_empty()) {
                    out.push_str(text);
                    out.push('\n');
                    generated = true;
                }
                match (&section.reply, reply) {
                    (Some((range, _)), Some(_)) if same_reply => {
                        if generated {
                            separate(&mut out, heading_end);
                        }
                        out.push_str(&t[range.clone()]);
                        generated = false;
                    }
                    (_, Some(reply)) => {
                        separate(&mut out, heading_end);
                        out.push_str(&reply_block(reply));
                        generated = true;
                    }
                    (had, None) => {
                        // The blank line that was before the reply goes
                        // with it.
                        if had.is_some() && out.len() > heading_end && out.ends_with("\n\n") {
                            let end = out.trim_end_matches('\n').len().max(heading_end);
                            out.truncate(end);
                            if !out.ends_with('\n') {
                                out.push('\n');
                            }
                        }
                        generated = true;
                    }
                }
            }
            if Some(index) == last_platform {
                append_added(&mut out, &mut generated);
            }
        }
        // A version taken away at the end leaves the blank line that was
        // before it.
        if removed && out.len() > body_start && out.ends_with("\n\n") {
            let end = out.trim_end_matches('\n').len();
            if end > body_start {
                out.truncate(end);
                out.push('\n');
            } else {
                out.truncate(body_start);
            }
        }
        out
    }
}

/// The day of a `date:` value: `YYYY-MM-DD`, also with a time after it as
/// Obsidian writes date-times (`2026-12-05T10:00`, `2026-12-05 10:00`).
fn date_of(value: &str) -> Option<Day> {
    let value = value.trim();
    match value.as_bytes().get(10) {
        None => Day::parse(value),
        Some(b'T' | b' ') => Day::parse(value.get(..10)?),
        Some(_) => None,
    }
}

/// Before a heading we write: the text before it ends with a blank line,
/// unless nothing of the body is there yet.
fn separate(out: &mut String, body_start: usize) {
    if out.len() <= body_start {
        return;
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.ends_with("\n\n") {
        out.push('\n');
    }
}

/// `## Name`, the platform's own text and its `### Reply`, as `post` has
/// them, ending with a line break.
fn section_block(post: &Post, platform: &str, platforms: &[(&str, &str)]) -> String {
    let name = platforms
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(platform))
        .map_or(platform, |(_, name)| name);
    let mut out = format!("## {name}\n");
    let text = post.version(platform).filter(|text| !text.is_empty());
    if let Some(text) = text {
        out.push_str(text);
        out.push('\n');
    }
    if let Some(reply) = post.reply(platform) {
        if text.is_some() {
            out.push('\n');
        }
        out.push_str(&reply_block(reply));
    }
    out
}

/// The heading that holds a platform's first reply, as written.
const REPLY_HEADING: &str = "Reply";
/// The heading of the reviewer's notes.
const REVIEW_HEADING: &str = "Review";

/// `### Reply` and the reply, ending with a line break.
fn reply_block(reply: &str) -> String {
    format!("### {REPLY_HEADING}\n{reply}\n")
}

/// The id of the platform `id` names, as the list has it.
fn canonical_id<'a>(id: &str, platforms: &[(&'a str, &str)]) -> Option<&'a str> {
    let id = id.trim();
    platforms
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(id))
        .map(|(known, _)| *known)
}

/// The known keys of the frontmatter (their first appearance each), with
/// the lines that continue them: indented lines and `- item` lines.
fn field_spans(text: &str, inner: Range<usize>) -> Vec<FieldSpan> {
    fn close(open: &mut Option<(Key, usize)>, end: usize, out: &mut Vec<FieldSpan>) {
        if let Some((key, start)) = open.take()
            && !out.iter().any(|field| field.key == key)
        {
            out.push(FieldSpan { key, range: start..end });
        }
    }
    let mut out: Vec<FieldSpan> = Vec::new();
    let mut open: Option<(Key, usize)> = None;
    let mut at = inner.start;
    while at < inner.end {
        let end = text[at..inner.end].find('\n').map_or(inner.end, |i| at + i + 1);
        let line = text[at..end].trim_end_matches('\n');
        let continues = line.starts_with([' ', '\t']) || line == "-" || line.starts_with("- ");
        if !(open.is_some() && continues) {
            close(&mut open, at, &mut out);
            if !line.is_empty()
                && !line.starts_with(['#', ' ', '\t', '-'])
                && let Some((name, rest)) = line.split_once(':')
                && (rest.is_empty() || rest.starts_with([' ', '\t']))
                && let Some(key) = Key::of(name.trim())
            {
                open = Some((key, at));
            }
        }
        at = end;
    }
    close(&mut open, inner.end, &mut out);
    out
}

/// The items of a list key's lines: `key: [a, b]` (also over several
/// lines), `key:` with `- a` lines, or `key: a, b`. Quotes are taken off;
/// empty items and repeats (ignoring case) are dropped.
fn parse_list(lines: &str) -> Vec<String> {
    let Some((_, rest)) = lines.split_once(':') else {
        return Vec::new();
    };
    let first = rest.split('\n').next().unwrap_or_default().trim();
    let items: Vec<String> = if let Some(inline) = rest.trim_start().strip_prefix('[') {
        let flat = inline.replace('\n', " ");
        let inside = match close_bracket(&flat) {
            Some(end) => &flat[..end],
            None => flat.as_str(),
        };
        split_outside_quotes(inside).into_iter().map(unquote).collect()
    } else if first.is_empty() || first.starts_with('#') {
        rest.split('\n')
            .skip(1)
            .filter_map(|line| {
                let item = line.trim_start().strip_prefix('-')?;
                (item.is_empty() || item.starts_with([' ', '\t'])).then(|| unquote(item))
            })
            .collect()
    } else {
        let value = match first.find(" #") {
            Some(cut) if !first.starts_with(['"', '\'']) => &first[..cut],
            _ => first,
        };
        split_outside_quotes(value).into_iter().map(unquote).collect()
    };
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|item| !item.is_empty() && seen.insert(item.to_lowercase()))
        .collect()
}

/// Where the `]` that closes an inline list is, outside quotes.
fn close_bracket(text: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, ']') => return Some(i),
            _ => {}
        }
    }
    None
}

/// `text` split at commas outside quotes.
fn split_outside_quotes(text: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut quote = None;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, ',') => {
                items.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(&text[start..]);
    items
}

/// A list item without its quotes (with their escapes) and spaces.
fn unquote(item: &str) -> String {
    let item = item.trim();
    if let Some(rest) = item.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => break,
                },
                _ => out.push(c),
            }
        }
        return out.trim().to_owned();
    }
    if let Some(rest) = item.strip_prefix('\'') {
        let inner = rest.strip_suffix('\'').unwrap_or(rest);
        return inner.replace("''", "'").trim().to_owned();
    }
    item.to_owned()
}

/// The base text's range and the sections after it. A section starts at a
/// heading of level one or two outside fenced code; the first `## ` heading
/// that names a platform (by its name or id, ignoring case) or is
/// `## Review` or `## Results` ends the base text. A platform's second
/// heading is an ordinary section; so is a second `## Review` or
/// `## Results`. In a platform's section, the first `### Reply` starts its
/// reply, which runs to the section's end.
fn body_spans(text: &str, start: usize, platforms: &[(&str, &str)]) -> (Range<usize>, Vec<SectionSpan>) {
    struct Heading {
        start: usize,
        end: usize,
        platform: Option<String>,
        review: bool,
        results: bool,
    }
    let mut headings = Vec::new();
    // `### Reply` lines: start and end.
    let mut replies: Vec<(usize, usize)> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut at = start;
    while at < text.len() {
        let end = text[at..].find('\n').map_or(text.len(), |i| at + i + 1);
        let line = text[at..end].trim_end_matches('\n');
        let indent = line.len() - line.trim_start_matches(' ').len();
        let marker = line.trim_start_matches(' ');
        let run = |c: char| marker.chars().take_while(|&m| m == c).count();
        match fence {
            Some((c, len)) => {
                if indent < 4 && run(c) >= len && marker.trim_start_matches(c).trim().is_empty() {
                    fence = None;
                }
            }
            None if indent < 4 && (run('`') >= 3 || run('~') >= 3) => {
                let c = if run('`') >= 3 { '`' } else { '~' };
                fence = Some((c, run(c)));
            }
            None => {
                let level = line.chars().take_while(|&c| c == '#').count();
                let rest = &line[level..];
                let name = rest.trim().trim_end_matches('#').trim_end();
                let heading = rest.is_empty() || rest.starts_with([' ', '\t']);
                if (level == 1 || level == 2) && heading {
                    let platform = (level == 2)
                        .then(|| {
                            platforms
                                .iter()
                                .find(|(id, label)| id.eq_ignore_ascii_case(name) || label.eq_ignore_ascii_case(name))
                                .map(|(id, _)| (*id).to_owned())
                        })
                        .flatten();
                    let review = level == 2 && platform.is_none() && name.eq_ignore_ascii_case(REVIEW_HEADING);
                    let results =
                        level == 2 && platform.is_none() && name.eq_ignore_ascii_case(results::RESULTS_HEADING);
                    headings.push(Heading {
                        start: at,
                        end,
                        platform,
                        review,
                        results,
                    });
                } else if level == 3 && heading && name.eq_ignore_ascii_case(REPLY_HEADING) {
                    replies.push((at, end));
                }
            }
        }
        at = end;
    }
    let Some(first) = headings
        .iter()
        .position(|heading| heading.platform.is_some() || heading.review || heading.results)
    else {
        return (start..text.len(), Vec::new());
    };
    let mut seen = HashSet::new();
    let mut review_seen = false;
    let mut results_seen = false;
    let sections = headings[first..]
        .iter()
        .enumerate()
        .map(|(i, heading)| {
            let end = headings.get(first + i + 1).map_or(text.len(), |next| next.start);
            let platform = heading
                .platform
                .clone()
                .filter(|id| seen.insert(id.to_lowercase()));
            let review = heading.review && !std::mem::replace(&mut review_seen, true);
            let results = heading.results && !std::mem::replace(&mut results_seen, true);
            let reply = platform
                .as_ref()
                .and_then(|_| replies.iter().find(|(at, _)| (heading.end..end).contains(at)))
                .map(|&(at, line_end)| (at..end, line_end..end));
            let text_end = reply.as_ref().map_or(end, |(range, _)| range.start);
            SectionSpan {
                platform,
                range: heading.start..end,
                text: heading.end..text_end,
                reply,
                review,
                results,
            }
        })
        .collect();
    (start..headings[first].start, sections)
}

/// `text` without blank lines before it and without white space after it.
fn trim_block(text: &str) -> &str {
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if !line.ends_with('\n') || !line.trim().is_empty() {
            break;
        }
        start += line.len();
    }
    text[start..].trim_end()
}

/// White space runs (line breaks too) as one space, without control
/// characters, trimmed.
fn one_line(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// A YAML scalar that reads back as `text` and type-checks as a string:
/// plain when that is safe, else double-quoted.
fn yaml_scalar(text: &str) -> String {
    let plain = !text.is_empty()
        && text.trim() == text
        && !text.starts_with([
            '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`', '~',
        ])
        && !text.contains(": ")
        && !text.contains(" #")
        && !text.ends_with(':')
        && !text.chars().any(|c| c.is_control() || c == '\u{feff}')
        && !reads_as_other_type(text);
    if plain { text.to_owned() } else { yaml_quote(text) }
}

/// A list item: plain for a simple id, else double-quoted.
fn yaml_list_item(id: &str) -> String {
    let simple = !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' || c == '/')
        && !reads_as_other_type(id);
    if simple { id.to_owned() } else { yaml_quote(id) }
}

/// Plain text YAML would read as something else than a string.
fn reads_as_other_type(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "~" | "y" | "n"
    ) || text.parse::<f64>().is_ok()
        || text.starts_with(|c: char| c.is_ascii_digit())
            && text.chars().all(|c| c.is_ascii_digit() || "-:.+_ TtZz".contains(c))
}

/// A YAML double-quoted string that the frontmatter reader unquotes back.
fn yaml_quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The title part of a file name: characters Windows forbids, control
/// characters and `# ^ [ ]` (they break `[[...]]` links) removed, white
/// space collapsed, at most about 80 characters, no dots or spaces at
/// either end.
fn name_part(title: &str) -> String {
    let kept: String = title
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|&c| {
            !c.is_control()
                && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
                && !matches!(
                    c,
                    '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*' | '#' | '^' | '[' | ']'
                )
        })
        .collect();
    let mut out = String::new();
    let mut used = 0;
    for (n, c) in one_line(&kept).chars().enumerate() {
        let len = name_len(c.encode_utf8(&mut [0; 4]));
        if n == MAX_NAME_TITLE_CHARS || used + len > MAX_NAME_TITLE_UNITS {
            break;
        }
        out.push(c);
        used += len;
    }
    out.trim_matches(['.', ' ']).to_owned()
}

/// `Name.md` numbered: `Name 2.md`, `Name 3.md`, ...
fn numbered(name: &str, n: u32) -> String {
    let stem = name.strip_suffix(".md").unwrap_or(name);
    format!("{stem} {n}.md")
}

// --- Folders of posts -----------------------------------------------------

/// A post found in the folder.
#[derive(Clone, Debug, PartialEq)]
pub struct PostEntry {
    pub path: RelPath,
    pub post: Post,
    /// When the file last changed, as the file system says.
    pub modified: Option<SystemTime>,
}

impl Workspace {
    /// The posts in [`POSTS_DIR`] and the folders in it, newest change
    /// first. Files that are not posts, hidden files and folders, links,
    /// files that can not be read and very big ones are skipped. A missing
    /// folder has no posts. Blocking: call it off the UI thread.
    pub fn list_posts(&self, platforms: &[(&str, &str)]) -> Result<Vec<PostEntry>> {
        let mut out = Vec::new();
        let mut folders = vec![(RelPath::new(POSTS_DIR)?, 0)];
        let mut first = true;
        while let Some((dir, depth)) = folders.pop() {
            let entries = match self.list_dir(dir.as_str()) {
                Ok(entries) => entries,
                Err(FsError::NotFound(_) | FsError::NotADirectory(_)) if first => return Ok(out),
                Err(e) if first => return Err(e),
                // A folder that went away while listing: skipped.
                Err(_) => continue,
            };
            first = false;
            for entry in entries {
                if entry.is_hidden {
                    continue;
                }
                match entry.kind {
                    EntryKind::Dir if depth < MAX_DEPTH => folders.push((entry.path, depth + 1)),
                    EntryKind::File
                        if entry.name.to_ascii_lowercase().ends_with(".md")
                            && entry.size.unwrap_or(0) <= MAX_POST_BYTES =>
                    {
                        let Ok(file) = self.read_text(&entry.path) else {
                            continue;
                        };
                        if let Some(parsed) = PostFile::parse(&file.text, platforms) {
                            out.push(PostEntry {
                                path: entry.path,
                                post: parsed.post,
                                modified: file.stamp.modified().or(entry.modified),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        out.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| natural_cmp(a.path.as_str(), b.path.as_str()))
        });
        Ok(out)
    }

    /// Saves `post` as a new file in [`POSTS_DIR`] (made when missing),
    /// named after its title ([`Post::file_name`]), and returns its path.
    ///
    /// A taken name gets a number (`Launch teaser 2.md`). The name is
    /// reserved by creating an empty file, which is then replaced
    /// atomically with the text, so no file is ever overwritten and no
    /// half-written post is on disk.
    pub fn create_post(&self, post: &Post, platforms: &[(&str, &str)]) -> Result<RelPath> {
        let file = TextFile::new(post.to_markdown(platforms));
        match self.create_dir("", POSTS_DIR) {
            Ok(_) | Err(FsError::AlreadyExists(_)) => {}
            Err(e) => return Err(e),
        }
        let base = post.file_name();
        let mut reserved = None;
        for n in 1..=MAX_COPY_ATTEMPTS {
            let name = if n == 1 { base.clone() } else { numbered(&base, n) };
            match self.create_file(POSTS_DIR, &name) {
                Ok(rel) => {
                    reserved = Some(rel);
                    break;
                }
                Err(FsError::AlreadyExists(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        let rel = reserved.ok_or_else(|| {
            FsError::AlreadyExists(format!("{POSTS_DIR}/{}", numbered(&base, MAX_COPY_ATTEMPTS)))
        })?;
        let empty = TextFile::new("").stamp;
        if let Err(e) = self.write_text(&rel, &file, Some(&empty)) {
            // Remove the placeholder, but only while it is still the empty
            // file this call made.
            if let Ok(Some(now)) = self.stamp(&rel)
                && now.same_content(&empty)
                && let Ok(abs) = self.resolve(rel.as_str())
            {
                let _ = fs::remove_file(abs);
            }
            return Err(e);
        }
        Ok(rel)
    }
}

impl Workspace {
    /// Plans the post at `path` for `date` (or for no day) and saves it,
    /// rewriting only its `date` line. Returns the post as saved.
    ///
    /// Refused (`InvalidOperation`) when the file is not a post; a change
    /// made on disk between the read and the save is not overwritten
    /// ([`FsError::Conflict`]). The file keeps its line ends and BOM.
    pub fn set_post_date(&self, path: &RelPath, date: Option<Day>, platforms: &[(&str, &str)]) -> Result<Post> {
        let file = self.read_text(path)?;
        let parsed = PostFile::parse(&file.text, platforms)
            .ok_or_else(|| FsError::invalid(path.label(), "the file is not a post"))?;
        let mut post = parsed.post().clone();
        post.date = date;
        let mut out = file.clone();
        out.text = parsed.render(&post, platforms);
        self.write_text(path, &out, Some(&file.stamp))?;
        Ok(post)
    }
}

/// The posts dated `from` through `to`, by day; a day's posts in title
/// order. Takes a slice of posts, or any of them (a filtered list).
pub fn by_day<'a>(
    posts: impl IntoIterator<Item = &'a PostEntry>,
    from: Day,
    to: Day,
) -> BTreeMap<Day, Vec<&'a PostEntry>> {
    let mut days: BTreeMap<Day, Vec<&PostEntry>> = BTreeMap::new();
    for entry in posts {
        if let Some(day) = entry.post.date
            && (from..=to).contains(&day)
        {
            days.entry(day).or_default().push(entry);
        }
    }
    for list in days.values_mut() {
        list.sort_by(|a, b| by_title(a, b));
    }
    days
}

/// The posts of `month`, by day.
pub fn month_by_day(posts: &[PostEntry], month: Month) -> BTreeMap<Day, Vec<&PostEntry>> {
    by_day(posts, month.first(), month.last())
}

/// The posts without a date, in the order given.
pub fn undated<'a>(posts: impl IntoIterator<Item = &'a PostEntry>) -> Vec<&'a PostEntry> {
    posts.into_iter().filter(|entry| entry.post.date.is_none()).collect()
}

fn by_title(a: &PostEntry, b: &PostEntry) -> Ordering {
    natural_cmp(&a.post.title, &b.post.title).then_with(|| natural_cmp(a.path.as_str(), b.path.as_str()))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod flow_tests;
