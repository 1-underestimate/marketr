//! The columns of the SNS Columns pane: which sites show, in what order,
//! and which of them a pane shows side by side.
//!
//! A column is a site from the registry below. The list is the same in
//! every SNS Columns pane and is saved with the layout. Ids are never
//! reused, so a column keeps its page while others move, open and close
//! around it.
//!
//! Each pane shows a run of neighbouring columns, as many as fit; the
//! others are chips on the side where they are. The run is kept as its
//! first column and moves as little as it can: it slides only to bring a
//! column into view. Pure, tested without a window.

use std::ops::Range;

use crate::ui;

/// Most columns there can be. Every column that has been shown keeps a
/// page in memory.
pub const MAX_COLUMNS: usize = 6;

/// A site a column can show.
#[derive(Debug, PartialEq, Eq)]
pub struct Site {
    /// Stable and unique: command ids and the saved layout use it.
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    /// Path of the site's mark (see `crate::assets`).
    pub icon: &'static str,
    /// The colour its mark is drawn in, as 0xRRGGBB.
    pub accent: u32,
}

/// Every site, in the order menus list them. A new site is one more line.
#[rustfmt::skip]
pub const SITES: &[Site] = &[
    Site { id: "instagram", name: "Instagram", url: "https://www.instagram.com/", icon: "brands/instagram.svg", accent: 0xFF3D7F },
    Site { id: "x", name: "X", url: "https://x.com/", icon: "brands/x.svg", accent: 0xFFFFFF },
    Site { id: "tiktok", name: "TikTok", url: "https://www.tiktok.com/", icon: "brands/tiktok.svg", accent: 0x25F4EE },
    Site { id: "threads", name: "Threads", url: "https://www.threads.com/", icon: "brands/threads.svg", accent: 0xFFFFFF },
    Site { id: "youtube", name: "YouTube", url: "https://www.youtube.com/", icon: "brands/youtube.svg", accent: 0xFF0033 },
];

/// What a first start shows, left to right.
const DEFAULT_SITES: [&str; 3] = ["instagram", "x", "tiktok"];

/// What the row of an SNS Columns pane shows, as places in the column
/// list: the run of columns that show side by side (a cell each, over its
/// page), and the chips of the ones that do not, on the side where they
/// are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deck {
    pub before: Range<usize>,
    pub run: Range<usize>,
    pub after: Range<usize>,
}

/// The columns that show when `fit` of them fit side by side: `fit`
/// neighbours from `first`, kept inside the list (a first too far right
/// shows the last ones). No room measured yet counts as one; no columns
/// shows none.
pub fn run(len: usize, first: usize, fit: usize) -> Range<usize> {
    let fit = fit.clamp(1, len.max(1));
    let first = first.min(len.saturating_sub(fit));
    first..(first + fit).min(len)
}

/// The run from `first` and the chips on each side of it.
pub fn deck(len: usize, first: usize, fit: usize) -> Deck {
    let run = run(len, first, fit);
    Deck {
        before: 0..run.start,
        after: run.end..len,
        run,
    }
}

/// Where the run starts once column `index` is brought into view: it
/// slides as little as it can, so a column left of the run becomes the
/// first that shows and one right of it the last. A column that shows
/// already moves nothing.
pub fn bring_into_view(len: usize, first: usize, fit: usize, index: usize) -> usize {
    let shown = run(len, first, fit);
    let first = if index < shown.start {
        index
    } else if index >= shown.end {
        // `index` is past the run's end, so this never goes below zero.
        index + 1 - shown.len()
    } else {
        shown.start
    };
    run(len, first, fit).start
}

/// Where the run starts when the column at `selected` must show: where it
/// was if it shows already, else slid just enough. `None` (or a place past
/// the end) only keeps the run inside the list.
pub fn settle(len: usize, first: usize, fit: usize, selected: Option<usize>) -> usize {
    match selected {
        Some(index) if index < len => bring_into_view(len, first, fit, index),
        _ => run(len, first, fit).start,
    }
}

/// Where the run starts after the column at `closed` is closed: one
/// closed left of it moves it one place left, so the same columns keep
/// showing; one closed inside it or right of it lets the next ones slide
/// in.
pub fn after_close(first: usize, closed: usize) -> usize {
    if closed < first { first - 1 } else { first }
}

/// What a cell of the row keeps beside the site's mark, More and Close,
/// which it always keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellParts {
    /// The site's name beside its mark.
    pub name: bool,
    /// Back, Reload and Home; folded into the More menu when false.
    pub history: bool,
}

/// The width of a row of `count` buttons or chips of `size`, with the
/// gap between neighbours.
fn row_of(count: usize, size: f32) -> f32 {
    if count == 0 {
        return 0.;
    }
    count as f32 * size + (count - 1) as f32 * ui::DECK_BUTTON_GAP
}

/// The hairline between chips and a cell's own parts, with its room.
fn divider() -> f32 {
    ui::DECK_DIVIDER_MARGIN * 2. + 1.
}

/// What a cell takes for its own parts at the least: its padding, the
/// mark, More and Close, and the gaps between them.
pub fn cell_base() -> f32 {
    ui::DECK_CELL_PADDING_X * 2. + ui::DECK_MARK_SIZE + row_of(2, ui::DECK_BUTTON_SIZE) + ui::DECK_GAP * 2.
}

/// What Back, Reload and Home add to a cell.
pub fn history_width() -> f32 {
    3. * (ui::DECK_BUTTON_SIZE + ui::DECK_BUTTON_GAP)
}

/// What a cell gives to what is not its own: `before` chips at its left
/// end (the first cell), and at its right end (the last cell, `controls`)
/// `after` chips, Add Column and Close Tab.
pub fn beside_width(before: usize, after: usize, controls: bool) -> f32 {
    let left = if before > 0 {
        row_of(before, ui::DECK_CHIP_SIZE) + divider() + ui::DECK_GAP * 2.
    } else {
        0.
    };
    let right = if controls {
        let chips_and_buttons = row_of(after, ui::DECK_CHIP_SIZE)
            + row_of(2, ui::DECK_BUTTON_SIZE)
            + if after > 0 { ui::DECK_BUTTON_GAP } else { 0. };
        divider() + chips_and_buttons + ui::DECK_GAP * 2.
    } else {
        0.
    };
    left + right
}

/// What a cell `width` across keeps when chips and pane controls take
/// `beside` of it. The name goes first: it shows only with
/// `ui::DECK_NAME_MIN_WIDTH` to spare beside Back, Reload and Home (so it
/// does not come back when they fold). Under `ui::DECK_NARROW_WIDTH`, or
/// when they would not fit, those three fold into More.
pub fn cell_parts(width: f32, beside: f32) -> CellParts {
    let room = width - cell_base() - beside;
    CellParts {
        name: room - history_width() >= ui::DECK_NAME_MIN_WIDTH,
        history: width >= ui::DECK_NARROW_WIDTH && room >= history_width(),
    }
}

/// The registered site with this id.
pub fn site(id: &str) -> Option<&'static Site> {
    SITES.iter().find(|site| site.id == id)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub id: usize,
    pub site: &'static Site,
}

/// Which way a column moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Columns {
    items: Vec<Column>,
    next: usize,
}

impl Default for Columns {
    fn default() -> Self {
        Self::from_site_ids(DEFAULT_SITES)
    }
}

impl Columns {
    /// Columns for these site ids, in order. Unknown ids are skipped and
    /// anything past `MAX_COLUMNS` is dropped; the same site may repeat.
    pub fn from_site_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> Self {
        let mut columns = Self {
            items: Vec::new(),
            next: 0,
        };
        for id in ids {
            if let Some(site) = site(id) {
                columns.add(site);
            }
        }
        columns
    }

    /// The columns, left to right.
    pub fn items(&self) -> &[Column] {
        &self.items
    }

    /// The site ids in order, as they are saved.
    pub fn site_ids(&self) -> Vec<&'static str> {
        self.items.iter().map(|column| column.site.id).collect()
    }

    /// The column with this id.
    pub fn get(&self, id: usize) -> Option<&Column> {
        self.items.iter().find(|column| column.id == id)
    }

    /// Where column `id` is, from the left.
    pub fn position(&self, id: usize) -> Option<usize> {
        self.items.iter().position(|column| column.id == id)
    }

    pub fn is_full(&self) -> bool {
        self.items.len() >= MAX_COLUMNS
    }

    /// Adds a column for `site` at the right end. `None`, changing nothing,
    /// when there are `MAX_COLUMNS` already.
    pub fn add(&mut self, site: &'static Site) -> Option<usize> {
        if self.is_full() {
            return None;
        }
        let id = self.next;
        self.next += 1;
        self.items.push(Column { id, site });
        Some(id)
    }

    /// Removes column `id`. False, changing nothing, for an unknown id.
    pub fn remove(&mut self, id: usize) -> bool {
        let before = self.items.len();
        self.items.retain(|column| column.id != id);
        self.items.len() != before
    }

    /// Moves column `id` to where column `target` is (a tab dropped on
    /// another); the ones between shift over. False, changing nothing, for
    /// an unknown id or onto itself.
    pub fn move_to(&mut self, id: usize, target: usize) -> bool {
        let (Some(from), Some(to)) = (self.position(id), self.position(target)) else {
            return false;
        };
        if from == to {
            return false;
        }
        let column = self.items.remove(from);
        self.items.insert(to, column);
        true
    }

    /// Moves column `id` one place. False, changing nothing, for an unknown
    /// id or at the end it would move past.
    pub fn shift(&mut self, id: usize, direction: Move) -> bool {
        let Some(index) = self.items.iter().position(|column| column.id == id) else {
            return false;
        };
        let target = match direction {
            Move::Left if index > 0 => index - 1,
            Move::Right if index + 1 < self.items.len() => index + 1,
            _ => return false,
        };
        self.items.swap(index, target);
        true
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn names(columns: &Columns) -> Vec<&'static str> {
        columns.items().iter().map(|column| column.site.name).collect()
    }

    #[test]
    fn sites_have_unique_ids_and_secure_addresses() {
        let ids: HashSet<&str> = SITES.iter().map(|site| site.id).collect();
        assert_eq!(ids.len(), SITES.len());
        for entry in SITES {
            assert!(entry.url.starts_with("https://"), "{}", entry.url);
            // Ids go into command ids and the saved file as they are.
            assert!(entry.id.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
            assert!(entry.icon.starts_with(crate::assets::BRANDS) && entry.icon.ends_with(".svg"));
            assert!(entry.accent <= 0xFF_FFFF);
            assert_eq!(site(entry.id), Some(entry));
        }
        assert_eq!(site("nope"), None);
    }

    #[test]
    fn a_first_start_shows_instagram_x_and_tiktok() {
        let columns = Columns::default();
        assert_eq!(names(&columns), ["Instagram", "X", "TikTok"]);
        assert_eq!(columns.site_ids(), ["instagram", "x", "tiktok"]);
    }

    #[test]
    fn saved_ids_load_in_order_and_unknown_ones_are_skipped() {
        let columns = Columns::from_site_ids(["x", "gone", "x", "youtube"]);
        // The same site twice is two columns.
        assert_eq!(names(&columns), ["X", "X", "YouTube"]);
        assert_eq!(Columns::from_site_ids([]).items(), []);
    }

    #[test]
    fn columns_are_added_at_the_right_up_to_the_maximum() {
        let mut columns = Columns::default();
        let threads = site("threads").unwrap();
        let id = columns.add(threads).unwrap();
        assert_eq!(names(&columns), ["Instagram", "X", "TikTok", "Threads"]);
        assert_eq!(columns.get(id).unwrap().site, threads);
        while columns.add(threads).is_some() {}
        assert_eq!(columns.items().len(), MAX_COLUMNS);
        assert!(columns.is_full());
    }

    #[test]
    fn a_run_is_its_first_column_and_as_many_as_fit() {
        // Room for one: only the first.
        assert_eq!(run(3, 0, 1), 0..1);
        assert_eq!(run(3, 2, 1), 2..3);
        // Room for two of three: from the first, except at the end.
        assert_eq!(run(3, 0, 2), 0..2);
        assert_eq!(run(3, 1, 2), 1..3);
        assert_eq!(run(3, 2, 2), 1..3);
        // Room for all: nothing moves, wherever the run was.
        assert_eq!(run(3, 2, 3), 0..3);
        assert_eq!(run(3, 1, 9), 0..3);
        // No room measured yet counts as one; no columns shows none.
        assert_eq!(run(3, 1, 0), 1..2);
        assert_eq!(run(0, 0, 2), 0..0);
        // A stale first past the end shows the last columns.
        assert_eq!(run(3, 7, 2), 1..3);
    }

    #[test]
    fn chips_are_the_columns_on_each_side_of_the_run() {
        for len in 0..=MAX_COLUMNS {
            for fit in 0..=MAX_COLUMNS + 1 {
                for first in 0..=MAX_COLUMNS + 1 {
                    let deck = deck(len, first, fit);
                    let at = (len, first, fit);
                    // Before, the run and after cover the list once, in order.
                    assert_eq!(deck.before.start, 0, "{at:?}");
                    assert_eq!(deck.before.end, deck.run.start, "{at:?}");
                    assert_eq!(deck.run.end, deck.after.start, "{at:?}");
                    assert_eq!(deck.after.end, len, "{at:?}");
                    // As many show as fit, one at least while there are any.
                    assert_eq!(deck.run.len(), fit.clamp(1, len.max(1)).min(len), "{at:?}");
                    // A chip shows only where a column does not.
                    assert_eq!(deck.before.len() + deck.run.len() + deck.after.len(), len, "{at:?}");
                    assert_eq!(deck.run, run(len, first, fit), "{at:?}");
                }
            }
        }
        // Four columns, two showing in the middle: a chip on each side.
        assert_eq!(
            deck(4, 1, 2),
            Deck {
                before: 0..1,
                run: 1..3,
                after: 3..4
            }
        );
        // All fit: no chips.
        assert_eq!(deck(3, 1, 4).before, 0..0);
        assert_eq!(deck(3, 1, 4).after, 3..3);
    }

    #[test]
    fn bringing_a_column_into_view_slides_the_run_as_little_as_it_can() {
        // Four columns, two showing (1 and 2).
        // A chip on the left becomes the first that shows.
        assert_eq!(bring_into_view(4, 1, 2, 0), 0);
        // One on the right becomes the last.
        assert_eq!(bring_into_view(4, 1, 2, 3), 2);
        // One that shows moves nothing.
        assert_eq!(bring_into_view(4, 1, 2, 1), 1);
        assert_eq!(bring_into_view(4, 1, 2, 2), 1);
        // Far right of a run of one: that column alone.
        assert_eq!(bring_into_view(6, 0, 1, 5), 5);
        // Far right of a run of three: it ends there.
        assert_eq!(bring_into_view(6, 0, 3, 5), 3);
        // Every case: the column shows afterwards, and a run that already
        // showed it did not move.
        for len in 1..=MAX_COLUMNS {
            for fit in 1..=MAX_COLUMNS {
                for first in 0..len {
                    for index in 0..len {
                        let before = run(len, first, fit);
                        let after = run(len, bring_into_view(len, first, fit, index), fit);
                        let at = (len, first, fit, index);
                        assert!(after.contains(&index), "{at:?}");
                        if before.contains(&index) {
                            assert_eq!(after, before, "{at:?}");
                        } else {
                            // It moved by exactly what brings the column to the edge.
                            assert!(after.start == index || after.end == index + 1, "{at:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_selected_column_always_shows_whatever_fits() {
        // The pane's width changes how many fit, from one to six.
        for len in 0..=MAX_COLUMNS {
            for first in 0..=len {
                for selected in 0..len {
                    for fit in 1..=MAX_COLUMNS {
                        let start = settle(len, first, fit, Some(selected));
                        let shown = run(len, start, fit);
                        assert!(shown.contains(&selected), "{:?}", (len, first, fit, selected));
                        assert_eq!(shown.len(), fit.min(len));
                    }
                }
            }
        }
        // Wider: the run keeps its first column and grows right, or left
        // at the end of the list.
        assert_eq!(run(5, settle(5, 1, 3, Some(1)), 3), 1..4);
        assert_eq!(run(4, settle(4, 2, 3, Some(3)), 3), 1..4);
        // Narrower: it keeps its first column while the selected one
        // still shows, and slides just enough when it would not.
        assert_eq!(run(5, settle(5, 1, 2, Some(2)), 2), 1..3);
        assert_eq!(run(5, settle(5, 1, 1, Some(3)), 1), 3..4);
        // No selection, or a stale one: only kept inside the list.
        assert_eq!(settle(3, 7, 2, None), 1);
        assert_eq!(settle(3, 0, 2, Some(9)), 0);
    }

    #[test]
    fn a_closed_column_leaves_the_others_where_they_were() {
        // Five columns, 1 to 3 showing.
        let (len, first, fit) = (5, 1, 3);
        // One closed left of the run: the same three keep showing.
        let first_after = after_close(first, 0);
        assert_eq!(run(len - 1, first_after, fit), 0..3);
        // One closed inside it: the next one slides in.
        assert_eq!(run(len - 1, after_close(first, 2), fit), 1..4);
        // One closed right of it: nothing moves.
        assert_eq!(run(len - 1, after_close(first, 4), fit), 1..4);
        // The last of the last two showing: the run moves left to stay full.
        assert_eq!(run(3, after_close(2, 3), 2), 1..3);
        // Every case: the column that takes the closed one's place (or the
        // new last) is selected, and it shows.
        for len in 1..=MAX_COLUMNS {
            for fit in 1..=MAX_COLUMNS {
                for first in 0..len {
                    for closed in 0..len {
                        let left = len - 1;
                        let start = after_close(run(len, first, fit).start, closed);
                        let selected = (left > 0).then(|| closed.min(left - 1));
                        let shown = run(left, settle(left, start, fit, selected), fit);
                        if let Some(selected) = selected {
                            assert!(shown.contains(&selected), "{:?}", (len, fit, first, closed));
                        } else {
                            assert!(shown.is_empty());
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn an_added_column_comes_into_view_at_the_right_end() {
        // Three columns, two showing from the left; a fourth is added and
        // selected: the run slides one place to end with it.
        assert_eq!(run(4, settle(4, 0, 2, Some(3)), 2), 2..4);
        // Room for all: nothing slides.
        assert_eq!(run(4, settle(4, 0, 4, Some(3)), 4), 0..4);
        for len in 1..=MAX_COLUMNS {
            for fit in 1..=MAX_COLUMNS {
                for first in 0..len {
                    let start = settle(len, first, fit, Some(len - 1));
                    assert_eq!(run(len, start, fit).end, len, "{:?}", (len, fit, first));
                }
            }
        }
    }

    #[test]
    fn a_column_keeps_its_id_while_others_move_and_close() {
        let mut columns = Columns::default();
        let ids: Vec<usize> = columns.items().iter().map(|column| column.id).collect();
        let (instagram, x, tiktok) = (ids[0], ids[1], ids[2]);

        assert!(columns.shift(tiktok, Move::Left));
        assert_eq!(names(&columns), ["Instagram", "TikTok", "X"]);
        assert_eq!(columns.position(tiktok), Some(1));
        assert_eq!(columns.position(99), None);
        // The ends do not wrap.
        assert!(!columns.shift(instagram, Move::Left));
        assert!(!columns.shift(x, Move::Right));
        assert!(!columns.shift(99, Move::Left));

        // Dropped on another column: it takes that place.
        assert!(columns.move_to(instagram, x));
        assert_eq!(names(&columns), ["TikTok", "X", "Instagram"]);
        assert!(columns.move_to(instagram, tiktok));
        assert_eq!(names(&columns), ["Instagram", "TikTok", "X"]);
        assert!(!columns.move_to(x, x));
        assert!(!columns.move_to(x, 99));

        assert!(columns.remove(instagram));
        assert!(!columns.remove(instagram));
        assert_eq!(names(&columns), ["TikTok", "X"]);
        assert_eq!(columns.get(x).unwrap().site.name, "X");
        // A closed column's id is not handed out again.
        let new = columns.add(site("instagram").unwrap()).unwrap();
        assert!(!ids.contains(&new));
    }

    #[test]
    fn a_wide_cell_keeps_everything_and_a_narrow_one_folds_the_name_first() {
        let all = CellParts {
            name: true,
            history: true,
        };
        // A column at its least width, alone in its cell.
        assert_eq!(cell_parts(ui::SOCIAL_COLUMN_MIN_WIDTH, 0.), all);
        // With chips and the pane's controls beside it, the name goes
        // before the buttons.
        let crowded = beside_width(1, 2, true);
        assert_eq!(
            cell_parts(320., crowded),
            CellParts {
                name: false,
                history: true
            }
        );
        // Under the narrow width, Back, Reload and Home fold into More.
        assert!(!cell_parts(ui::DECK_NARROW_WIDTH - 1., 0.).history);
        assert!(cell_parts(ui::DECK_NARROW_WIDTH - 1., 0.).name);
        assert!(!cell_parts(200., crowded).name);
        // Narrowing never brings a part back.
        let mut last = all;
        for width in (100..=600).rev() {
            let parts = cell_parts(width as f32, crowded);
            assert!(last.name || !parts.name, "{width}");
            assert!(last.history || !parts.history, "{width}");
            last = parts;
        }
    }

    #[test]
    fn a_pane_320_wide_with_one_column_keeps_its_mark_more_close_and_every_chip() {
        // design.md: no pane is narrower than 320. Whatever the run is,
        // its one cell holds the chips of all the others and the pane's
        // controls beside its own mark, More and Close.
        for len in 1..=MAX_COLUMNS {
            for first in 0..len {
                let deck = deck(len, first, 1);
                let beside = beside_width(deck.before.len(), deck.after.len(), true);
                assert!(cell_base() + beside <= 320., "{:?}: {}", (len, first), cell_base() + beside);
            }
        }
    }
}
