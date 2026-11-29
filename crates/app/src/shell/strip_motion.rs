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
}

fn same_tabs(a: &[PageTab], b: &[PageTab]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id)
}

fn ids(tabs: &[PageTab]) -> Vec<usize> {
    tabs.iter().map(|tab| tab.id).collect()
}

impl Shell {
    /// The tabs of a pane's strip, for the panes that have several: a
    /// Browser pane's pages, an SNS Columns pane's columns, a Notes pane's
    /// notes. `None` for a pane whose one tab is the pane itself.
    pub(super) fn strip_pages(&self, section: u32, pane: u32, kind: PaneKind, cx: &App) -> Option<Vec<PageTab>> {
        match kind {
            PaneKind::Browser => self.browser_tabs(section, pane, cx),
            PaneKind::Social => self.social_tabs(),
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
