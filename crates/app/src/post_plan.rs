//! What the Post Draft and Content Calendar views show, worked out without
//! a window: the platforms a post can be fitted to, today's date, how a
//! day and a count read, which posts a search finds and how much a day of
//! the calendar has room for.
//!
//! The posts themselves (files, counting) are app-core's `posts`.

use std::sync::LazyLock;

use app_core::posts::count::TextCount;
use app_core::posts::{Day, Month, PostEntry};

use crate::social;

/// The platforms a post can be fitted to, as app-core takes them: id and
/// the name its heading uses. The SNS sites, in their order.
pub fn platforms() -> &'static [(&'static str, &'static str)] {
    static PLATFORMS: LazyLock<Vec<(&'static str, &'static str)>> =
        LazyLock::new(|| social::SITES.iter().map(|site| (site.id, site.name)).collect());
    &PLATFORMS
}

/// Today on the user's clock.
pub fn today() -> Day {
    use chrono::Datelike as _;
    let now = chrono::Local::now().date_naive();
    Day::new(now.year(), now.month(), now.day())
        .or_else(|| Day::new(2026, 1, 1))
        .expect("a valid fallback day")
}

/// A day as the list shows it: `Dec 5` this year, `Dec 5, 2027` in
/// another.
pub fn short_date(day: Day, today: Day) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS[(day.month() as usize).clamp(1, 12) - 1];
    if day.year() == today.year() {
        format!("{month} {}", day.day())
    } else {
        format!("{month} {}, {}", day.day(), day.year())
    }
}

/// `December 2026`.
pub fn month_label(month: Month) -> String {
    format!("{} {}", month.name(), month.year())
}

/// A count with thousands separated: `2,200`.
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The parts of the line under a text: each with whether it is over its
/// limit. `123 / 280`, `Title 34 / 100`, `2 hashtags`, `31 / 30 hashtags`.
pub fn count_parts(count: &TextCount) -> Vec<(String, bool)> {
    let mut parts: Vec<(String, bool)> = count
        .measures
        .iter()
        .map(|measure| {
            let numbers = format!("{} / {}", thousands(measure.used), thousands(measure.max));
            let text = if measure.label.is_empty() {
                numbers
            } else {
                format!("{} {numbers}", measure.label)
            };
            (text, measure.is_over())
        })
        .collect();
    let tags = match (count.max_hashtags, count.hashtags) {
        (Some(max), used) => format!("{} / {} hashtags", thousands(used), thousands(max)),
        (None, 1) => "1 hashtag".to_string(),
        (None, used) => format!("{} hashtags", thousands(used)),
    };
    parts.push((tags, count.hashtags_over()));
    parts
}

/// The line under the base text, which has no limit of its own.
pub fn base_parts(characters: usize, hashtags: usize) -> Vec<(String, bool)> {
    let characters = match characters {
        1 => "1 character".to_string(),
        n => format!("{} characters", thousands(n)),
    };
    let hashtags = match hashtags {
        1 => "1 hashtag".to_string(),
        n => format!("{} hashtags", thousands(n)),
    };
    vec![(characters, false), (hashtags, false)]
}

/// The posts a search shows, by index, in the list's order.
pub fn search(entries: &[PostEntry], query: &str) -> Vec<usize> {
    entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| entry.post.contains(query) || entry.path.as_str().to_lowercase().contains(&query.trim().to_lowercase()))
        .map(|(index, _)| index)
        .collect()
}

/// The name a post shows under: its title, else its file name without
/// `.md`.
pub fn display_title(entry: &PostEntry) -> String {
    let title = entry.post.title.trim();
    if !title.is_empty() {
        return title.to_string();
    }
    let name = entry.path.name().unwrap_or_default();
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

/// How a day of the calendar shows its posts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayShows {
    /// Chips with titles: this many, and a `+n` line for the rest.
    Chips { shown: usize, more: usize },
    /// Too small for chips: this many dots, and the rest as `+n`.
    Dots { shown: usize, more: usize },
}

/// What a day `width` by `height` (its room for posts, below its number)
/// shows of `count` posts. Chips need `chip_min_width` and a row of
/// `chip_row` each; dots stop at `max_dots`.
pub fn day_shows(count: usize, width: f32, height: f32, chip_min_width: f32, chip_row: f32, max_dots: usize) -> DayShows {
    let rows = if chip_row > 0. { (height / chip_row).floor().max(0.) as usize } else { 0 };
    if width < chip_min_width || rows == 0 {
        let shown = count.min(max_dots);
        return DayShows::Dots { shown, more: count - shown };
    }
    if count <= rows {
        return DayShows::Chips { shown: count, more: 0 };
    }
    // The last row says how many more there are.
    let shown = rows - 1;
    DayShows::Chips {
        shown,
        more: count - shown,
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use app_core::RelPath;
    use app_core::posts::Post;
    use app_core::posts::count;

    use super::*;

    fn day(text: &str) -> Day {
        Day::parse(text).unwrap()
    }

    fn entry(path: &str, title: &str, base: &str) -> PostEntry {
        PostEntry {
            path: RelPath::new(path).unwrap(),
            post: Post {
                title: title.into(),
                base: base.into(),
                ..Post::default()
            },
            modified: Some(SystemTime::UNIX_EPOCH),
        }
    }

    #[test]
    fn the_platforms_are_the_sns_sites() {
        let ids: Vec<&str> = platforms().iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ["instagram", "x", "tiktok", "threads", "youtube"]);
        // Every site has its counting rules.
        for (id, _) in platforms() {
            assert!(count::limits(id).is_some(), "{id}");
        }
    }

    #[test]
    fn days_and_numbers_read_short() {
        let today = day("2026-12-03");
        assert_eq!(short_date(day("2026-12-05"), today), "Dec 5");
        assert_eq!(short_date(day("2027-01-10"), today), "Jan 10, 2027");
        assert_eq!(month_label(Month::of(today)), "December 2026");
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(280), "280");
        assert_eq!(thousands(2_200), "2,200");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }

    #[test]
    fn the_count_line_marks_what_is_over() {
        let x = count::count("x", &"あ".repeat(141));
        assert_eq!(count_parts(&x), [("282 / 280".to_string(), true), ("0 hashtags".to_string(), false)]);
        let tags: Vec<String> = (0..31).map(|i| format!("#t{i}")).collect();
        let instagram = count::count("instagram", &tags.join(" "));
        assert_eq!(
            count_parts(&instagram),
            [("144 / 2,200".to_string(), false), ("31 / 30 hashtags".to_string(), true)]
        );
        let youtube = count::count("youtube", "Title\nText #one");
        assert_eq!(
            count_parts(&youtube),
            [
                ("Title 5 / 100".to_string(), false),
                ("Description 9 / 5,000".to_string(), false),
                ("1 hashtag".to_string(), false),
            ]
        );
        assert_eq!(base_parts(1, 0), [("1 character".to_string(), false), ("0 hashtags".to_string(), false)]);
    }

    #[test]
    fn search_finds_titles_texts_and_file_names() {
        let entries = [
            entry("posts/a.md", "Launch teaser", "新商品のお知らせ"),
            entry("posts/b.md", "Holiday sale", "Up to 50% off"),
            entry("posts/winter-notes.md", "", "x"),
        ];
        assert_eq!(search(&entries, ""), [0, 1, 2]);
        assert_eq!(search(&entries, "LAUNCH"), [0]);
        assert_eq!(search(&entries, "新商品"), [0]);
        assert_eq!(search(&entries, "50%"), [1]);
        assert_eq!(search(&entries, "winter"), [2]);
        assert!(search(&entries, "nothing").is_empty());
        assert_eq!(display_title(&entries[0]), "Launch teaser");
        assert_eq!(display_title(&entries[2]), "winter-notes");
    }

    #[test]
    fn a_small_day_shows_dots_and_a_big_one_chips() {
        // Room for three chips of 20 each.
        assert_eq!(day_shows(2, 120., 60., 84., 20., 3), DayShows::Chips { shown: 2, more: 0 });
        assert_eq!(day_shows(3, 120., 60., 84., 20., 3), DayShows::Chips { shown: 3, more: 0 });
        // One too many: the last row counts the rest.
        assert_eq!(day_shows(5, 120., 60., 84., 20., 3), DayShows::Chips { shown: 2, more: 3 });
        // Too narrow, or too low: dots.
        assert_eq!(day_shows(5, 60., 60., 84., 20., 3), DayShows::Dots { shown: 3, more: 2 });
        assert_eq!(day_shows(1, 120., 10., 84., 20., 3), DayShows::Dots { shown: 1, more: 0 });
        assert_eq!(day_shows(0, 60., 60., 84., 20., 3), DayShows::Dots { shown: 0, more: 0 });
    }
}
