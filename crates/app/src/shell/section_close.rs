//! Closing a section: an empty one goes at once; one that holds views asks
//! first, naming what goes with it (`sections::close_question`).

use gpui_kit::*;

use super::Shell;
use super::overlays;
use crate::panes::PaneKind;
use crate::sections;

impl Shell {
    /// Close Section: closes the active section. The last section stays.
    pub fn close_section(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sections.len() <= 1 {
            return;
        }
        let section = self.sections.active();
        let id = section.id;
        let panes = &section.panes;
        // A lone empty tab holds nothing to lose.
        if panes.leaf_count() == 1 && panes.blank().is_some() {
            self.remove_section(id, cx);
            return;
        }
        let views: Vec<(PaneKind, usize)> = panes
            .leaf_ids()
            .into_iter()
            .filter_map(|pane| {
                let kind = panes.kind_of(pane)?;
                let pages = match kind {
                    PaneKind::Browser => self.browser_tabs(id, pane, cx).map_or(0, |tabs| tabs.len()),
                    _ => 0,
                };
                Some((kind, pages))
            })
            .collect();
        let (title, description) = sections::close_question(&section.name, &views);
        let shell = cx.weak_entity();
        overlays::confirm(
            title,
            description,
            "Close Section",
            move |_, cx| {
                let _ = shell.update(cx, |shell, cx| shell.remove_section(id, cx));
            },
            window,
            cx,
        );
    }

    /// Removes the section with this id, wherever it is now.
    fn remove_section(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(index) = self.sections.index_of(id) {
            if self.sections.remove(index) {
                cx.notify();
            }
        }
    }
}
