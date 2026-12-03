//! A short note in the status bar that goes by itself: what the app just did
//! when it needs no answer, such as a saved clip. Unlike a notification it
//! covers nothing, so the web pages stay live under it (a notification
//! swaps every page for a picture while it shows). Callers write the log
//! themselves.

use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::*;

use super::Shell;
use crate::ui;

/// The note showing, and the timer that takes it away.
#[derive(Default)]
pub(super) struct StatusNote {
    text: Option<SharedString>,
    /// Dropping it cancels it: a newer note gets its full time.
    _timer: Option<Task<()>>,
}

impl Shell {
    /// Shows `text` in the status bar for a few seconds.
    pub(super) fn show_status(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status_note.text = Some(text.into());
        self.status_note._timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(ui::STATUS_NOTE_MS))
                .await;
            let _ = this.update(cx, |shell, cx| {
                shell.status_note.text = None;
                shell.status_note._timer = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The note, for the left of the status bar; `None` when there is none.
    pub(super) fn render_status_note(&self, cx: &App) -> Option<AnyElement> {
        let text = self.status_note.text.clone()?;
        Some(
            h_flex()
                .min_w_0()
                .max_w(px(ui::STATUS_NOTE_MAX_WIDTH))
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(text),
                )
                .into_any_element(),
        )
    }
}
