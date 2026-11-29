//! The SNS columns' state changes: adding, closing, moving and selecting a
//! column. The list is `crate::social`; the columns on screen are drawn in
//! `browser` (each is a browser).

use gpui_kit::*;

use super::Shell;
use super::overlays;
use crate::panes::PaneKind;
use crate::social::{self, MAX_COLUMNS, Move};

impl Shell {
    /// The column the panes show first: the selected one, or the first
    /// while nothing is selected (or the selected one has closed).
    pub(super) fn selected_column(&self) -> Option<usize> {
        let columns = self.social.items();
        self.social_selected
            .filter(|id| self.social.get(*id).is_some())
            .or_else(|| columns.first().map(|column| column.id))
    }

    /// Shows column `id` (and its neighbours, as far as they fit).
    pub(super) fn select_column(&mut self, id: usize, cx: &mut Context<Self>) {
        if self.social.get(id).is_some() && self.selected_column() != Some(id) {
            self.social_selected = Some(id);
            cx.notify();
        }
    }

    /// Selects the column right (or left) of the selected one, going round
    /// at the ends.
    pub(super) fn step_column(&mut self, forward: bool, cx: &mut Context<Self>) {
        let columns = self.social.items();
        let count = columns.len();
        let Some(index) = self.selected_column().and_then(|id| self.social.position(id)) else {
            return;
        };
        if count < 2 {
            return;
        }
        let next = if forward { (index + 1) % count } else { (index + count - 1) % count };
        self.social_selected = Some(columns[next].id);
        cx.notify();
    }

    /// Adds a column for the site `site_id` at the right end and shows it.
    /// With no SNS Columns pane in the section, one opens.
    pub fn add_column(&mut self, site_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(site) = social::site(site_id) else {
            return;
        };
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

    /// Closes column `id`: its page closes, and the column to its right
    /// (or the new last one) is selected if it was the selected one.
    pub(super) fn remove_column(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(index) = self.social.position(id) else {
            return;
        };
        let was_selected = self.selected_column() == Some(id);
        self.social.remove(id);
        if was_selected {
            let columns = self.social.items();
            self.social_selected = columns
                .get(index.min(columns.len().saturating_sub(1)))
                .map(|column| column.id);
        }
        cx.notify();
    }

    /// A column's tab was dropped on another column's tab.
    pub(super) fn move_column_to(&mut self, id: usize, target: usize, cx: &mut Context<Self>) {
        if self.social.move_to(id, target) {
            cx.notify();
        }
    }

    pub(super) fn move_column(&mut self, id: usize, direction: Move, cx: &mut Context<Self>) {
        if self.social.shift(id, direction) {
            cx.notify();
        }
    }
}
