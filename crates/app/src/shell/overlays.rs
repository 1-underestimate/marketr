//! Every overlay the shell opens: the command palette, the About box and
//! the short notifications in the window's corner.
//!
//! They are GPUI overlays, and a web pane will cover any of them (see
//! docs/research/2026-11-28_webview_spike.md). So dialogs open and close
//! only through `open` and `close` here, and notifications only through
//! `notify`: the overlay guard that hides or cuts out web panes later hooks
//! those and nothing else. One more kind exists: the file tree rows'
//! context menus, which gpui-kit's `ContextMenu` opens on a right click
//! (`file_tree/render.rs`, `tree_menu`). They open over the sidebar, but a
//! long menu can reach a pane, so the guard must cover them too.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, WindowExt as _,
    command::{Command as CommandList, CommandItem, CommandState},
    dialog::{Dialog, DialogEntrance},
    notification::Notification,
    v_flex,
};
use gpui_kit::*;

use super::Shell;
use super::actions;
use crate::branding::{APP_NAME, APP_VERSION};
use crate::commands::{Command, Labels};
use crate::fuzzy;
use crate::ui;

/// Key context of the palette, for its own key bindings.
const PALETTE_CONTEXT: &str = "Palette";

actions!(palette, [ClosePalette]);

/// Escape closes the palette at once, even with text typed. The binding
/// sits at the depth of the focused query field and comes after the
/// library's, so it wins over the field clearing its text first.
pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new(
        "escape",
        ClosePalette,
        Some("Palette > Input"),
    )]);
}

/// Opens an overlay. The one place overlays are shown.
fn open(
    window: &mut Window,
    cx: &mut App,
    build: impl Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static,
) {
    window.open_dialog(cx, build);
}

/// Closes the newest overlay. The one place overlays are taken down.
fn close(window: &mut Window, cx: &mut App) {
    window.close_dialog(cx);
}

/// Shows a short message that hides by itself and blocks nothing. The one
/// place notifications are shown.
fn notify(note: Notification, window: &mut Window, cx: &mut App) {
    window.push_notification(note, cx);
}

/// Something went wrong; the work goes on.
pub(super) fn notify_error(message: String, window: &mut Window, cx: &mut App) {
    notify(Notification::error(message), window, cx);
}

/// Something works less well than it should.
pub(super) fn notify_warning(message: String, window: &mut Window, cx: &mut App) {
    notify(Notification::warning(message), window, cx);
}

/// What just happened, or what to do first.
pub(super) fn notify_info(message: String, window: &mut Window, cx: &mut App) {
    notify(Notification::info(message), window, cx);
}

/// Asks before something risky: what it is, what it means, and a button
/// that names what goes ahead. Cancel and Escape change nothing.
pub(super) fn confirm(
    title: &'static str,
    description: &'static str,
    ok_text: &'static str,
    on_ok: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let on_ok = Rc::new(on_ok);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let on_ok = on_ok.clone();
        alert
            .confirm()
            .width(px(ui::CONFIRM_WIDTH))
            .title(title)
            .description(description)
            .ok_text(ok_text)
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                true
            })
    });
}

/// The command palette's content: a query field over every command,
/// ranked by `fuzzy`, each row with its key at the right.
pub(super) struct Palette {
    state: Entity<CommandState>,
    query: String,
    shell: WeakEntity<Shell>,
    /// Whether the palette is the overlay showing.
    open: bool,
}

impl Palette {
    pub(super) fn new(
        window: &mut Window,
        shell: WeakEntity<Shell>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            state: cx.new(|cx| CommandState::new(window, cx)),
            query: String::new(),
            shell,
            open: false,
        }
    }

    /// The commands matching the query, best first, as palette rows.
    fn items(&self, cx: &App) -> Vec<CommandItem> {
        let Some(shell) = self.shell.upgrade() else {
            return Vec::new();
        };
        let shell = shell.read(cx);
        let names: Vec<String> = shell
            .sections
            .items()
            .iter()
            .map(|section| section.name.clone())
            .collect();
        let labels = Labels {
            nav_expanded: shell.nav.is_expanded(),
            section_names: &names,
        };
        let commands = Command::palette(names.len());
        // The shown label, and the stable id as an alias.
        let texts: Vec<[String; 2]> = commands
            .iter()
            .map(|command| [command.palette_label(labels), command.id()])
            .collect();
        fuzzy::rank(&self.query, &texts)
            .into_iter()
            .map(|index| {
                let command = commands[index];
                let [label, _] = &texts[index];
                CommandItem::new()
                    .label(label.clone())
                    .icon(Icon::default().path(command.icon_path()))
                    // The row shows this action's key binding.
                    .action(actions::action(command))
            })
            .collect()
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            close(window, cx);
        }
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.weak_entity();
        let confirmed = cx.weak_entity();
        let muted = cx.theme().muted_foreground;
        div()
            .key_context(PALETTE_CONTEXT)
            .on_action(cx.listener(|this, _: &ClosePalette, window, cx| this.close(window, cx)))
            .child(
                CommandList::new(&self.state)
                    .items(self.items(cx))
                    // Ranked here: the list keeps the given order.
                    .filterable(false)
                    .bordered(false)
                    .placeholder("Type a command")
                    .max_h(px(ui::PALETTE_LIST_MAX_HEIGHT))
                    .empty(move |_, _, _| {
                        div()
                            .p_4()
                            .text_sm()
                            .text_color(muted)
                            .child("No command matches.")
                    })
                    .on_query(move |query, _, cx| {
                        let _ = palette.update(cx, |palette, cx| {
                            palette.query = query.to_string();
                            cx.notify();
                        });
                    })
                    // The row's action is already dispatched; only close.
                    .on_confirm(move |_, window, cx| {
                        let _ = confirmed.update(cx, |palette, cx| palette.close(window, cx));
                    }),
            )
    }
}

impl Shell {
    /// Opens the palette, or closes it when it is the overlay showing.
    pub fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let palette = self.palette.clone();
        let showing = palette.read(cx).open && window.has_active_dialog(cx);
        if showing {
            palette.update(cx, |palette, cx| palette.close(window, cx));
            return;
        }
        // A fresh start: no query, every command listed.
        let state = palette.update(cx, |palette, cx| {
            palette.open = true;
            palette.query.clear();
            cx.notify();
            palette.state.clone()
        });
        state.update(cx, |state, cx| state.set_query("", window, cx));

        let focus_once = Rc::new(Cell::new(true));
        let closed = palette.downgrade();
        open(window, cx, move |dialog, window, cx| {
            if focus_once.replace(false) {
                let state = state.clone();
                window.defer(cx, move |window, cx| {
                    let handle = state.read(cx).focus_handle(cx);
                    handle.focus(window, cx);
                });
            }
            let palette = palette.clone();
            let closed = closed.clone();
            dialog
                .w(px(ui::PALETTE_WIDTH))
                .margin_top(px(ui::palette_top()))
                .p_0()
                .close_button(false)
                .entrance(DialogEntrance::None)
                .overlay_closable(true)
                .keyboard(true)
                // Closed by a click outside or the dialog's own Escape.
                .on_close(move |_, _, cx| {
                    let _ = closed.update(cx, |palette, _| palette.open = false);
                })
                .content(move |content, _, _| content.child(palette.clone()))
        });
    }
}

/// Help > About: the product name and the version, as in the status bar.
pub(super) fn open_about(window: &mut Window, cx: &mut App) {
    open(window, cx, |dialog, _, cx| {
        let muted = cx.theme().muted_foreground;
        dialog
            .title(format!("About {APP_NAME}"))
            .w(px(ui::ABOUT_WIDTH))
            .margin_top(px(ui::palette_top()))
            .entrance(DialogEntrance::None)
            .overlay_closable(true)
            .keyboard(true)
            .child(
                v_flex()
                    .gap(px(ui::ABOUT_GAP))
                    .child(div().text_sm().child(format!("Version {APP_VERSION}")))
                    .child(div().text_xs().text_color(muted).child(
                        "A local-first desktop app for marketing work. The name is tentative.",
                    )),
            )
    });
}
