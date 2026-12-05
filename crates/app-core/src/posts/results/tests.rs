//! The `## Results` table: reading it leniently, adding a row without
//! touching anything else, the sections it ends, and writing results out
//! as CSV.

use std::fs;

use super::*;
use crate::posts::{Post, PostStatus};

/// The platforms as the app lists them: id and heading name.
const PLATFORMS: &[(&str, &str)] = &[
    ("instagram", "Instagram"),
    ("x", "X"),
    ("tiktok", "TikTok"),
    ("threads", "Threads"),
    ("youtube", "YouTube"),
];

const EXAMPLE: &str = "---
type: post
title: Launch teaser
status: posted
date: 2026-12-05
platforms: [x, instagram]
---
The text every platform starts from.

## X
A shorter version for X.

## Results
| date | platform | views | likes | comments | shares |
|---|---|---|---|---|---|
| 2026-12-06 | x | 1200 | 34 | 3 | 5 |
";

fn parse(text: &str) -> PostFile {
    PostFile::parse(text, PLATFORMS).unwrap_or_else(|| panic!("not a post:\n{text}"))
}

fn day(text: &str) -> Day {
    Day::parse(text).unwrap_or_else(|| panic!("not a day: {text}"))
}

fn n(text: &str) -> Number {
    Number::parse(text).unwrap_or_else(|| panic!("not a number: {text}"))
}

/// The results of a post whose `## Results` section holds `section`.
fn results_of(section: &str) -> Results {
    parse(&format!("---\ntype: post\n---\nbase\n\n## Results\n{section}")).post().results.clone()
}

fn new_row(date: &str, platform: &str, values: &[(&str, &str)]) -> NewResult {
    NewResult {
        date: day(date),
        platform: platform.into(),
        values: values.iter().map(|(name, value)| ((*name).to_owned(), n(value))).collect(),
    }
}

/// Every line of `before` is in `after` in its order, and `after` has
/// exactly the lines `added` more, in one run.
fn only_added(before: &str, after: &str, added: &[&str]) {
    let old: Vec<&str> = before.split('\n').collect();
    let new: Vec<&str> = after.split('\n').collect();
    assert_eq!(new.len(), old.len() + added.len(), "{after}");
    let at = old.iter().zip(&new).position(|(a, b)| a != b).unwrap_or(old.len());
    assert_eq!(&new[at..at + added.len()], added, "{after}");
    assert_eq!(&new[..at], &old[..at]);
    assert_eq!(&new[at + added.len()..], &old[at..]);
}

// --- Numbers ----------------------------------------------------------------

#[test]
fn numbers_read_the_way_platforms_show_them() {
    assert_eq!(n("1200"), Number::whole(1200));
    assert_eq!(n(" 1200 "), Number::whole(1200));
    assert_eq!(n("1,200"), Number::whole(1200));
    assert_eq!(n("12,345,678"), Number::whole(12_345_678));
    assert_eq!(n("1 200"), Number::whole(1200));
    assert_eq!(n("1\u{a0}200"), Number::whole(1200));
    assert_eq!(n("1.2k"), Number::whole(1200));
    assert_eq!(n("1.2K"), Number::whole(1200));
    assert_eq!(n("12k"), Number::whole(12_000));
    assert_eq!(n("3m"), Number::whole(3_000_000));
    assert_eq!(n("1.25M"), Number::whole(1_250_000));
    assert_eq!(n("1,200k"), Number::whole(1_200_000));
    assert_eq!(n("1.2 k"), Number::whole(1200));
    assert_eq!(n("0"), Number::whole(0));
    assert_eq!(n("4.5").to_string(), "4.5");
    assert_eq!(n("1.2345k").to_string(), "1234.5");
    for bad in [
        "", " ", "k", "m", "1,2", "1,20", "1200,", ",200", "1234,567", "1.", ".5", "-5", "+5", "1e3", "1.2.3", "12%",
        "１２", "1.2kk", "1 2", "x", "1,200.5.1", "9999999999999999",
    ] {
        assert_eq!(Number::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn numbers_show_plain_for_files_and_grouped_for_the_screen() {
    assert_eq!(n("1200").to_string(), "1200");
    assert_eq!(n("1,234,567").grouped(), "1,234,567");
    assert_eq!(n("999").grouped(), "999");
    assert_eq!(n("4.5").grouped(), "4.5");
    assert_eq!(n("1234.25").grouped(), "1,234.25");
    assert_eq!(Number::whole(2).saturating_add(n("0.5")).to_string(), "2.5");
    assert_eq!(Number::whole(u64::MAX).saturating_add(Number::whole(1)), Number::whole(u64::MAX));
    assert!(n("12") > n("9.5"));
}

// --- Reading ----------------------------------------------------------------

#[test]
fn the_example_reads_as_written() {
    let file = parse(EXAMPLE);
    let results = file.results();
    assert_eq!(results.table, Table::Readable);
    assert_eq!(results.columns, ["views", "likes", "comments", "shares"]);
    assert_eq!(results.unreadable, 0);
    assert_eq!(
        results.rows,
        [ResultRow {
            date: day("2026-12-06"),
            platform: "x".into(),
            values: vec![Some(n("1200")), Some(n("34")), Some(n("3")), Some(n("5"))],
        }]
    );
    assert_eq!(results.total("views", None), Some(n("1200")));
    assert_eq!(results.total("Likes", Some("X")), Some(n("34")));
    // The text that goes out never holds the table.
    assert_eq!(file.post().text_for("x"), "A shorter version for X.");
    assert_eq!(file.post().text_for("instagram"), "The text every platform starts from.");
}

#[test]
fn headers_read_in_any_case_order_and_spacing_and_other_columns_are_kept() {
    let results = results_of(
        "|  Platform | VIEWS| Date |Saves | watch time |\n| :-- | --: | :-: | --- | - |\n| Instagram | 1.2k | 2026-12-06 | 7 | 3.5 |\n",
    );
    assert_eq!(results.table, Table::Readable);
    assert_eq!(results.columns, ["VIEWS", "Saves", "watch time"]);
    let row = &results.rows[0];
    assert_eq!(row.platform, "instagram");
    assert_eq!(results.value(row, "views"), Some(n("1200")));
    assert_eq!(results.value(row, "Watch Time"), Some(n("3.5")));
    assert_eq!(results.value(row, "likes"), None);
    // A new row offers the known columns the table has, as it names them.
    assert_eq!(results.fields(), ["VIEWS", "Saves"]);
    // No pipes at the ends is a table too.
    let bare = results_of("date | platform | views\n--- | --- | ---\n2026-12-06 | tiktok | 9\n");
    assert_eq!(bare.rows[0].platform, "tiktok");
    assert_eq!(bare.total("views", None), Some(n("9")));
}

#[test]
fn empty_cells_are_no_number_and_unknown_platforms_keep_their_name() {
    let results = results_of(
        "| date | platform | views | likes |\n|---|---|---|---|\n| 2026-12-06 | LinkedIn |  | 4 |\n| 2026-12-06 | x | | |\n",
    );
    assert_eq!(results.unreadable, 0);
    assert_eq!(results.rows[0].platform, "LinkedIn");
    assert_eq!(results.rows[0].values, [None, Some(n("4"))]);
    assert_eq!(results.rows[1].values, [None, None]);
    assert_eq!(results.total("views", None), None);
    assert_eq!(results.total("likes", None), Some(n("4")));
    assert_eq!(results.total("likes", Some("linkedin")), Some(n("4")));
}

#[test]
fn rows_that_can_not_be_read_are_counted_and_the_rest_still_read() {
    let section = "| date | platform | views |\n|---|---|---|\n\
        | 2026-12-06 | x | 10 |\n\
        | 2026-13-01 | x | 11 |\n\
        | yesterday | x | 12 |\n\
        | 2026-12-07 | x |\n\
        | 2026-12-07 | x | 1 | 2 |\n\
        | 2026-12-07 | x | lots |\n\
        | 2026-12-07 |  | 3 |\n\
        | 2026-12-08 | instagram | 1,200 |\n\
        \n\
        | 2026-12-09 | x | 99 |\n\
        Some words after the table.\n";
    let results = results_of(section);
    assert_eq!(results.table, Table::Readable);
    assert_eq!(results.rows.len(), 2);
    // Six bad rows in the table, and one cut off from it by a blank line.
    assert_eq!(results.unreadable, 7);
    assert_eq!(results.total("views", None), Some(n("1210")));
}

#[test]
fn a_table_whose_header_can_not_be_read_reads_nothing() {
    for section in [
        // No platform column.
        "| date | views |\n|---|---|\n| 2026-12-06 | 1 |\n",
        // No date column.
        "| platform | views |\n|---|---|\n| x | 1 |\n",
        // No line under the header.
        "| date | platform | views |\n| 2026-12-06 | x | 1 |\n",
        // The line under the header has another width.
        "| date | platform | views |\n|---|---|\n| 2026-12-06 | x | 1 |\n",
        // A name twice.
        "| date | platform | views | Views |\n|---|---|---|---|\n| 2026-12-06 | x | 1 | 2 |\n",
        // A column without a name.
        "| date | platform | |\n|---|---|---|\n| 2026-12-06 | x | 1 |\n",
        // Words with a bar in them before any table.
        "Views | likes went up.\n",
    ] {
        let results = results_of(section);
        assert_eq!(results.table, Table::Unreadable, "{section}");
        assert!(results.rows.is_empty(), "{section}");
        assert!(!results.can_add());
        assert!(results.fields().is_empty());
    }
    assert_eq!(results_of("| date | platform |\n|---|---|\n| a | b |\n| c | d |\n").unreadable, 2);
    assert_eq!(results_of("| date | views |\n|---|---|\n| a | b |\n").unreadable, 1);
}

#[test]
fn no_section_or_no_table_is_no_results_not_zeros() {
    for text in [
        "---\ntype: post\n---\nbase\n",
        "---\ntype: post\n---\nbase\n\n## Results\n",
        "---\ntype: post\n---\nbase\n\n## Results\nNothing yet; check on Friday.\n",
    ] {
        let file = parse(text);
        let results = &file.post().results;
        assert_eq!(results.table, Table::None, "{text}");
        assert!(results.is_empty());
        assert_eq!(results.total("views", None), None);
        assert!(results.newest().is_empty());
        assert_eq!(results.fields(), NEW_TABLE_COLUMNS);
        assert!(results.can_add());
    }
    // A header with no rows yet is a table without results.
    let empty = results_of("| date | platform | views |\n|---|---|---|\n");
    assert_eq!(empty.table, Table::Readable);
    assert!(empty.is_empty());
}

#[test]
fn the_newest_row_of_a_platform_is_its_numbers_now() {
    let results = results_of(
        "| date | platform | views | likes |\n|---|---|---|---|\n\
         | 2026-12-08 | x | 300 | 9 |\n\
         | 2026-12-06 | x | 100 | 1 |\n\
         | 2026-12-06 | instagram | 50 | |\n\
         | 2026-12-06 | Instagram | 70 | 2 |\n\
         | 2026-12-07 | tiktok | 5 | 1 |\n",
    );
    let newest: Vec<(&str, Option<Number>)> = results
        .newest()
        .iter()
        .map(|row| (row.platform.as_str(), results.value(row, "views")))
        .collect();
    // In the order the platforms first appear; the later row of the same
    // day wins.
    assert_eq!(
        newest,
        [("x", Some(n("300"))), ("instagram", Some(n("70"))), ("tiktok", Some(n("5")))]
    );
    assert_eq!(results.total("views", None), Some(n("375")));
    assert_eq!(results.total("likes", None), Some(n("12")));
    assert_eq!(results.total("views", Some("instagram")), Some(n("70")));
    assert_eq!(results.total("views", Some("threads")), None);
    assert_eq!(results.newest_on(Some("x")).len(), 1);
}

#[test]
fn results_end_every_text_before_them_in_both_orders_with_review() {
    let parts = [
        "---\ntype: post\nstatus: posted\nplatforms: [x]\n---\nbase text\n\n",
        "## X\nx text\n\n### Reply\nthe reply\n\n",
    ];
    let review = "## Review\nlooks fine\n\n";
    let results = "## Results\n| date | platform | views |\n|---|---|---|\n| 2026-12-06 | x | 10 |\n\n";
    for (tail, label) in [
        (format!("{review}{results}"), "review first"),
        (format!("{results}{review}"), "results first"),
    ] {
        let text = format!("{}{}{tail}", parts[0], parts[1]);
        let post = parse(&text).post().clone();
        assert_eq!(post.base, "base text", "{label}");
        assert_eq!(post.text_for("x"), "x text", "{label}");
        assert_eq!(post.reply("x"), Some("the reply"), "{label}");
        assert_eq!(post.review.as_deref(), Some("looks fine"), "{label}");
        assert_eq!(post.results.total("views", None), Some(n("10")), "{label}");
        // And straight after the base text, with no platform section.
        let text = format!("{}{tail}", parts[0]);
        let post = parse(&text).post().clone();
        assert_eq!(post.base, "base text", "{label}");
        assert_eq!(post.text_for("x"), "base text", "{label}");
        assert_eq!(post.review.as_deref(), Some("looks fine"), "{label}");
        assert_eq!(post.results.rows.len(), 1, "{label}");
    }
    // Results in a reply: the reply ends there.
    let text = format!("{}## X\nx\n### Reply\nr\n{results}", parts[0]);
    assert_eq!(parse(&text).post().reply("x"), Some("r"));
    // A table in fenced code is not the section.
    let fenced = format!("{}```\n## Results\n```\n", parts[0]);
    assert!(parse(&fenced).post().base.contains("## Results"));
    assert_eq!(parse(&fenced).post().results.table, Table::None);
}

#[test]
fn saving_a_post_keeps_its_results_byte_for_byte() {
    let file = parse(EXAMPLE);
    assert_eq!(file.render(file.post(), PLATFORMS), EXAMPLE);
    let mut post = file.post().clone();
    post.base = "A new base.".into();
    post.set_version("x", "New X text.");
    post.set_version("threads", "Threads text.");
    post.status = PostStatus::Posted;
    // The app never writes the results through a save.
    post.results = Results::default();
    let written = file.render(&post, PLATFORMS);
    assert!(written.ends_with(
        "## Threads\nThreads text.\n\n## Results\n| date | platform | views | likes | comments | shares |\n|---|---|---|---|---|---|\n| 2026-12-06 | x | 1200 | 34 | 3 | 5 |\n"
    ), "{written}");
    assert_eq!(parse(&written).post().results, file.post().results);
    // A new file and a post planned again have none.
    assert!(!file.post().to_markdown(PLATFORMS).contains("Results"));
    let again = file.post().planned_again("posts/a.md", day("2026-12-20"));
    assert_eq!(again.results, Results::default());
}

// --- Adding a row -----------------------------------------------------------

#[test]
fn a_row_goes_after_the_last_row_and_nothing_else_changes() {
    let file = parse(EXAMPLE);
    let row = new_row("2026-12-09", "instagram", &[("views", "2.5k"), ("likes", "80"), ("shares", "1,000")]);
    let written = file.with_result(&row).unwrap();
    only_added(EXAMPLE, &written, &["| 2026-12-09 | instagram | 2500 | 80 | | 1000 |"]);
    let back = parse(&written);
    assert_eq!(back.results().rows.len(), 2);
    assert_eq!(back.results().total("views", None), Some(n("3700")));
    // Again on the result: one more line, after it.
    let again = back.with_result(&new_row("2026-12-10", "x", &[("views", "1500")])).unwrap();
    only_added(&written, &again, &["| 2026-12-10 | x | 1500 | | | |"]);
    assert_eq!(parse(&again).results().total("views", Some("x")), Some(n("1500")));
}

#[test]
fn a_row_goes_into_the_table_even_with_more_after_it() {
    let text = "---\ntype: post\n---\nbase\n\n## Results\nCopied from the apps on Friday.\n\n| date | platform | views |\n| --- | --- | ---: |\n| 2026-12-06 | x | 10 |\n\nNotes under the table.\n\n## Review\nok\n";
    let written = parse(text).with_result(&new_row("2026-12-07", "x", &[("views", "12")])).unwrap();
    only_added(text, &written, &["| 2026-12-07 | x | 12 |"]);
    assert_eq!(parse(&written).post().review.as_deref(), Some("ok"));
}

#[test]
fn extra_columns_get_empty_cells_in_the_tables_order() {
    let text = "---\ntype: post\n---\n## Results\n| Platform | date | clicks | views | reach |\n|---|---|---|---|---|\n| x | 2026-12-06 | 1 | 2 | 3 |\n";
    let written = parse(text).with_result(&new_row("2026-12-07", "x", &[("VIEWS", "5")])).unwrap();
    only_added(text, &written, &["| x | 2026-12-07 | | 5 | |"]);
    assert_eq!(parse(&written).results().unreadable, 0);
    // A number for a column the table lacks is refused, and so is no
    // platform.
    assert_eq!(
        parse(text).with_result(&new_row("2026-12-07", "x", &[("likes", "5")])),
        Err(AddError::NoColumn("likes".into()))
    );
    assert_eq!(parse(text).with_result(&new_row("2026-12-07", " ", &[])), Err(AddError::BadPlatform));
}

#[test]
fn a_file_without_results_gets_the_section_at_its_very_end() {
    let row = new_row("2026-12-06", "x", &[("views", "1200"), ("likes", "34"), ("comments", "3"), ("shares", "5")]);
    let table = [
        "## Results",
        "| date | platform | views | likes | comments | shares |",
        "|---|---|---|---|---|---|",
        "| 2026-12-06 | x | 1200 | 34 | 3 | 5 |",
    ];
    // Ending with a line break: a blank line, then the section.
    let text = "---\ntype: post\nstatus: posted\n---\nThe post.\n\n## X\nFor X.\n";
    let written = parse(text).with_result(&row).unwrap();
    assert_eq!(written, format!("{text}\n{}\n", table.join("\n")));
    // Ending with a blank line already: none more.
    let text = "---\ntype: post\n---\nThe post.\n\n";
    assert_eq!(parse(text).with_result(&row).unwrap(), format!("{text}{}\n", table.join("\n")));
    // Without a final line break: still none at the end.
    let text = "---\ntype: post\n---\nThe post.";
    assert_eq!(parse(text).with_result(&row).unwrap(), format!("{text}\n\n{}", table.join("\n")));
    // Only frontmatter.
    let text = "---\ntype: post\n---\n";
    assert_eq!(parse(text).with_result(&row).unwrap(), format!("{text}\n{}\n", table.join("\n")));
    // A review section stays where it is; the results go after it.
    let text = "---\ntype: post\n---\nThe post.\n\n## Review\nok\n";
    let written = parse(text).with_result(&row).unwrap();
    assert_eq!(written, format!("{text}\n{}\n", table.join("\n")));
    assert_eq!(parse(&written).post().review.as_deref(), Some("ok"));
    assert_eq!(parse(&written).post().base, "The post.");
}

#[test]
fn a_missing_final_line_break_stays_missing_after_a_row() {
    let text = EXAMPLE.trim_end_matches('\n');
    let written = parse(text).with_result(&new_row("2026-12-07", "x", &[("views", "1")])).unwrap();
    assert_eq!(written, format!("{text}\n| 2026-12-07 | x | 1 | | | |"));
    assert_eq!(parse(&written).results().rows.len(), 2);
}

#[test]
fn a_section_without_a_table_gets_one_after_its_text() {
    let row = new_row("2026-12-06", "x", &[("views", "9")]);
    let block = "| date | platform | views | likes | comments | shares |\n|---|---|---|---|---|---|\n| 2026-12-06 | x | 9 | | | |\n";
    // After the words, a blank line between.
    let text = "---\ntype: post\n---\nbase\n\n## Results\nCheck on Friday.\n\n## Review\nok\n";
    assert_eq!(
        parse(text).with_result(&row).unwrap(),
        format!("---\ntype: post\n---\nbase\n\n## Results\nCheck on Friday.\n\n{block}\n## Review\nok\n")
    );
    // Right under the heading, and apart from the next heading.
    let text = "---\ntype: post\n---\nbase\n\n## Results\n## Review\nok\n";
    assert_eq!(
        parse(text).with_result(&row).unwrap(),
        format!("---\ntype: post\n---\nbase\n\n## Results\n{block}\n## Review\nok\n")
    );
    let text = "---\ntype: post\n---\nbase\n\n## Results\n";
    assert_eq!(parse(text).with_result(&row).unwrap(), format!("{text}{block}"));
    // The heading is the last line, with no line break.
    let text = "---\ntype: post\n---\nbase\n\n## Results";
    assert_eq!(
        parse(text).with_result(&row).unwrap(),
        format!("{text}\n{}", block.trim_end_matches('\n'))
    );
    // Words as the last line, with no line break.
    let text = "---\ntype: post\n---\n## Results\nsoon";
    assert_eq!(
        parse(text).with_result(&row).unwrap(),
        format!("{text}\n\n{}", block.trim_end_matches('\n'))
    );
}

#[test]
fn an_unreadable_table_is_never_written_to() {
    let text = "---\ntype: post\n---\n## Results\n| date | views |\n|---|---|\n| 2026-12-06 | 1 |\n";
    assert_eq!(
        parse(text).with_result(&new_row("2026-12-07", "x", &[("views", "2")])),
        Err(AddError::Unreadable)
    );
    // Unreadable rows alone do not stop a row: they stay as they are.
    let text = "---\ntype: post\n---\n## Results\n| date | platform | views |\n|---|---|---|\n| soon | x | 1 |\n";
    let written = parse(text).with_result(&new_row("2026-12-07", "x", &[("views", "2")])).unwrap();
    only_added(text, &written, &["| 2026-12-07 | x | 2 |"]);
    let back = parse(&written);
    assert_eq!((back.results().rows.len(), back.results().unreadable), (1, 1));
}

#[test]
fn every_prefix_with_results_parses_and_takes_a_row() {
    let sample = "\u{feff}---\ntype: post\nstatus: posted\nplatforms: [x]\n---\n本文\n\n## X\nx 👍🏽\n\n## Results\n| date | platform | views | likes |\n|:-|-:|--|--|\n| 2026-12-06 | x | 1,2k | 3 |\n| 2026-12-07 | X | 1.5k |  |\n\n## Review\nok\n";
    let row = new_row("2026-12-08", "x", &[("views", "2k")]);
    let mut added = 0;
    for (end, _) in sample.char_indices().chain([(sample.len(), ' ')]) {
        let prefix = &sample[..end];
        let Some(file) = PostFile::parse(prefix, PLATFORMS) else {
            continue;
        };
        assert_eq!(file.render(file.post(), PLATFORMS), prefix);
        if let Ok(written) = file.with_result(&row) {
            added += 1;
            let back = parse(&written);
            assert!(
                back.results().rows.iter().any(|kept| kept.date == row.date),
                "{prefix:?}\n---\n{written}"
            );
            // Only the table changed: every other part reads the same.
            assert_eq!(back.post().base, file.post().base, "{prefix:?}");
            assert_eq!(back.post().versions, file.post().versions, "{prefix:?}");
        }
    }
    assert!(added > 50, "{added}");
}

#[test]
fn odd_tables_do_not_panic() {
    for section in [
        "|", "||", "|\n|", "| |\n| |", "|-|", "\\|", "| date | platform |\n|-|-|\n|", "| date | platform |\n|-|-|\n| \\| | \\|\n",
        "| date | platform |\n|:|:|\n", "| date | platform | v |\n|---|---|---|\n| 2026-12-06 | x | 99999999999999999k |\n",
        "| date | platform | v |\n|---|---|---|\n| 2026-12-06 | x | 1.0000001 |\n", "\n\n\n|\n\n",
    ] {
        let text = format!("---\ntype: post\n---\n## Results\n{section}");
        let file = parse(&text);
        let _ = file.results().total("v", None);
        let _ = file.with_result(&new_row("2026-12-06", "x", &[]));
    }
}

// --- On disk ----------------------------------------------------------------

fn workspace() -> (tempfile::TempDir, Workspace) {
    let dir = tempfile::tempdir().unwrap();
    let workspace = Workspace::open(dir.path()).unwrap();
    (dir, workspace)
}

#[test]
fn adding_a_row_on_disk_keeps_the_line_ends_and_the_bom() {
    let (dir, ws) = workspace();
    fs::create_dir_all(dir.path().join("posts")).unwrap();
    let crlf = format!("\u{feff}{}", EXAMPLE.replace('\n', "\r\n"));
    fs::write(dir.path().join("posts/a.md"), &crlf).unwrap();
    let path = RelPath::new("posts/a.md").unwrap();
    let results = ws
        .add_post_result(&path, &new_row("2026-12-07", "x", &[("views", "1500")]), PLATFORMS)
        .unwrap();
    assert_eq!(results.total("views", None), Some(n("1500")));
    let after = fs::read_to_string(dir.path().join("posts/a.md")).unwrap();
    assert_eq!(after, format!("{crlf}| 2026-12-07 | x | 1500 | | | |\r\n"));
}

#[test]
fn a_file_that_is_not_a_post_or_has_a_broken_table_is_left_alone() {
    let (dir, ws) = workspace();
    fs::create_dir_all(dir.path().join("posts")).unwrap();
    let row = new_row("2026-12-07", "x", &[("views", "1")]);
    let note = "# Just a note\n\n## Results\n";
    fs::write(dir.path().join("posts/note.md"), note).unwrap();
    let path = RelPath::new("posts/note.md").unwrap();
    assert!(matches!(ws.add_post_result(&path, &row, PLATFORMS), Err(FsError::InvalidOperation { .. })));
    assert_eq!(fs::read_to_string(dir.path().join("posts/note.md")).unwrap(), note);
    let broken = "---\ntype: post\n---\n## Results\n| date | views |\n|---|---|\n";
    fs::write(dir.path().join("posts/broken.md"), broken).unwrap();
    let path = RelPath::new("posts/broken.md").unwrap();
    assert!(matches!(ws.add_post_result(&path, &row, PLATFORMS), Err(FsError::InvalidOperation { .. })));
    assert_eq!(fs::read_to_string(dir.path().join("posts/broken.md")).unwrap(), broken);
}

#[test]
fn the_listing_carries_each_posts_results() {
    let (dir, ws) = workspace();
    fs::create_dir_all(dir.path().join("posts")).unwrap();
    fs::write(dir.path().join("posts/a.md"), EXAMPLE).unwrap();
    let listed = ws.list_posts(PLATFORMS).unwrap();
    assert_eq!(listed[0].post.results.total("comments", None), Some(n("3")));
    assert_eq!(listed[0].post.status, PostStatus::Posted);
    let _: &Post = &listed[0].post;
}

// --- CSV --------------------------------------------------------------------

#[test]
fn csv_cells_are_quoted_and_formulas_kept_as_text() {
    assert_eq!(csv_line(&["a", "b c", "1200"]), "a,b c,1200\n");
    assert_eq!(csv_line(&["Hello, world", "say \"hi\"", "two\nlines"]), "\"Hello, world\",\"say \"\"hi\"\"\",\"two\nlines\"\n");
    assert_eq!(
        csv_line(&["=1+2", "+81 90", "-5", "@SUM(A1)", "\tx", "a=b", "日本語"]),
        "'=1+2,'+81 90,'-5,'@SUM(A1),'\tx,a=b,日本語\n"
    );
    assert_eq!(csv_line(&["=HYPERLINK(\"x\",\"y\")"]), "\"'=HYPERLINK(\"\"x\"\",\"\"y\"\")\"\n");
    assert_eq!(csv_line::<&str>(&[]), "\n");
    assert_eq!(csv_line(&[""]), "\n");
}

#[test]
fn a_csv_is_written_with_a_bom_and_crlf_and_never_over_a_file() {
    let (dir, ws) = workspace();
    let today = day("2026-12-04");
    let first = ws.create_results_csv(today, "date,post\n2026-12-06,Launch\n").unwrap();
    assert_eq!(first.as_str(), "exports/analytics-2026-12-04.csv");
    let bytes = fs::read(dir.path().join(first.as_str())).unwrap();
    assert_eq!(bytes, b"\xEF\xBB\xBFdate,post\r\n2026-12-06,Launch\r\n");
    let second = ws.create_results_csv(today, "x\n").unwrap();
    assert_eq!(second.as_str(), "exports/analytics-2026-12-04-2.csv");
    fs::write(dir.path().join("exports/analytics-2026-12-04-3.csv"), "mine").unwrap();
    let fourth = ws.create_results_csv(today, "y\n").unwrap();
    assert_eq!(fourth.as_str(), "exports/analytics-2026-12-04-4.csv");
    assert_eq!(fs::read_to_string(dir.path().join("exports/analytics-2026-12-04-3.csv")).unwrap(), "mine");
    assert_eq!(fs::read(dir.path().join(first.as_str())).unwrap(), bytes);
}
