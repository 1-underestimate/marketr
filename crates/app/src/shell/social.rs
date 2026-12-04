//! The SNS columns' state changes: adding, closing, moving and selecting a
//! column, and where the run of columns each SNS Columns pane shows
//! starts. The list and the run's rules are `crate::social`; the row and
//! the pages are drawn in `social_deck`.
//!
//! The selected column is the same in every pane: the keys act on it, and
//! the focused pane lights its cell. Each pane keeps its own run, moved as
//! little as keeps the selected column in view. Before anything changes,
//! where each run starts is written down (`pin_runs`), so the next run is
//! worked out from what the pane showed.

use gpui_kit::*;

use super::Shell;
use super::overlays;
use crate::panes::PaneKind;
use crate::persist::SavedRun;
use crate::social::{self, Deck, MAX_COLUMNS, Move};

impl Shell {
    /// The selected column, or the first while nothing is selected (or the
    /// selected one has closed).
    pub(super) fn selected_column(&self) -> Option<usize> {
        let columns = self.social.items();
        self.social_selected
            .filter(|id| self.social.get(*id).is_some())
            .or_else(|| columns.first().map(|column| column.id))
    }

    /// Where the selected column is in the order.
    fn selected_place(&self) -> Option<usize> {
        self.selected_column().and_then(|id| self.social.position(id))
    }

    /// How many columns fit side by side in a pane, as last measured; one
    /// until it has been.
    fn column_fit(&self, section: u32, pane: u32) -> usize {
        self.social_room.get(&(section, pane)).copied().unwrap_or(1)
    }

    /// Where the columns `pane` shows start: where its run was left, moved
    /// as little as keeps the selected column in view. A pane without a run
    /// of its own (a new one, or one saved by a build that kept none), or
    /// with one that starts past the last column, starts at the selected
    /// column, as every pane did before runs were kept.
    pub(super) fn column_first(&self, section: u32, pane: u32) -> usize {
        let len = self.social.items().len();
        let selected = self.selected_place();
        let first = self
            .deck
            .first(section, pane)
            .filter(|first| *first < len)
            .or(selected)
            .unwrap_or(0);
        social::settle(len, first, self.column_fit(section, pane), selected)
    }

    /// What the row of `pane` shows: its run of columns as cells, and the
    /// rest as chips on the side where they are.
    pub(super) fn column_deck(&self, section: u32, pane: u32) -> Deck {
        let len = self.social.items().len();
        social::deck(len, self.column_first(section, pane), self.column_fit(section, pane))
    }

    /// Every SNS Columns pane, by (section id, pane id).
    fn column_panes(&self) -> Vec<(u32, u32)> {
        let mut panes = Vec::new();
        for section in self.sections.items() {
            for pane in section.panes.leaf_ids() {
                if section.panes.kind_of(pane) == Some(PaneKind::Social) {
                    panes.push((section.id, pane));
                }
            }
        }
        panes
    }

    /// Writes down where the run of each measured pane starts now, before
    /// the columns or the selection change. A pane not measured yet keeps
    /// what it has: a run of one is not what it will show. The runs of
    /// panes that are gone are dropped.
    fn pin_runs(&mut self) {
        let panes = self.column_panes();
        self.deck.retain(|key| panes.contains(key));
        for (section, pane) in panes {
            if self.social_room.contains_key(&(section, pane)) {
                let first = self.column_first(section, pane);
                self.deck.set_first(section, pane, first);
            }
        }
    }

    /// Selects column `id`. A pane that shows it moves nothing; one that
    /// does not slides its run just enough to show it.
    pub(super) fn select_column(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.social.get(id).is_some() && self.selected_column() != Some(id) {
            self.pin_runs();
            self.social_selected = Some(id);
            cx.notify();
        }
    }

    /// A press on a button of a column's cell: the pane takes the focus
    /// and the column is selected, as a press on the cell does.
    pub(super) fn press_column(&mut self, section: u32, pane: u32, id: usize, cx: &mut Context<Self>) {
        self.focus_pane(section, pane, cx);
        self.select_column(id, cx);
    }

    /// A chip was clicked in `pane`: its column comes into view there with
    /// the least sliding (a chip on the left becomes the first column that
    /// shows, one on the right the last), and is selected.
    pub(super) fn bring_column_into_view(&mut self, section: u32, pane: u32, id: usize, cx: &mut Context<Self>) {
        let Some(index) = self.social.position(id) else {
            return;
        };
        self.pin_runs();
        let len = self.social.items().len();
        let fit = self.column_fit(section, pane);
        let first = social::bring_into_view(len, self.column_first(section, pane), fit, index);
        self.deck.set_first(section, pane, first);
        self.social_selected = Some(id);
        cx.notify();
    }

    /// Selects the column right (or left) of the selected one, going round
    /// at the ends.
    pub(super) fn step_column(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.social.items().len();
        let Some(index) = self.selected_place() else {
            return;
        };
        if count < 2 {
            return;
        }
        let next = if forward { (index + 1) % count } else { (index + count - 1) % count };
        let id = self.social.items()[next].id;
        self.select_column(id, cx);
    }

    /// Adds a column for the site `site_id` at the right end and selects
    /// it: each pane slides its run just enough to show it. With no SNS
    /// Columns pane in the section, one opens.
    pub fn add_column(&mut self, site_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(site) = social::site(site_id) else {
            return;
        };
        self.pin_runs();
        let Some(id) = self.social.add(site) else {
            overlays::notify_info(
                format!("There can be {MAX_COLUMNS} columns at most. Close one first."),
                window,
                cx,
            );
            return;
        };
        self.social_selected = Some(id);
        let panes = &self.sections.active().panes;
        let shown = panes
            .leaf_ids()
            .into_iter()
            .any(|pane| panes.kind_of(pane) == Some(PaneKind::Social));
        if !shown {
            self.open(PaneKind::Social, cx);
        }
        cx.notify();
    }

    /// Closes column `id`: its pages close. A run it was left of keeps
    /// showing the same columns; one it was in lets the next slide in. If
    /// it was the selected one, the column that takes its place (or the
    /// new last one) is selected.
    pub(super) fn remove_column(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(index) = self.social.position(id) else {
            return;
        };
        let was_selected = self.selected_column() == Some(id);
        self.pin_runs();
        self.deck.closed(index);
        self.social.remove(id);
        if was_selected {
            let columns = self.social.items();
            self.social_selected = columns
                .get(index.min(columns.len().saturating_sub(1)))
                .map(|column| column.id);
        }
        cx.notify();
    }

    /// A column's cell or chip was dropped on another's: it takes that
    /// place and is selected, so it stays in view wherever it went.
    pub(super) fn move_column_to(&mut self, id: usize, target: usize, cx: &mut Context<Self>) {
        self.pin_runs();
        if self.social.move_to(id, target) {
            self.social_selected = Some(id);
            cx.notify();
        }
    }

    /// Moves column `id` one place and selects it: a pane whose run it
    /// leaves slides one place after it.
    pub(super) fn move_column(&mut self, id: usize, direction: Move, cx: &mut Context<Self>) {
        self.pin_runs();
        if self.social.shift(id, direction) {
            self.social_selected = Some(id);
            cx.notify();
        }
    }

    /// Move Column Left / Right: the selected column.
    pub fn move_selected_column(&mut self, direction: Move, cx: &mut Context<Self>) {
        if let Some(id) = self.selected_column() {
            self.move_column(id, direction, cx);
        }
    }

    /// Close Column: the selected column.
    pub fn close_selected_column(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selected_column() {
            self.remove_column(id, cx);
        }
    }

    /// A pane's row was measured: `fit` columns fit side by side and it is
    /// `width` across. Where its run started with the old fit is written
    /// down first, so a change of width moves it as little as it can.
    pub(super) fn measured_columns(&mut self, section: u32, pane: u32, fit: usize, width: f32, cx: &mut Context<Self>) {
        let key = (section, pane);
        let mut changed = false;
        if self.social_room.get(&key) != Some(&fit) {
            if self.social_room.contains_key(&key) {
                let first = self.column_first(section, pane);
                self.deck.set_first(section, pane, first);
            }
            self.social_room.insert(key, fit);
            changed = true;
        }
        changed |= self.deck.set_width(section, pane, width);
        if changed {
            cx.notify();
        }
    }

    /// The runs as they are saved: where each SNS Columns pane's columns
    /// start, for each pane that has a run of its own (restored, or written
    /// down when the columns or the selection changed). A pane without one
    /// starts where the selected column is, so it has nothing to save; and
    /// a layout saved before runs were kept is not written again just
    /// because a pane was measured.
    pub(super) fn saved_column_runs(&self) -> Vec<SavedRun> {
        self.column_panes()
            .into_iter()
            .filter_map(|(section, pane)| {
                let kept = self.deck.first(section, pane)?;
                let first = if self.social_room.contains_key(&(section, pane)) {
                    self.column_first(section, pane)
                } else {
                    kept
                };
                Some(SavedRun { section, pane, first })
            })
            .collect()
    }

    /// At start nothing is selected: the first column a restored run shows
    /// is, so the run stays where it was left (the selection itself is not
    /// saved). The active section's pane counts first.
    pub(super) fn select_restored_column(&mut self) {
        let len = self.social.items().len();
        let active = self.sections.active().id;
        let mut panes = self.column_panes();
        panes.sort_by_key(|(section, _)| *section != active);
        let first = panes
            .into_iter()
            .find_map(|(section, pane)| self.deck.first(section, pane).filter(|first| *first < len));
        if let Some(first) = first {
            self.social_selected = Some(self.social.items()[first].id);
        }
    }

    /// Two panes of `section` swapped what they show: their runs go along.
    pub(super) fn swap_column_runs(&mut self, section: u32, a: u32, b: u32) {
        self.deck.swap(section, a, b);
    }

    /// A pane moved to another section and has a new id there: its run
    /// goes along.
    pub(super) fn move_column_runs(&mut self, from: crate::pane_state::PaneKey, to: crate::pane_state::PaneKey) {
        self.deck.move_pane(from, to);
    }
}
