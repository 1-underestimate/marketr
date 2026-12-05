//! A short note in the status bar that goes by itself: what the app just did
//! when it needs no answer, such as a saved clip. Unlike a notification it
//! covers nothing, so the web pages stay live under it (a notification
//! swaps every page for a picture while it shows). Callers write the log
//! themselves. A note about a file the app just wrote (an export) shows it
//! in the file tree when clicked.

use std::time::Duration;

use app_core::RelPath;
use gpui_kit::component::{ActiveTheme as _, h_flex, tooltip::Tooltip};
use gpui_kit::*;

use super::Shell;
use crate::ui;

/// The note showing, and the timer that takes it away.
#[derive(Default)]
pub(super) struct StatusNote {
    text: Option<SharedString>,
    /// The file the note is about: a click shows it in the file tree.
    file: Option<RelPath>,
    /// Dropping it cancels it: a newer note gets its full time.
    _timer: Option<Task<()>>,
}

impl Shell {
    /// Shows `text` in the status bar for a few seconds.
    pub(super) fn show_status(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status_note.file = None;
        self.status_note.text = Some(text.into());
        self.status_note._timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ui::STATUS_NOTE_MS))
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.status_note.text = None;
                shell.status_note.file = None;
                shell.status_note._timer = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Shows `text` about `file` (inside the open folder); a click on it
    /// shows the file in the tree.
    pub(super) fn show_status_file(&mut self, text: impl Into<SharedString>, file: RelPath, cx: &mut Context<Self>) {
        self.show_status(text, cx);
        self.status_note.file = Some(file);
    }

    /// Shows `file` in the file tree: the tree comes out if it was hidden,
    /// the folders above the file open, and the file is selected.
    fn reveal_in_tree(&mut self, file: RelPath, window: &mut Window, cx: &mut Context<Self>) {
        if !self.file_tree_visible {
            self.toggle_file_tree(cx);
        }
        self.file_tree.update(cx, |tree, cx| tree.reveal(file, window, cx));
    }

    /// The note, for the left of the status bar; `None` when there is none.
    pub(super) fn render_status_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let text = self.status_note.text.clone()?;
        let theme = cx.theme();
        let (fg, hover) = (theme.foreground, theme.secondary);
        let line = div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(text);
        let note = h_flex()
            .id("status-note")
            .min_w_0()
            .max_w(px(ui::STATUS_NOTE_MAX_WIDTH))
            .text_xs()
            .text_color(fg)
            .child(line);
        Some(match self.status_note.file.clone() {
            Some(file) => note
                .px(px(ui::STATUS_NOTE_PADDING_X))
                .rounded(px(ui::ROW_RADIUS))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .tooltip(|window, cx| Tooltip::new("Show it in the file tree").build(window, cx))
                .on_click(cx.listener(move |shell, _, window, cx| shell.reveal_in_tree(file.clone(), window, cx)))
                .into_any_element(),
            None => note.into_any_element(),
        })
    }
}
