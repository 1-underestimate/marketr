//! Storyboard panes: the open folder's board with a text beside it, or
//! under it when the pane is narrow.
//!
//! The board is one for the folder (`board::BoardDoc`); each pane has its
//! own look at it. The text is a note of its own in each pane (`NoteDoc`, as
//! in Notes panes) on the same file: a note without unsaved text follows
//! the file, and one with unsaved text never writes over a change made
//! elsewhere but shows both choices.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use app_core::boards::{STORYBOARD_FILE, STORYBOARD_TEXT_FILE};
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    resizable::{ResizableState, h_resizable, resizable_panel, v_resizable},
};
use gpui_kit::*;

use super::Shell;
use super::board::{BoardDoc, BoardEvent, BoardView};
use super::notes::OpenNote;
use super::overlays;
use super::saving;
use crate::panes::PaneKind;
use crate::ui;

/// The board of the open folder.
struct OpenBoard {
    doc: Entity<BoardDoc>,
    _subscription: Subscription,
}

/// What a Storyboard pane holds.
struct Storyboard {
    board: Entity<BoardView>,
    text: OpenNote,
    text_shown: bool,
    /// Whether the board and the text sit side by side, as last measured.
    side_by_side: bool,
    /// Their shares, side by side and one above the other.
    across: Entity<ResizableState>,
    down: Entity<ResizableState>,
}

/// The Storyboard panes that have been shown, by (section id, pane id).
#[derive(Default)]
pub(super) struct Storyboards {
    /// The folder they belong to.
    folder: Option<String>,
    board: Option<OpenBoard>,
    panes: HashMap<(u32, u32), Storyboard>,
}

impl Shell {
    /// Keeps the boards in step with the panes and the open folder: one that
    /// shows for the first time is opened, one whose pane or folder is gone
    /// is saved and closed. Called at the start of a frame.
    pub(super) fn sync_storyboards(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self.file_tree.read(cx).folder().map(str::to_string);
        if self.storyboards.folder != folder {
            let gone: Vec<(u32, u32)> = self.storyboards.panes.keys().copied().collect();
            self.close_storyboards(gone, cx);
            self.storyboards.folder = folder.clone();
        }
        let is_storyboard = |section: &crate::sections::Section, pane: &u32| {
            section.panes.kind_of(*pane) == Some(PaneKind::Storyboard)
        };
        let live: HashSet<(u32, u32)> = self
            .sections
            .items()
            .iter()
            .flat_map(|section| {
                let panes = section.panes.leaf_ids().into_iter();
                panes
                    .filter(move |pane| is_storyboard(section, pane))
                    .map(move |pane| (section.id, pane))
            })
            .collect();
        let gone = self.storyboards.panes.keys().filter(|key| !live.contains(key)).copied().collect();
        self.close_storyboards(gone, cx);

        let Some(folder) = folder else {
            return;
        };
        let active = self.sections.active();
        let new: Vec<(u32, u32)> = active
            .panes
            .leaf_ids()
            .into_iter()
            .filter(|pane| is_storyboard(active, pane))
            .map(|pane| (active.id, pane))
            .filter(|key| !self.storyboards.panes.contains_key(key))
            .collect();
        for key in new {
            let doc = self.open_board(&folder, window, cx);
            let board = cx.new(|cx| BoardView::new(doc, window, cx));
            let text = self.open_note_doc(&folder, STORYBOARD_TEXT_FILE, true, window, cx);
            let share = ui::STORYBOARD_BOARD_SHARE;
            self.storyboards.panes.insert(
                key,
                Storyboard {
                    board,
                    text,
                    text_shown: true,
                    side_by_side: true,
                    across: saving::seed_split(share, cx),
                    down: saving::seed_split(share, cx),
                },
            );
        }
    }

    /// The folder's board, opened with the first pane that shows it.
    fn open_board(&mut self, folder: &str, window: &mut Window, cx: &mut Context<Self>) -> Entity<BoardDoc> {
        if let Some(open) = &self.storyboards.board {
            return open.doc.clone();
        }
        let (root, writer) = (PathBuf::from(folder), self.notes.writer());
        let doc = cx.new(|cx| BoardDoc::new(root, writer, cx));
        let subscription = cx.subscribe_in(&doc, window, |shell, _, event: &BoardEvent, window, cx| match event {
            // The pane shows it too.
            BoardEvent::LoadFailed(reason) => {
                shell.log_error(format!("Could not open {STORYBOARD_FILE}: {reason}"), cx);
            }
            BoardEvent::SaveFailed(reason) => {
                let what = format!("Could not save {STORYBOARD_FILE}: {reason}");
                shell.log_error(&what, cx);
                overlays::notify_error(what, window, cx);
            }
        });
        self.storyboards.board = Some(OpenBoard {
            doc: doc.clone(),
            _subscription: subscription,
        });
        doc
    }

    /// Saves and closes these panes' parts; with the last one, the board.
    fn close_storyboards(&mut self, gone: Vec<(u32, u32)>, cx: &mut Context<Self>) {
        if gone.is_empty() {
            return;
        }
        for key in gone {
            if let Some(pane) = self.storyboards.panes.remove(&key) {
                pane.board.update(cx, |board, cx| board.close(cx));
                pane.text.close(cx);
            }
        }
        if self.storyboards.panes.is_empty()
            && let Some(open) = self.storyboards.board.take()
        {
            open.doc.update(cx, |doc, cx| doc.save(cx));
        }
    }

    /// Before quitting, ahead of waiting for the writer: what is unsaved on
    /// the board and in the texts is queued to be written.
    pub(super) fn save_storyboards(&mut self, cx: &mut Context<Self>) {
        for pane in self.storyboards.panes.values() {
            pane.board.update(cx, |board, cx| board.close(cx));
            pane.text.save(cx);
        }
        if let Some(open) = &self.storyboards.board {
            open.doc.update(cx, |doc, cx| doc.save(cx));
        }
    }

    /// Two panes swapped what they show: their boards and texts go with it.
    pub(super) fn swap_storyboards(&mut self, section: u32, a: u32, b: u32) {
        let panes = &mut self.storyboards.panes;
        let (first, second) = (panes.remove(&(section, a)), panes.remove(&(section, b)));
        panes.extend(first.map(|pane| ((section, b), pane)));
        panes.extend(second.map(|pane| ((section, a), pane)));
    }

    fn toggle_storyboard_text(&mut self, section: u32, pane: u32, cx: &mut Context<Self>) {
        if let Some(pane) = self.storyboards.panes.get_mut(&(section, pane)) {
            pane.text_shown = !pane.text_shown;
            cx.notify();
        }
    }

    /// The body of a Storyboard pane.
    pub(super) fn render_storyboard(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
        if self.storyboards.folder.is_none() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Open a folder to use the storyboard.")
                .into_any_element();
        }
        let Some(open) = self.storyboards.panes.get(&(section, pane)) else {
            return div().into_any_element();
        };
        let body = if open.text_shown {
            let border = cx.theme().border;
            let text = div().size_full().border_color(border).child(open.text.view());
            let id = SharedString::from(format!("storyboard-{section}-{pane}-{}", open.side_by_side));
            let (group, state, text) = if open.side_by_side {
                (h_resizable(id), &open.across, text.border_l(px(ui::HAIRLINE)))
            } else {
                (v_resizable(id), &open.down, text.border_t(px(ui::HAIRLINE)))
            };
            let room = || resizable_panel().size_range(px(ui::STORYBOARD_PART_MIN)..Pixels::MAX);
            group
                .with_state(state)
                .with_handle_appearance(ui::gap_handle())
                .child(room().child(open.board.clone()))
                .child(room().child(text))
                .into_any_element()
        } else {
            open.board.clone().into_any_element()
        };
        let shell = cx.entity().downgrade();
        div()
            .size_full()
            // Measures the pane, to fit the text beside the board or not.
            .on_prepaint(move |bounds, _, cx| {
                let side_by_side = f32::from(bounds.size.width) >= ui::STORYBOARD_SIDE_MIN_WIDTH;
                let shell = shell.clone();
                // After the frame: this one is being drawn.
                cx.defer(move |cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        if let Some(open) = shell.storyboards.panes.get_mut(&(section, pane))
                            && open.side_by_side != side_by_side
                        {
                            open.side_by_side = side_by_side;
                            cx.notify();
                        }
                    });
                });
            })
            .child(body)
            .into_any_element()
    }

    /// The switch of the text side, in the strip. `None` without a folder:
    /// there is no text to show.
    pub(super) fn render_storyboard_toggle(
        &self,
        section: u32,
        pane: u32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.storyboards.panes.get(&(section, pane))?;
        // Shows what a press does.
        let (icon, tip) = if open.text_shown {
            ("icons/panel-right-close.svg", "Hide text")
        } else {
            ("icons/panel-right-open.svg", "Show text")
        };
        Some(
            div()
                .flex_none()
                .h_full()
                .flex()
                .items_center()
                // The strip's press focuses the pane; the button only toggles.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new(SharedString::from(format!("storyboard-text-{section}-{pane}")))
                        .ghost()
                        .xsmall()
                        .icon(Icon::default().path(icon))
                        .tooltip(tip)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.focus_pane(section, pane, cx);
                            this.toggle_storyboard_text(section, pane, cx);
                        })),
                )
                .into_any_element(),
        )
    }
}
