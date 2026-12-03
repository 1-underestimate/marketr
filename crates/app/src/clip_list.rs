//! The Clips view's list as data: one row per clip note in the open
//! folder's `clips/`, newest first, and the search that filters it. Pure,
//! tested without a window; `clip_io::scan_clips` reads the notes off the
//! UI thread and `shell/clips` draws the rows.

use std::sync::Arc;
use std::time::SystemTime;

use app_core::Clip;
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
            title,
            host,
            haystack,
        }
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

/// The words of a search, in lower case.
pub fn search_words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// The rows a search keeps, in their order.
pub fn filter(rows: &[Arc<ClipRow>], query: &str) -> Vec<Arc<ClipRow>> {
    let words = search_words(query);
    rows.iter().filter(|row| row.matches(&words)).cloned().collect()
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
