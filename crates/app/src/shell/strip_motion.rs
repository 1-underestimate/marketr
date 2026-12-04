//! Tabs of a strip easing in and out. A tab added to a strip (a page, a
//! note, an SNS column) opens from nothing; a closed one stays a moment as
//! a ghost that shrinks away, while the pane already shows what is next.
//!
//! Nothing here is told when a tab opens or closes: the strips of the
//! active section are compared with what they held at the last frame, so
//! every way a tab can come or go is covered.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui_kit::*;

use super::Shell;
use super::browser::PageTab;
use crate::panes::PaneKind;
use crate::{tabs, ui};

/// A closed tab, drawn a moment longer where it was.
pub(super) struct Ghost {
    section: u32,
    pane: u32,
    /// Its place in the strip when it closed.
    pub index: usize,
    pub tab: PageTab,
    /// Tells it from any other ghost, for its element and its timer.
    pub serial: u64,
}

#[derive(Default)]
pub(super) struct StripMotion {
    /// The tabs each strip of the active section held at the last frame.
    seen: HashMap<(u32, u32), Vec<PageTab>>,
    /// Tabs easing in, by (section, pane, tab).
    entering: HashSet<(u32, u32, usize)>,
    /// In the order of their places.
    ghosts: Vec<Ghost>,
    serial: u64,
}

impl StripMotion {
    pub fn is_entering(&self, section: u32, pane: u32, tab: usize) -> bool {
        self.entering.contains(&(section, pane, tab))
    }

    /// The closed tabs still drawn in a pane's strip, by place.
    pub fn ghosts(&self, section: u32, pane: u32) -> impl Iterator<Item = &Ghost> {
        self.ghosts
            .iter()
            .filter(move |ghost| ghost.section == section && ghost.pane == pane)
    }

    /// Panes `a` and `b` of `section` swapped what they show: what each
    /// strip held goes with it, so neither takes the other's tabs for ones
    /// that came and went.
    pub fn swap(&mut self, section: u32, a: u32, b: u32) {
        let first = self.seen.remove(&(section, a));
        let second = self.seen.remove(&(section, b));
        if let Some(tabs) = first {
            self.seen.insert((section, b), tabs);
        }
        if let Some(tabs) = second {
            self.seen.insert((section, a), tabs);
        }
    }
}

fn same_tabs(a: &[PageTab], b: &[PageTab]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id)
}

fn ids(tabs: &[PageTab]) -> Vec<usize> {
    tabs.iter().map(|tab| tab.id).collect()
}

impl Shell {
    /// The tabs of a pane's strip, for the panes that have several: a
    /// Browser pane's pages, a Notes pane's notes. `None` for a pane whose
    /// one tab is the pane itself. An SNS Columns pane's columns are not
    /// tabs of a strip: each column's header is its tab (`social_deck`),
    /// and with no columns the pane has its one tab.
    pub(super) fn strip_pages(&self, section: u32, pane: u32, kind: PaneKind, cx: &App) -> Option<Vec<PageTab>> {
        match kind {
            PaneKind::Browser => self.browser_tabs(section, pane, cx),
            PaneKind::Notes => self.note_tabs(section, pane, cx),
            _ => None,
        }
    }

    /// Compares the strips of the active section with the last frame: new
    /// tabs ease in, closed ones leave a ghost. A strip seen for the first
    /// time (a new pane, a section switched to) shows its tabs as they are.
    pub(super) fn sync_strips(&mut self, cx: &mut Context<Self>) {
        let active = self.sections.active();
        let section = active.id;
        let mut now = HashMap::new();
        for pane in active.panes.leaf_ids() {
            let Some(kind) = active.panes.kind_of(pane) else {
                continue;
            };
            if let Some(tabs) = self.strip_pages(section, pane, kind, cx) {
                now.insert((section, pane), tabs);
            }
        }

        let mut entered = Vec::new();
        let mut gone = Vec::new();
        for (key, tabs) in &now {
            let Some(before) = self.strips.seen.get(key) else {
                continue;
            };
            if same_tabs(before, tabs) {
                continue;
            }
            let (new, closed) = tabs::changes(&ids(before), &ids(tabs));
            entered.extend(new.into_iter().map(|tab| (key.0, key.1, tab)));
            gone.extend(closed.into_iter().map(|(index, _)| (*key, index, before[index].clone())));
        }
        self.strips.seen = now;
        // With animations off a tab is simply there, or gone.
        if !self.animations_on() {
            return;
        }

        if !entered.is_empty() {
            self.strips.entering.extend(entered.iter().copied());
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(ui::TAB_ENTER_MS + ui::PANE_SETTLE_MS))
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    for tab in &entered {
                        shell.strips.entering.remove(tab);
                    }
                    cx.notify();
                });
            })
            .detach();
        }

        if !gone.is_empty() {
            let mut serials = Vec::with_capacity(gone.len());
            for ((section, pane), index, tab) in gone {
                self.strips.serial += 1;
                let serial = self.strips.serial;
                serials.push(serial);
                self.strips.ghosts.push(Ghost {
                    section,
                    pane,
                    index,
                    // It is not what the pane shows any more.
                    tab: PageTab { active: false, ..tab },
                    serial,
                });
            }
            self.strips.ghosts.sort_by_key(|ghost| ghost.index);
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(ui::TAB_EXIT_MS + ui::PANE_SETTLE_MS))
                    .await;
                let _ = this.update(cx, |shell, cx| {
                    shell.strips.ghosts.retain(|ghost| !serials.contains(&ghost.serial));
                    cx.notify();
                });
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` also exports GPUI's `test` attribute; keep the built-in one.
    use core::prelude::v1::test;

    fn strip(ids: &[usize]) -> Vec<PageTab> {
        ids.iter()
            .map(|id| PageTab {
                id: *id,
                title: SharedString::from(format!("tab {id}")),
                active: false,
                mark: None,
            })
            .collect()
    }

    #[test]
    fn swapped_panes_take_their_strips_along() {
        let mut motion = StripMotion::default();
        motion.seen.insert((1, 2), strip(&[0, 1, 2]));
        motion.seen.insert((1, 5), strip(&[7]));
        motion.seen.insert((3, 2), strip(&[9]));
        motion.swap(1, 2, 5);
        assert_eq!(ids(&motion.seen[&(1, 5)]), [0, 1, 2]);
        assert_eq!(ids(&motion.seen[&(1, 2)]), [7]);
        // Another section's pane of the same id stays.
        assert_eq!(ids(&motion.seen[&(3, 2)]), [9]);

        // A pane with no strip (one tab, itself) swapped with one that has.
        motion.swap(1, 5, 8);
        assert_eq!(ids(&motion.seen[&(1, 8)]), [0, 1, 2]);
        assert!(!motion.seen.contains_key(&(1, 5)));
    }
}
