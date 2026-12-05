//! The Clips view's list as data: one row per clip note in the open
//! folder's `clips/`, newest first (or by engagement score), and the search
//! and the labels that filter it. Pure, tested without a window;
//! `clip_io::scan_clips` reads the notes off the UI thread and
//! `shell/clips` draws the rows.

use std::sync::Arc;
use std::time::SystemTime;

use app_core::{Clip, EngagementScore};
use chrono::{Datelike as _, NaiveDate};

/// Most characters of the quote a row keeps to show (two lines at most
/// are drawn).
const EXCERPT_CHARS: usize = 280;

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// One clip, as its row shows it and the search finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipRow {
    /// The note, relative to the open folder (`clips/2026-11-29 Page.md`).
    pub path: String,
    /// The page title; the site's host when the page had none.
    pub title: String,
    /// The site, without `www.`.
    pub host: String,
    /// The page's address.
    pub url: String,
    pub clipped: SystemTime,
    /// The day the user's clock showed, `YYYY-MM-DD`.
    pub date: String,
    /// The first lines of the quote, on one line; empty without one.
    pub excerpt: String,
    /// The link to the page as Markdown, written as the note writes it.
    pub link: String,
    /// The quote as the note holds it (Copy Text).
    pub text: String,
    /// A post's engagement score, as its note keeps it (`score:`).
    pub score: Option<EngagementScore>,
    /// The note's labels (`tags:`), as written.
    pub tags: Vec<String>,
    /// The line (from 0) of the note where its frontmatter closes, where
    /// Edit puts the cursor.
    pub edit_line: usize,
    /// Title, host and the whole quote in lower case, for the search.
    haystack: String,
}

impl ClipRow {
    pub fn new(path: &str, clip: &Clip) -> Self {
        let host = clip.host().unwrap_or_default().to_string();
        let title = if clip.title.is_empty() {
            host.clone()
        } else {
            clip.title.clone()
        };
        let haystack = format!("{title}\n{host}\n{}", clip.selection).to_lowercase();
        Self {
            path: path.to_string(),
            link: app_core::markdown_link(&clip.title, &clip.url),
            excerpt: excerpt(&clip.selection),
            date: clip.local_date(),
            clipped: clip.clipped,
            url: clip.url.clone(),
            text: clip.selection.clone(),
            score: None,
            tags: Vec::new(),
            edit_line: 0,
            title,
            host,
            haystack,
        }
    }

    /// The row with the note's labels, which the search finds too.
    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        for tag in &tags {
            self.haystack.push('\n');
            self.haystack.push_str(&tag.to_lowercase());
        }
        self.tags = tags;
        self
    }

    /// Whether the row has every label of `labels`.
    pub fn has_labels(&self, labels: &[String]) -> bool {
        labels.iter().all(|label| self.tags.iter().any(|tag| tag.eq_ignore_ascii_case(label)))
    }

    /// Whether every word of the search is in the title, the host or the
    /// quote, ignoring case. No words: every row.
    pub fn matches(&self, words: &[String]) -> bool {
        words.iter().all(|word| self.haystack.contains(word.as_str()))
    }
}

/// The quote's lines, trimmed and joined with spaces, blank ones left out,
/// cut to [`EXCERPT_CHARS`] with an ellipsis.
fn excerpt(selection: &str) -> String {
    let joined = selection
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if joined.chars().count() <= EXCERPT_CHARS {
        return joined;
    }
    let mut cut: String = joined.chars().take(EXCERPT_CHARS).collect();
    cut.truncate(cut.trim_end().len());
    cut.push('\u{2026}');
    cut
}

/// Newest first; clips of the same second by path, so the order is stable.
pub fn sort_newest_first(rows: &mut [Arc<ClipRow>]) {
    rows.sort_by(|a, b| b.clipped.cmp(&a.clipped).then_with(|| a.path.cmp(&b.path)));
}

/// How the list is ordered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClipOrder {
    #[default]
    Newest,
    /// Highest engagement score first; clips without one after, newest
    /// first.
    Score,
}

impl ClipOrder {
    /// The other order (the header's button switches).
    pub fn other(self) -> ClipOrder {
        match self {
            ClipOrder::Newest => ClipOrder::Score,
            ClipOrder::Score => ClipOrder::Newest,
        }
    }

    /// What the header's button says.
    pub fn label(self) -> &'static str {
        match self {
            ClipOrder::Newest => "Newest",
            ClipOrder::Score => "Score",
        }
    }
}

/// `rows` (newest first) in `order`; the same order among equals.
pub fn ordered(rows: Vec<Arc<ClipRow>>, order: ClipOrder) -> Vec<Arc<ClipRow>> {
    let mut rows = rows;
    if order == ClipOrder::Score {
        // Stable: equal scores stay newest first.
        rows.sort_by(|a, b| b.score.cmp(&a.score));
    }
    rows
}

/// The labels the rows use, each once, by name (ignoring case), with how
/// many rows have it.
pub fn labels_in_use(rows: &[Arc<ClipRow>]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for row in rows {
        for tag in &row.tags {
            match out.iter_mut().find(|(known, _)| known.eq_ignore_ascii_case(tag)) {
                Some((_, count)) => *count += 1,
                None => out.push((tag.clone(), 1)),
            }
        }
    }
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then_with(|| a.0.cmp(&b.0)));
    out
}

/// The words of a search, in lower case.
pub fn search_words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// The rows a search keeps, in their order.
#[cfg(test)]
pub fn filter(rows: &[Arc<ClipRow>], query: &str) -> Vec<Arc<ClipRow>> {
    filter_by(rows, query, &[])
}

/// The rows a search and the chosen labels (all of them) keep, in their
/// order.
pub fn filter_by(rows: &[Arc<ClipRow>], query: &str, labels: &[String]) -> Vec<Arc<ClipRow>> {
    let words = search_words(query);
    rows.iter().filter(|row| row.matches(&words) && row.has_labels(labels)).cloned().collect()
}

/// How a row names its day, seen on `today`: `Today`, `Yesterday`, `Nov 29`
/// this year, `Nov 29, 2025` before. A date it can not read stays as it is.
pub fn day_label(date: &str, today: NaiveDate) -> String {
    let Some(day) = parse_date(date) else {
        return date.to_string();
    };
    if day == today {
        return "Today".to_string();
    }
    if Some(day) == today.pred_opt() {
        return "Yesterday".to_string();
    }
    let month = MONTHS[day.month0() as usize];
    if day.year() == today.year() {
        format!("{month} {}", day.day())
    } else {
        format!("{month} {}, {}", day.day(), day.year())
    }
}

fn parse_date(date: &str) -> Option<NaiveDate> {
    let mut parts = date.splitn(3, '-');
    let year = parts.next()?.parse().ok()?;
    let month = parts.next()?.parse().ok()?;
    let day = parts.next()?.parse().ok()?;
    NaiveDate::from_ymd_opt(year, month, day)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;

    /// 2026-11-29T07:12:00Z.
    fn at(offset_secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_795_936_320 + offset_secs)
    }

    fn row(path: &str, url: &str, title: &str, quote: &str, secs: u64) -> Arc<ClipRow> {
        Arc::new(ClipRow::new(path, &Clip::new(url, title, quote, at(secs), 0)))
    }

    #[test]
    fn a_row_shows_the_title_host_day_and_first_lines() {
        let r = row(
            "clips/a.md",
            "https://www.example.com/a",
            "Example Page",
            "\n  first line  \n\nsecond line\nthird",
            0,
        );
        assert_eq!(r.title, "Example Page");
        assert_eq!(r.host, "example.com");
        assert_eq!(r.date, "2026-11-29");
        assert_eq!(r.excerpt, "first line second line third");
        assert_eq!(r.link, "[Example Page](https://www.example.com/a)");
        // No title: the host names it, and the link is the address.
        let bare = row("clips/b.md", "https://news.example.org/x", "", "", 0);
        assert_eq!(bare.title, "news.example.org");
        assert_eq!(bare.excerpt, "");
        assert_eq!(bare.link, "[https://news.example.org/x](https://news.example.org/x)");
        // A long quote is cut with an ellipsis.
        let long = row("clips/c.md", "https://e.com/", "T", &"word ".repeat(200), 0);
        assert!(long.excerpt.ends_with('\u{2026}'));
        assert!(long.excerpt.chars().count() <= EXCERPT_CHARS + 1);
    }

    #[test]
    fn rows_go_newest_first_and_stay_in_order() {
        let mut rows = vec![
            row("clips/old.md", "https://e.com/", "Old", "", 0),
            row("clips/new.md", "https://e.com/", "New", "", 3600),
            row("clips/b.md", "https://e.com/", "Same B", "", 60),
            row("clips/a.md", "https://e.com/", "Same A", "", 60),
        ];
        sort_newest_first(&mut rows);
        let paths: Vec<&str> = rows.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(paths, ["clips/new.md", "clips/a.md", "clips/b.md", "clips/old.md"]);
    }

    #[test]
    fn the_search_finds_title_host_and_quote_words_in_any_case() {
        let rows = vec![
            row("clips/1.md", "https://blog.rust-lang.org/x", "Rust 2026", "Async closures land", 2),
            row("clips/2.md", "https://www.example.com/", "Cooking", "Slow ROAST and rust-coloured crust", 1),
            row("clips/3.md", "https://ja.example.jp/", "日本語のページ", "マーケティングの話", 0),
        ];
        let found = |query: &str| -> Vec<String> {
            filter(&rows, query).iter().map(|r| r.path.clone()).collect()
        };
        assert_eq!(found(""), ["clips/1.md", "clips/2.md", "clips/3.md"]);
        assert_eq!(found("   "), ["clips/1.md", "clips/2.md", "clips/3.md"]);
        assert_eq!(found("RUST"), ["clips/1.md", "clips/2.md"]);
        // Every word must be there, wherever it is.
        assert_eq!(found("rust async"), ["clips/1.md"]);
        assert_eq!(found("roast crust"), ["clips/2.md"]);
        // The host counts, without `www.`.
        assert_eq!(found("example.com"), ["clips/2.md"]);
        assert_eq!(found("www"), Vec::<String>::new());
        assert_eq!(found("マーケ"), ["clips/3.md"]);
        assert_eq!(found("nothing-like-it"), Vec::<String>::new());
    }

    fn scored(path: &str, secs: u64, score: Option<u32>, tags: &[&str]) -> Arc<ClipRow> {
        let mut r = ClipRow::new(path, &Clip::new("https://x.com/a/status/1", "T", "", at(secs), 0))
            .with_tags(tags.iter().map(|t| t.to_string()).collect());
        r.score = score.and_then(EngagementScore::from_hundredths);
        Arc::new(r)
    }

    #[test]
    fn the_list_sorts_by_score_with_unscored_clips_last() {
        let mut rows = vec![
            scored("clips/page.md", 50, None, &[]),
            scored("clips/low.md", 40, Some(12), &[]),
            scored("clips/high.md", 30, Some(361), &[]),
            scored("clips/old-page.md", 20, None, &[]),
            scored("clips/low-older.md", 10, Some(12), &[]),
        ];
        sort_newest_first(&mut rows);
        let paths = |rows: &[Arc<ClipRow>]| rows.iter().map(|r| r.path.clone()).collect::<Vec<_>>();
        assert_eq!(
            paths(&ordered(rows.clone(), ClipOrder::Score)),
            ["clips/high.md", "clips/low.md", "clips/low-older.md", "clips/page.md", "clips/old-page.md"]
        );
        assert_eq!(paths(&ordered(rows.clone(), ClipOrder::Newest)), paths(&rows));
        assert_eq!(ClipOrder::Newest.other(), ClipOrder::Score);
        assert_eq!(ClipOrder::Score.other().label(), "Newest");
    }

    #[test]
    fn labels_filter_the_list_and_are_found_by_the_search() {
        let rows = vec![
            scored("clips/a.md", 3, None, &["idea", "competitor"]),
            scored("clips/b.md", 2, None, &["Idea"]),
            scored("clips/c.md", 1, None, &[]),
        ];
        let found = |query: &str, labels: &[&str]| -> Vec<String> {
            let labels: Vec<String> = labels.iter().map(|l| l.to_string()).collect();
            filter_by(&rows, query, &labels).iter().map(|r| r.path.clone()).collect()
        };
        assert_eq!(found("", &[]), ["clips/a.md", "clips/b.md", "clips/c.md"]);
        assert_eq!(found("", &["idea"]), ["clips/a.md", "clips/b.md"]);
        // Several labels: all of them.
        assert_eq!(found("", &["idea", "competitor"]), ["clips/a.md"]);
        assert_eq!(found("competitor", &[]), ["clips/a.md"]);
        assert_eq!(labels_in_use(&rows), vec![("competitor".to_string(), 1), ("idea".to_string(), 2)]);
    }

    #[test]
    fn a_day_is_named_from_today() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        assert_eq!(day_label("2026-12-03", today), "Today");
        assert_eq!(day_label("2026-12-02", today), "Yesterday");
        assert_eq!(day_label("2026-11-29", today), "Nov 29");
        assert_eq!(day_label("2026-01-01", today), "Jan 1");
        assert_eq!(day_label("2025-12-31", today), "Dec 31, 2025");
        // Tomorrow (a clock that was ahead) is just a date.
        assert_eq!(day_label("2026-12-04", today), "Dec 4");
        // Across the turn of a year.
        let new_year = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        assert_eq!(day_label("2026-12-31", new_year), "Yesterday");
        for odd in ["", "2026-13-01", "2026-02-30", "yesterday", "2026-1"] {
            assert_eq!(day_label(odd, today), odd);
        }
    }
}
