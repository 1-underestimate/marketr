//! The Log dock panel, and how the shell writes to it. The log itself is
//! `crate::applog`.

use std::time::Instant;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;

use super::Shell;
use crate::applog::{self, Level};
use crate::ui;
use crate::views;

/// Id of the dock panel that shows the log.
pub(super) const PANEL_ID: &str = "log";

impl Shell {
    pub(super) fn log_info(&mut self, text: impl AsRef<str>, cx: &mut Context<Self>) {
        self.log_entry(Level::Info, text.as_ref(), cx);
    }

    pub(super) fn log_warning(&mut self, text: impl AsRef<str>, cx: &mut Context<Self>) {
        self.log_entry(Level::Warning, text.as_ref(), cx);
    }

    pub(super) fn log_error(&mut self, text: impl AsRef<str>, cx: &mut Context<Self>) {
        self.log_entry(Level::Error, text.as_ref(), cx);
    }

    fn log_entry(&mut self, level: Level, text: &str, cx: &mut Context<Self>) {
        self.log.push(level, text);
        // Errors also go to the console of a development run.
        if level == Level::Error {
            eprintln!("{text}");
        }
        cx.notify();
    }

    /// The Log panel: what happened, newest first, each with how long ago.
    pub(super) fn render_log_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, warning, danger) = (theme.muted_foreground, theme.warning, theme.danger);
        if self.log.is_empty() {
            return views::page()
                .child(views::heading("Log", "What the app did, newest first", cx))
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child("Nothing has happened yet."),
                )
                .into_any_element();
        }
        let now = Instant::now();
        let mut rows = v_flex().w_full().gap(px(ui::LOG_ROW_GAP));
        for entry in self.log.newest_first() {
            let colour = match entry.level {
                Level::Info => muted,
                Level::Warning => warning,
                Level::Error => danger,
            };
            rows = rows.child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_start()
                    .text_xs()
                    .child(
                        div()
                            .flex_none()
                            .w(px(ui::LOG_AGE_WIDTH))
                            .text_color(muted)
                            .child(applog::age(now.duration_since(entry.at))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .mt(px(ui::LOG_DOT_TOP))
                            .size(px(ui::STATUS_DOT))
                            .rounded_full()
                            .bg(colour),
                    )
                    .child(div().flex_1().min_w_0().child(entry.text.clone())),
            );
        }
        div()
            .id("log-panel")
            .size_full()
            .overflow_y_scroll()
            .p_3()
            .child(rows)
            .into_any_element()
    }
}
