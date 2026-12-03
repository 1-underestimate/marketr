//! The bars around the work area: the title bar (menus left, product name
//! and the Settings button right) and the status bar.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex,
    status_bar::StatusBar,
};
use gpui_kit::*;

use super::Shell;
use super::actions;
use crate::branding::{APP_NAME, APP_VERSION};
use crate::commands::Command;
use crate::docks::DockSide;
use crate::ui;

impl Shell {
    pub(super) fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = Button::new("title-settings")
            .ghost()
            .xsmall()
            .icon(Icon::default().path(Command::Settings.icon_path()))
            .tooltip_with_action(
                "Settings",
                actions::action(Command::Settings).as_ref(),
                None,
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx)));
        TitleBar::new()
            .h(px(ui::TITLE_BAR_HEIGHT))
            .bg(ui::canvas(cx))
            .border_b_0()
            // Sized by its content: the menu bar fills its parent's width.
            .child(h_flex().min_w_0().items_center().child(self.app_menu_bar.clone()))
            .child(
                h_flex()
                    .flex_none()
                    .items_center()
                    .child(
                        div()
                            .pl(px(ui::TITLE_BAR_GAP))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(APP_NAME),
                    )
                    .child(
                        div()
                            .mx(px(ui::TITLE_BAR_SETTINGS_GAP))
                            // The bar moves the window from a press; this
                            // press only opens Settings.
                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                            })
                            .child(settings),
                    ),
            )
    }

    pub(super) fn render_status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let section = self.sections.active();
        let panes = match section.panes.leaf_count() {
            1 => "1 pane".to_string(),
            count => format!("{count} panes"),
        };
        // The file last opened in the tree, until it has a viewer.
        let opened = self.opened_file.clone().map(|path| {
            h_flex()
                .min_w_0()
                .max_w(px(ui::STATUS_PATH_MAX_WIDTH))
                .gap(px(ui::STATUS_GAP))
                .items_center()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(Icon::default().path("icons/file.svg").xsmall().flex_none())
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(path),
                )
        });
        // A short note (a saved clip) takes the path's place while it shows.
        let note = self.render_status_note(cx);
        let opened = if note.is_some() { None } else { opened };
        let developer = self.render_developer_mark(cx);
        StatusBar::new()
            .h(px(ui::STATUS_BAR_HEIGHT))
            .bg(ui::canvas(cx))
            .border_t_0()
            .left(
                h_flex()
                    .items_center()
                    .gap(px(ui::STATUS_GAP))
                    .child(
                        div()
                            .w(px(ui::STATUS_DOT))
                            .h(px(ui::STATUS_DOT))
                            .rounded_full()
                            .bg(cx.theme().primary),
                    )
                    .child(
                        div()
                            .text_xs()
                            .child(format!("{} · {panes}", section.name)),
                    )
                    .children(opened)
                    .children(note),
            )
            .right(
                h_flex()
                    .items_center()
                    .gap(px(ui::STATUS_GAP * 2.))
                    .text_xs()
                    .children(developer)
                    .child(section.panes.focused_kind().title())
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(format!("v{APP_VERSION}")),
                    )
                    .child(
                        h_flex().gap(px(ui::STATUS_TOGGLE_GAP)).children(
                            DockSide::ALL.map(|side| self.render_dock_toggle(side, cx)),
                        ),
                    ),
            )
    }

    /// A dock's switch at the right end of the status bar. Filled grey while
    /// the dock shows, like Files in the rail; orange stays for focus.
    fn render_dock_toggle(&self, side: DockSide, cx: &mut Context<Self>) -> Button {
        let on = self.docks.dock(side).is_visible();
        let theme = cx.theme();
        let (fill, fg, muted) = (theme.secondary, theme.foreground, theme.muted_foreground);
        let button = Button::new(SharedString::from(format!("toggle-dock-{}", side.id())))
            .ghost()
            .xsmall()
            .w(px(ui::STATUS_TOGGLE_SIZE))
            .h(px(ui::STATUS_TOGGLE_SIZE))
            .rounded(px(ui::ROW_RADIUS))
            .child(
                Icon::default()
                    .path(side.icon_path())
                    .w(px(ui::STATUS_TOGGLE_ICON_SIZE))
                    .h(px(ui::STATUS_TOGGLE_ICON_SIZE)),
            )
            .tooltip_with_action(
                format!("Toggle {}", side.title()),
                actions::action(Command::ToggleDock(side)).as_ref(),
                None,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_dock(side, cx)));
        if on {
            button.bg(fill).text_color(fg)
        } else {
            button.text_color(muted)
        }
    }
}
