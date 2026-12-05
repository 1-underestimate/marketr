//! What the Analytics view shows, worked out without a window: which posts
//! it lists and with which numbers, how the list is filtered and sorted,
//! the totals, the weekly bars, which columns a pane has room for, and the
//! CSV of the list.
//!
//! The numbers are the ones the user wrote into each post's `## Results`
//! table (app-core's `posts::results`); a post's number now is its newest
//! row per platform, summed over the platforms shown. Nothing here reads a
//! platform or writes a file.

use app_core::posts::results::{Number, csv_line};
use app_core::posts::{Day, PostEntry, PostStatus};
use gpui_kit::Hsla;
use gpui_kit::component::ThemeColor;

use crate::post_flow;
use crate::post_plan;
use crate::social;
use crate::ui;

/// The numbers the list shows, as the results tables name them, in the
/// list's order.
pub const METRICS: [&str; 4] = ["views", "likes", "comments", "shares"];
/// Their names on screen and in the CSV's first line.
pub const METRIC_LABELS: [&str; 4] = ["Views", "Likes", "Comments", "Shares"];
/// The most weeks the chart is worked out for (ten years); the pane shows
/// the newest that fit.
const MAX_WEEKS: usize = 520;

/// How far back the list goes, by the day a post went out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    Week,
    Month,
    Quarter,
    #[default]
    All,
}

impl Period {
    pub const ALL: [Period; 4] = [Period::Week, Period::Month, Period::Quarter, Period::All];

    pub fn label(self) -> &'static str {
        match self {
            Period::Week => "Last 7 days",
            Period::Month => "Last 30 days",
            Period::Quarter => "Last 90 days",
            Period::All => "All time",
        }
    }

    /// The first day in the period, today being its last; `None` for all
    /// time.
    pub fn since(self, today: Day) -> Option<Day> {
        let days = match self {
            Period::Week => 7,
            Period::Month => 30,
            Period::Quarter => 90,
            Period::All => return None,
        };
        today.add_days(1 - days)
    }
}

/// What the list shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    /// One platform's posts and numbers; `None` for every platform.
    pub platform: Option<String>,
    pub period: Period,
    /// One campaign's posts; `None` for every post.
    pub campaign: Option<String>,
}

/// The order of the list: newest first, or the largest of a number first
/// (an index into [`METRICS`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Date,
    Metric(usize),
}

impl Sort {
    /// The number the chart shows: the one sorted by, views otherwise.
    pub fn metric(self) -> usize {
        match self {
            Sort::Date => 0,
            Sort::Metric(at) => at.min(METRICS.len() - 1),
        }
    }
}

/// A post as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The post's file, inside the folder.
    pub path: String,
    /// The day it went out (its `date`).
    pub date: Option<Day>,
    /// Its title, else its first line, else its file name.
    pub title: String,
    /// Its platforms' ids, in the sites' order.
    pub platforms: Vec<String>,
    /// Per [`METRICS`]: the newest number of each platform shown, summed.
    pub values: [Option<Number>; 4],
    /// Whether any platform shown has a row of results: a post without one
    /// says "No results yet" instead of numbers.
    pub has_results: bool,
}

/// The posts the list shows, newest first: each posted post, and each post
/// with results whatever its status, that the filter lets through. With a
/// platform chosen, a post is listed if it is for that platform or has
/// numbers for it, and only that platform's numbers count.
pub fn rows(entries: &[PostEntry], filter: &Filter, today: Day) -> Vec<Row> {
    let since = filter.period.since(today);
    let platform = filter.platform.as_deref();
    let mut rows: Vec<Row> = entries
        .iter()
        .filter(|entry| {
            let post = &entry.post;
            let results = &post.results;
            (post.status == PostStatus::Posted || !results.is_empty())
                && post_flow::in_campaign(post, filter.campaign.as_deref())
                && match since {
                    Some(since) => post.date.is_some_and(|date| date >= since),
                    None => true,
                }
                && platform.is_none_or(|platform| {
                    post.has_platform(platform) || !results.newest_on(Some(platform)).is_empty()
                })
        })
        .map(|entry| {
            let results = &entry.post.results;
            Row {
                path: entry.path.as_str().to_string(),
                date: entry.post.date,
                title: label(entry),
                platforms: social::SITES
                    .iter()
                    .filter(|site| entry.post.has_platform(site.id))
                    .map(|site| site.id.to_string())
                    .collect(),
                values: METRICS.map(|metric| results.total(metric, platform)),
                has_results: !results.newest_on(platform).is_empty(),
            }
        })
        .collect();
    sort(&mut rows, Sort::Date);
    rows
}

/// What a post is called in the list: its title, else the first line of
/// its text, else its file name.
pub fn label(entry: &PostEntry) -> String {
    let title = entry.post.title.trim();
    if !title.is_empty() {
        return title.to_string();
    }
    match entry.post.base.lines().map(str::trim).find(|line| !line.is_empty()) {
        Some(line) => line.to_string(),
        None => post_plan::display_title(entry),
    }
}

/// Sorts the list: by day, newest first (posts without a day last); or by
/// a number, the largest first, then the posts with results but not that
/// number, then those without results, each by day.
pub fn sort(rows: &mut [Row], sort: Sort) {
    let by_date = |a: &Row, b: &Row| match (a.date, b.date) {
        (Some(a), Some(b)) => b.cmp(&a),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    };
    match sort {
        Sort::Date => rows.sort_by(|a, b| by_date(a, b).then_with(|| a.title.cmp(&b.title))),
        Sort::Metric(at) => {
            let at = at.min(METRICS.len() - 1);
            rows.sort_by(|a, b| match (a.values[at], b.values[at]) {
                (Some(x), Some(y)) => y.cmp(&x).then_with(|| by_date(a, b)),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                // Posts with results first, then those with none yet.
                (None, None) => b
                    .has_results
                    .cmp(&a.has_results)
                    .then_with(|| by_date(a, b))
                    .then_with(|| a.title.cmp(&b.title)),
            });
        }
    }
}

/// Each number summed over the rows; `None` where no row has it.
pub fn totals(rows: &[Row]) -> [Option<Number>; 4] {
    let mut out = [None; 4];
    for row in rows {
        for (total, value) in out.iter_mut().zip(row.values) {
            if let Some(value) = value {
                *total = Some(total.map_or(value, |sum: Number| sum.saturating_add(value)));
            }
        }
    }
    out
}

/// The Monday of `day`'s week.
pub fn week_of(day: Day) -> Day {
    day.add_days(-i64::from(day.weekday())).unwrap_or(day)
}

/// A week of the chart: its Monday, and the chosen number of the posts
/// that went out that week, summed (`None`: none of them has it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Week {
    pub start: Day,
    pub total: Option<Number>,
}

/// The chart: every week from the period's first (or the first post's) to
/// this one, oldest first, with number `metric` of the rows summed per
/// week of the day they went out. Empty when no row has the number.
pub fn weekly(rows: &[Row], metric: usize, period: Period, today: Day) -> Vec<Week> {
    let metric = metric.min(METRICS.len() - 1);
    let dated: Vec<(Day, Number)> = rows
        .iter()
        .filter_map(|row| Some((row.date?, row.values[metric]?)))
        .collect();
    let Some(first) = dated.iter().map(|(day, _)| *day).min() else {
        return Vec::new();
    };
    let last = dated.iter().map(|(day, _)| *day).max().unwrap_or(first).max(today);
    let start = week_of(period.since(today).unwrap_or(first).min(first));
    let end = week_of(last);
    let mut weeks = Vec::new();
    let mut at = start;
    while at <= end {
        weeks.push(Week { start: at, total: None });
        match at.add_days(7) {
            Some(next) => at = next,
            None => break,
        }
    }
    // The newest weeks, when there are too many to draw.
    if weeks.len() > MAX_WEEKS {
        weeks.drain(..weeks.len() - MAX_WEEKS);
    }
    for (day, value) in dated {
        let start = week_of(day);
        if let Some(week) = weeks.iter_mut().find(|week| week.start == start) {
            week.total = Some(week.total.map_or(value, |sum| sum.saturating_add(value)));
        }
    }
    weeks
}

/// How many weeks a chart `width` wide can draw, each bar at least
/// `ui::ANALYTICS_BAR_MIN_WIDTH` with its gap.
pub fn weeks_that_fit(width: f32) -> usize {
    let each = ui::ANALYTICS_BAR_MIN_WIDTH + ui::ANALYTICS_BAR_GAP;
    if width <= 0. {
        return 0;
    }
    ((width + ui::ANALYTICS_BAR_GAP) / each).floor().max(0.) as usize
}

/// The bars' colour: the quiet text colour (orange means "here now").
pub fn bar_colour(theme: &ThemeColor) -> Hsla {
    theme.muted_foreground
}

/// Which columns a list `width` wide (the pane's) has room for, besides
/// the post's first line: one number first, then the day, then the other
/// numbers, then the platforms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    pub date: bool,
    pub numbers: usize,
    pub platforms: bool,
}

pub fn columns(width: f32) -> Columns {
    let mut room = width - 2. * ui::ANALYTICS_PADDING - 2. * ui::ANALYTICS_ROW_PADDING_X - ui::ANALYTICS_TITLE_MIN_WIDTH;
    let mut take = |column: f32| {
        let need = column + ui::ANALYTICS_COLUMN_GAP;
        let fits = room >= need;
        if fits {
            room -= need;
        }
        fits
    };
    let mut numbers = usize::from(take(ui::ANALYTICS_NUMBER_WIDTH));
    let date = take(ui::ANALYTICS_DATE_WIDTH);
    while numbers > 0 && numbers < METRICS.len() && take(ui::ANALYTICS_NUMBER_WIDTH) {
        numbers += 1;
    }
    let platforms = numbers == METRICS.len() && take(ui::ANALYTICS_PLATFORMS_WIDTH);
    Columns {
        date,
        numbers: numbers.max(1),
        platforms,
    }
}

/// The numbers shown when only `count` fit: the one sorted by, then the
/// others in the list's order, shown in the list's order.
pub fn shown_metrics(sort: Sort, count: usize) -> Vec<usize> {
    let count = count.clamp(1, METRICS.len());
    let chosen = sort.metric();
    let mut shown = vec![chosen];
    shown.extend((0..METRICS.len()).filter(|at| *at != chosen).take(count - 1));
    shown.sort_unstable();
    shown
}

/// The list as a CSV, as it shows: a line of names, then a line per post
/// (its day, its first line, its platforms, the four numbers, its file).
/// Lines end with `\n`; the file writer makes them CRLF.
pub fn csv(rows: &[Row]) -> String {
    let mut head = vec!["date", "post", "platforms"];
    head.extend(METRIC_LABELS);
    head.push("file");
    let head: Vec<String> = head.iter().map(|name| name.to_lowercase()).collect();
    let mut out = csv_line(&head);
    for row in rows {
        let mut cells = vec![
            row.date.map(|day| day.to_string()).unwrap_or_default(),
            row.title.clone(),
            row.platforms
                .iter()
                .map(|id| post_flow::platform_name(id).to_string())
                .collect::<Vec<_>>()
                .join(", "),
        ];
        cells.extend(row.values.iter().map(|value| value.map(|n| n.to_string()).unwrap_or_default()));
        cells.push(row.path.clone());
        out.push_str(&csv_line(&cells));
    }
    out
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use app_core::RelPath;
    use app_core::posts::PostFile;

    use super::*;

    fn day(text: &str) -> Day {
        Day::parse(text).unwrap()
    }

    fn n(value: u64) -> Option<Number> {
        Some(Number::whole(value))
    }

    /// A post at `posts/<name>.md` from its file's text.
    fn entry(name: &str, text: &str) -> PostEntry {
        let file = PostFile::parse(text, post_plan::platforms()).unwrap_or_else(|| panic!("not a post: {text}"));
        PostEntry {
            path: RelPath::new(&format!("posts/{name}.md")).unwrap(),
            post: file.post().clone(),
            modified: Some(SystemTime::UNIX_EPOCH),
        }
    }

    fn post(title: &str, status: &str, date: &str, platforms: &str, campaign: &str, results: &str) -> String {
        let mut text = format!("---\ntype: post\ntitle: {title}\nstatus: {status}\n");
        if !date.is_empty() {
            text.push_str(&format!("date: {date}\n"));
        }
        text.push_str(&format!("platforms: [{platforms}]\n"));
        if !campaign.is_empty() {
            text.push_str(&format!("campaign: {campaign}\n"));
        }
        text.push_str("---\nThe text.\n");
        if !results.is_empty() {
            text.push_str("\n## Results\n| date | platform | views | likes | comments | shares |\n|---|---|---|---|---|---|\n");
            text.push_str(results);
        }
        text
    }

    /// Six posts: two campaigns, several platforms, one without results,
    /// one draft with results, one idea without.
    fn folder() -> Vec<PostEntry> {
        vec![
            entry(
                "launch",
                &post(
                    "Launch",
                    "posted",
                    "2026-12-01",
                    "x, instagram",
                    "Winter",
                    "| 2026-12-02 | x | 1000 | 10 | 1 | 1 |\n| 2026-12-04 | x | 1500 | 20 | 2 | 2 |\n| 2026-12-02 | instagram | 300 | 30 | 3 | |\n",
                ),
            ),
            entry("teaser", &post("Teaser", "posted", "2026-11-20", "tiktok", "Winter", "| 2026-11-21 | tiktok | 5000 | 400 | | 9 |\n")),
            entry("quiet", &post("Quiet", "posted", "2026-12-03", "x", "Spring", "")),
            entry("old", &post("Old", "posted", "2026-06-01", "x", "", "| 2026-06-02 | x | 50 | 1 | 0 | 0 |\n")),
            entry("draft", &post("Draft", "draft", "2026-12-04", "threads", "", "| 2026-12-05 | threads | 70 | 7 | | |\n")),
            entry("idea", &post("Idea", "idea", "", "x", "", "")),
        ]
    }

    const TODAY: &str = "2026-12-05";

    fn titles(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.title.as_str()).collect()
    }

    #[test]
    fn posted_posts_and_posts_with_results_are_listed_newest_first() {
        let list = rows(&folder(), &Filter::default(), day(TODAY));
        assert_eq!(titles(&list), ["Draft", "Quiet", "Launch", "Teaser", "Old"]);
        let launch = &list[2];
        // The newest row of each platform, summed: X's Dec 4 and Instagram.
        assert_eq!(launch.values, [n(1800), n(50), n(5), n(2)]);
        assert_eq!(launch.platforms, ["instagram", "x"]);
        assert!(launch.has_results);
        let quiet = &list[1];
        assert!(!quiet.has_results);
        assert_eq!(quiet.values, [None; 4]);
    }

    #[test]
    fn a_platform_counts_only_its_own_numbers() {
        let filter = Filter {
            platform: Some("instagram".into()),
            ..Filter::default()
        };
        let list = rows(&folder(), &filter, day(TODAY));
        assert_eq!(titles(&list), ["Launch"]);
        assert_eq!(list[0].values, [n(300), n(30), n(3), None]);
        let filter = Filter {
            platform: Some("x".into()),
            ..Filter::default()
        };
        let list = rows(&folder(), &filter, day(TODAY));
        assert_eq!(titles(&list), ["Quiet", "Launch", "Old"]);
        assert_eq!(list[1].values[0], n(1500));
    }

    #[test]
    fn the_period_and_the_campaign_narrow_the_list() {
        let today = day(TODAY);
        let week = Filter {
            period: Period::Week,
            ..Filter::default()
        };
        assert_eq!(titles(&rows(&folder(), &week, today)), ["Draft", "Quiet", "Launch"]);
        let month = Filter {
            period: Period::Month,
            ..Filter::default()
        };
        assert_eq!(titles(&rows(&folder(), &month, today)), ["Draft", "Quiet", "Launch", "Teaser"]);
        let winter = Filter {
            campaign: Some("Winter".into()),
            ..Filter::default()
        };
        assert_eq!(titles(&rows(&folder(), &winter, today)), ["Launch", "Teaser"]);
        assert_eq!(Period::Week.since(today), Some(day("2026-11-29")));
        assert_eq!(Period::All.since(today), None);
    }

    #[test]
    fn sorting_by_a_number_puts_the_largest_first_and_no_results_last() {
        let mut list = rows(&folder(), &Filter::default(), day(TODAY));
        sort(&mut list, Sort::Metric(1));
        assert_eq!(titles(&list), ["Teaser", "Launch", "Draft", "Old", "Quiet"]);
        sort(&mut list, Sort::Metric(3));
        // Shares: Teaser 9, Launch 2, Old 0; Draft has results but no
        // shares, then Quiet, which has no results.
        assert_eq!(titles(&list), ["Teaser", "Launch", "Old", "Draft", "Quiet"]);
        sort(&mut list, Sort::Metric(2));
        // Comments: Launch 5, Old 0; Draft (Dec 4) and Teaser (Nov 20)
        // have results without comments; Quiet (Dec 3) has none, so it is
        // last although it is newer than Teaser.
        assert_eq!(titles(&list), ["Launch", "Old", "Draft", "Teaser", "Quiet"]);
        sort(&mut list, Sort::Date);
        assert_eq!(titles(&list), ["Draft", "Quiet", "Launch", "Teaser", "Old"]);
        assert_eq!(Sort::Date.metric(), 0);
        assert_eq!(Sort::Metric(9).metric(), 3);
    }

    #[test]
    fn totals_are_sums_and_none_when_nothing_has_the_number() {
        let list = rows(&folder(), &Filter::default(), day(TODAY));
        assert_eq!(totals(&list), [n(6920), n(458), n(5), n(11)]);
        let quiet: Vec<Row> = list.iter().filter(|row| !row.has_results).cloned().collect();
        assert_eq!(totals(&quiet), [None; 4]);
        assert_eq!(totals(&[]), [None; 4]);
    }

    #[test]
    fn weeks_run_from_the_first_post_to_this_week_with_gaps() {
        let list = rows(&folder(), &Filter::default(), day(TODAY));
        let weeks = weekly(&list, 0, Period::All, day(TODAY));
        assert_eq!(weeks.first().unwrap().start, day("2026-06-01"));
        assert_eq!(weeks.last().unwrap().start, day("2026-11-30"));
        assert_eq!(weeks.len(), 27);
        assert_eq!(weeks[0].total, n(50));
        assert_eq!(weeks[1].total, None);
        // Teaser, the week of Nov 16; Launch and Draft, this week.
        assert_eq!(weeks[weeks.len() - 3].total, n(5000));
        assert_eq!(weeks[weeks.len() - 1].total, n(1870));
        // The period starts the chart even before the first post.
        let month = Filter {
            period: Period::Month,
            ..Filter::default()
        };
        let weeks = weekly(&rows(&folder(), &month, day(TODAY)), 0, Period::Month, day(TODAY));
        assert_eq!(weeks.first().unwrap().start, day("2026-11-02"));
        // No numbers, no chart.
        let quiet: Vec<Row> = list.iter().filter(|row| !row.has_results).cloned().collect();
        assert!(weekly(&quiet, 0, Period::All, day(TODAY)).is_empty());
        assert_eq!(week_of(day("2026-12-06")), day("2026-11-30"));
        assert_eq!(week_of(day("2026-11-30")), day("2026-11-30"));
    }

    #[test]
    fn a_narrow_pane_keeps_the_chosen_number_and_drops_platforms_first() {
        let wide = columns(900.);
        assert_eq!(
            wide,
            Columns {
                date: true,
                numbers: 4,
                platforms: true
            }
        );
        let middle = columns(520.);
        assert!(middle.date && !middle.platforms);
        assert!((1..4).contains(&middle.numbers), "{middle:?}");
        let narrow = columns(320.);
        assert_eq!(narrow.numbers, 1);
        assert!(!narrow.platforms);
        let tiny = columns(100.);
        assert_eq!(
            tiny,
            Columns {
                date: false,
                numbers: 1,
                platforms: false
            }
        );
        assert_eq!(shown_metrics(Sort::Metric(2), 1), [2]);
        assert_eq!(shown_metrics(Sort::Metric(2), 2), [0, 2]);
        assert_eq!(shown_metrics(Sort::Date, 4), [0, 1, 2, 3]);
        assert_eq!(shown_metrics(Sort::Metric(3), 0), [3]);
    }

    #[test]
    fn the_chart_draws_as_many_weeks_as_fit() {
        assert_eq!(weeks_that_fit(0.), 0);
        assert_eq!(weeks_that_fit(ui::ANALYTICS_BAR_MIN_WIDTH), 1);
        let each = ui::ANALYTICS_BAR_MIN_WIDTH + ui::ANALYTICS_BAR_GAP;
        assert_eq!(weeks_that_fit(each * 10. - ui::ANALYTICS_BAR_GAP), 10);
    }

    #[test]
    fn the_csv_is_the_list_with_its_cells_guarded() {
        let mut list = rows(&folder(), &Filter::default(), day(TODAY));
        list.truncate(3);
        list[1].title = "=cmd, \"quoted\"".into();
        let csv = csv(&list);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], "date,post,platforms,views,likes,comments,shares,file");
        assert_eq!(lines[1], "2026-12-04,Draft,Threads,70,7,,,posts/draft.md");
        assert_eq!(lines[2], "2026-12-03,\"'=cmd, \"\"quoted\"\"\",X,,,,,posts/quiet.md");
        assert_eq!(lines[3], "2026-12-01,Launch,\"Instagram, X\",1800,50,5,2,posts/launch.md");
        assert!(csv.ends_with('\n'));
    }

    #[test]
    fn a_post_without_a_title_is_named_by_its_first_line() {
        let untitled = entry("untitled", "---\ntype: post\nstatus: posted\n---\n\n  First line here  \nsecond\n");
        assert_eq!(label(&untitled), "First line here");
        let empty = entry("empty-one", "---\ntype: post\nstatus: posted\n---\n");
        assert_eq!(label(&empty), "empty-one");
    }

    #[test]
    fn the_bars_read_on_both_themes_and_the_icons_are_bundled() {
        use std::rc::Rc;

        use gpui_kit::AssetSource as _;
        use gpui_kit::component::{Theme, ThemeConfig, ThemeMode};

        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut base = ThemeConfig::default();
            base.mode = mode;
            let accent = if mode.is_dark() { &ui::DARK_ACCENT } else { &ui::LIGHT_ACCENT };
            let surfaces = if mode.is_dark() { &ui::DARK_SURFACES } else { &ui::LIGHT_SURFACES };
            let mut config = ui::accent_config(&base, accent);
            ui::apply_surfaces(&mut config, surfaces);
            let mut theme = Theme::default();
            theme.apply_config(&Rc::new(config));
            let bar = bar_colour(&theme);
            // Bars are graphics: 3:1 on the card, and not the orange of
            // "here now".
            let ratio = ui::contrast(bar, theme.background);
            assert!(ratio >= 3., "{mode:?}: the bars are {ratio:.2}:1 on the card");
            assert_ne!(bar, theme.primary);
        }
        for path in [ui::ANALYTICS_EXPORT_ICON, ui::ADD_RESULTS_ICON] {
            assert!(crate::assets::Assets.load(path).ok().flatten().is_some(), "no icon at {path}");
        }
    }
}
