//! Developer mode on screen: the switch (with the notice before it turns
//! on), the mark in the status bar and the Developer dock panel that lists
//! the external tools. What the mode is, and the tools, is
//! `crate::developer`.

use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::*;

use super::Shell;
use super::overlays;
use crate::developer::{self, ExternalTool};
use crate::ui;
use crate::views;

const HINT: &str = "Tools that work outside official APIs, at your own risk";

impl Shell {
    /// Turns Developer mode off at once; turning it on asks first, with
    /// what can happen.
    pub fn toggle_developer_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.developer_mode {
            let extensions = self.extensions_running();
            self.set_developer_mode(false, cx);
            let message = if extensions {
                "Developer mode is off. Your extensions are switched off; reload open pages to clear what they changed."
            } else {
                "Developer mode is off."
            };
            overlays::notify_info(message.to_string(), window, cx);
            return;
        }
        let shell = cx.weak_entity();
        overlays::confirm(
            "Turn on Developer mode?",
            developer::NOTICE,
            "Turn On",
            move |_, cx| {
                let _ = shell.update(cx, |shell, cx| shell.set_developer_mode(true, cx));
            },
            window,
            cx,
        );
    }

    /// Sets the mode without asking. Turning it on shows the Developer
    /// panel and looks the tools up.
    pub fn set_developer_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.developer_mode == on {
            return;
        }
        // The user's own choice from now on: saved as it is.
        self.extensions.set_developer_for_run(false);
        self.developer_mode = on;
        if on {
            self.docks.show_panel(developer::PANEL_ID);
            self.find_tools(cx);
        }
        // Extensions run only while it is on.
        self.extensions_developer_mode_changed(cx);
        cx.notify();
    }

    /// Looks the external tools up off the UI thread. Nothing is started.
    pub(super) fn find_tools(&mut self, cx: &mut Context<Self>) {
        let task = cx.background_spawn(async { developer::find_all() });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |shell, cx| {
                shell.tools = Some(found);
                cx.notify();
            });
        })
        .detach();
    }

    /// The mark in the status bar while the mode is on; a click shows the
    /// Developer panel.
    pub(super) fn render_developer_mark(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.developer_mode {
            return None;
        }
        let warning = cx.theme().warning;
        Some(
            div()
                .id("status-developer")
                .px(px(ui::STATUS_MARK_PADDING_X))
                .rounded(px(ui::ROW_RADIUS))
                .border_1()
                .border_color(warning.opacity(0.6))
                .text_color(warning)
                .cursor_pointer()
                .child("DEV")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_panel(developer::PANEL_ID, cx);
                }))
                .into_any_element(),
        )
    }

    /// The Developer dock panel: the switch while the mode is off, the
    /// external tools and where each was found while it is on.
    pub(super) fn render_developer_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let note = |text: &'static str| div().text_sm().text_color(muted).child(text);

        if !self.developer_mode {
            return views::page()
                .child(views::heading("Developer", HINT, cx))
                .child(note(
                    "Developer mode is off. Turning it on lists the external tools the app can use; \
                     you will see what can happen first.",
                ))
                .child(
                    h_flex().child(
                        Button::new("developer-turn-on")
                            .outline()
                            .small()
                            .label("Turn On Developer Mode...")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_developer_mode(window, cx);
                            })),
                    ),
                )
                .into_any_element();
        }

        let caution = h_flex()
            .flex_none()
            .gap_2()
            .items_start()
            .child(
                Icon::default()
                    .path("icons/triangle-alert.svg")
                    .small()
                    .flex_none()
                    .text_color(warning),
            )
            .child(
                div().min_w_0().text_xs().text_color(muted).child(
                    "These tools are unofficial. They can break a service's terms of use and \
                     get an account limited or suspended.",
                ),
            );

        let mut tools = v_flex().flex_none().gap_2();
        for (index, tool) in developer::TOOLS.iter().enumerate() {
            let found = self.tools.as_ref().map(|found| found.get(index).cloned().flatten());
            tools = tools.child(tool_card(tool, found, cx));
        }

        let buttons = h_flex()
            .flex_none()
            .gap_2()
            .child(
                Button::new("developer-find-tools")
                    .outline()
                    .small()
                    .label("Check Again")
                    .on_click(cx.listener(|this, _, _, cx| this.find_tools(cx))),
            )
            .child(
                Button::new("developer-turn-off")
                    .ghost()
                    .small()
                    .label("Turn Off")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_developer_mode(window, cx);
                    })),
            );

        views::page()
            .id("developer-panel")
            .overflow_y_scroll()
            .child(views::heading("Developer", HINT, cx))
            .child(caution)
            .child(tools)
            .child(buttons)
            .child(note(
                "Nothing here is installed or started by the app. No feature calls these tools yet.",
            ))
            .into_any_element()
    }
}

/// One external tool: its name, whether it is installed (`None` while that
/// is being looked up), what it is for, what it can cost and where to get it.
fn tool_card(tool: &'static ExternalTool, found: Option<Option<PathBuf>>, cx: &App) -> Div {
    let theme = cx.theme();
    let (muted, border, success) = (theme.muted_foreground, theme.border, theme.success);
    let (state, colour) = match &found {
        None => ("Looking...", muted),
        Some(Some(_)) => ("Installed", success),
        Some(None) => ("Not installed", muted),
    };
    let path = found.flatten().map(|path| {
        div()
            .text_xs()
            .text_color(muted)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(path.display().to_string())
    });
    v_flex()
        .w_full()
        .gap_2()
        .p_3()
        .rounded(px(ui::TOOL_CARD_RADIUS))
        .border_1()
        .border_color(border)
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tool.name),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .gap_1()
                        .items_center()
                        .text_xs()
                        .text_color(colour)
                        .child(
                            div()
                                .size(px(ui::STATUS_DOT))
                                .rounded_full()
                                .bg(colour),
                        )
                        .child(state),
                ),
        )
        .children(path)
        .child(div().text_xs().child(tool.does))
        .child(div().text_xs().text_color(muted).child(tool.risk))
        .child(
            h_flex().child(
                Button::new(SharedString::from(format!("developer-get-{}", tool.id)))
                    .outline()
                    .small()
                    .icon(Icon::default().path("icons/external-link.svg"))
                    .label(format!("Get {}", tool.name))
                    .on_click(move |_, _, cx| cx.open_url(tool.url)),
            ),
        )
}
