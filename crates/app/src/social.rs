//! The columns of the SNS Columns pane: which sites show, in what order.
//!
//! A column is a site from the registry below. The list is the same in
//! every SNS Columns pane and is saved with the layout. Ids are never
//! reused, so a column keeps its page while others move, open and close
//! around it. Pure, tested without a window.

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
    /// The background of the site's own dark pages, as 0xRRGGBB: the
    /// column's header takes it, so header and page read as one piece.
    pub frame: u32,
}

/// Every site, in the order menus list them. A new site is one more line.
#[rustfmt::skip]
pub const SITES: &[Site] = &[
    Site { id: "instagram", name: "Instagram", url: "https://www.instagram.com/", icon: "brands/instagram.svg", accent: 0xFF3D7F, frame: 0x000000 },
    Site { id: "x", name: "X", url: "https://x.com/", icon: "brands/x.svg", accent: 0xFFFFFF, frame: 0x000000 },
    Site { id: "tiktok", name: "TikTok", url: "https://www.tiktok.com/", icon: "brands/tiktok.svg", accent: 0x25F4EE, frame: 0x121212 },
    Site { id: "threads", name: "Threads", url: "https://www.threads.com/", icon: "brands/threads.svg", accent: 0xFFFFFF, frame: 0x101010 },
    Site { id: "youtube", name: "YouTube", url: "https://www.youtube.com/", icon: "brands/youtube.svg", accent: 0xFF0033, frame: 0x0F0F0F },
];

/// What a first start shows, left to right.
const DEFAULT_SITES: [&str; 3] = ["instagram", "x", "tiktok"];

/// The columns that show when `fit` of them fit side by side: a run of
/// neighbours that holds the selected one, starting with it unless that
/// would leave room unused at the right end. Indexes into the column list.
pub fn window(len: usize, selected: usize, fit: usize) -> std::ops::Range<usize> {
    let fit = fit.clamp(1, len.max(1));
    let start = selected.min(len.saturating_sub(fit));
    start..(start + fit).min(len)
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
            assert!(entry.accent <= 0xFF_FFFF && entry.frame <= 0xFF_FFFF);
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
    fn the_columns_that_show_hold_the_selected_one() {
        // Room for one: only the selected column.
        assert_eq!(window(3, 0, 1), 0..1);
        assert_eq!(window(3, 2, 1), 2..3);
        // Room for two of three: the selected one leads, except at the end.
        assert_eq!(window(3, 0, 2), 0..2);
        assert_eq!(window(3, 1, 2), 1..3);
        assert_eq!(window(3, 2, 2), 1..3);
        // Room for all: nothing moves, whatever is selected.
        assert_eq!(window(3, 2, 3), 0..3);
        assert_eq!(window(3, 1, 9), 0..3);
        // No room measured yet counts as one; no columns shows none.
        assert_eq!(window(3, 1, 0), 1..2);
        assert_eq!(window(0, 0, 2), 0..0);
        // A stale selection past the end shows the last columns.
        assert_eq!(window(3, 7, 2), 1..3);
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
}
