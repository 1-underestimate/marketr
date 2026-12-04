//! Every overlay the shell opens: the command palette, the About box, the
//! Settings dialog (its content is `settings`) and the short notifications
//! in the window's corner.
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
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    command::{Command as CommandList, CommandItem, CommandState},
    dialog::{Dialog, DialogEntrance},
    h_flex,
    notification::Notification,
    v_flex,
};
use gpui_kit::*;

use super::Shell;
use super::actions;
use super::settings::SettingsView;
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
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    ok_text: &'static str,
    on_ok: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let on_ok = Rc::new(on_ok);
    let (title, description) = (title.into(), description.into());
    window.open_alert_dialog(cx, move |alert, _, _| {
        let on_ok = on_ok.clone();
        alert
            .confirm()
            .width(px(ui::CONFIRM_WIDTH))
            .title(title.clone())
            .description(description.clone())
            .ok_text(ok_text)
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                true
            })
    });
}

/// Asks before something is sent: like `confirm`, with a body built by
/// `body` (a list of what goes where) and a button whose words are made
/// for the case ("Post to 3 channels now").
pub(super) fn confirm_with(
    title: impl Into<SharedString>,
    body: impl Fn(&App) -> AnyElement + 'static,
    ok_text: impl Into<SharedString>,
    on_ok: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let on_ok = Rc::new(on_ok);
    let body = Rc::new(body);
    let (title, ok_text) = (title.into(), ok_text.into());
    window.open_alert_dialog(cx, move |alert, _, cx| {
        let on_ok = on_ok.clone();
        alert
            .confirm()
            .width(px(ui::CONFIRM_WIDTH))
            .title(title.clone())
            .description(body(cx))
            .ok_text(ok_text.clone())
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                true
            })
    });
}

/// A small form in a dialog (the schedule form): `content` and its own
/// buttons. Escape closes it; a click outside does not, so a half-filled
/// form is not lost by a stray click.
pub(super) fn open_form(title: impl Into<SharedString>, width: f32, content: AnyView, window: &mut Window, cx: &mut App) {
    let title = title.into();
    open(window, cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .w(px(width))
            .margin_top(px(ui::palette_top()))
            .entrance(DialogEntrance::None)
            .overlay_closable(false)
            .keyboard(true)
            .child(content.clone())
    });
}

/// Closes the form `open_form` opened (the newest overlay).
pub(super) fn close_form(window: &mut Window, cx: &mut App) {
    close(window, cx);
}

/// What the palette lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PaletteMode {
    /// Every command.
    Commands,
    /// The notes by name: the quick switcher.
    Notes,
    /// The notes whose text matches.
    Search,
}

/// Rows a note picker shows at most.
const NOTE_ROWS: usize = 40;

/// A picker row for a note: its title, and under it a quieter line (its
/// path, or the line that matched).
fn note_row(title: String, detail: String, icon: &'static str) -> CommandItem {
    let label = format!("{title} {detail}");
    CommandItem::new().label(label).child(move |_, cx| {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(Icon::default().path(icon).small().flex_none().text_color(muted))
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .text_color(muted)
                            .child(detail.clone()),
                    ),
            )
    })
}

/// The palette's content: a query field over a list. It lists every
/// command, ranked by `fuzzy`, each row with its key at the right; or the
/// notes, by name or by text.
pub(super) struct Palette {
    state: Entity<CommandState>,
    mode: PaletteMode,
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
            mode: PaletteMode::Commands,
            query: String::new(),
            shell,
            open: false,
        }
    }

    /// The rows for the query, best first.
    fn items(&self, cx: &App) -> Vec<CommandItem> {
        let Some(shell) = self.shell.upgrade() else {
            return Vec::new();
        };
        let shell = shell.read(cx);
        match self.mode {
            PaletteMode::Commands => {}
            PaletteMode::Notes => return self.note_items(shell, cx),
            PaletteMode::Search => return self.search_items(shell, cx),
        }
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

    /// The notes whose title, alias or path matches the query (the most
    /// recently changed ones while it is empty), then a row that creates
    /// a note with the query as its name when no note has that name.
    fn note_items(&self, shell: &Shell, cx: &App) -> Vec<CommandItem> {
        let index = shell.index.read(cx);
        let query = self.query.trim();
        let found = index.vault().suggest(query, NOTE_ROWS);
        let exact = found.iter().any(|note| note.title.eq_ignore_ascii_case(query));
        let mut items: Vec<CommandItem> = found
            .into_iter()
            .map(|note| {
                let path = note.path.to_string();
                note_row(note.title, path.clone(), "icons/file-text.svg").action(Box::new(actions::OpenPath(path)))
            })
            .collect();
        if !query.is_empty() && !exact && !index.is_loading() {
            let name = query.to_string();
            items.push(
                CommandItem::new()
                    .label(format!("Create the note \u{201c}{name}\u{201d}"))
                    .icon(Icon::default().path("icons/file-plus.svg"))
                    .action(Box::new(actions::CreateNote(name))),
            );
        }
        items
    }

    /// The notes whose text matches the query, each with the first line
    /// that matched.
    fn search_items(&self, shell: &Shell, cx: &App) -> Vec<CommandItem> {
        let index = shell.index.read(cx);
        index
            .vault()
            .search(&self.query, NOTE_ROWS)
            .into_iter()
            .map(|hit| {
                let path = hit.path.to_string();
                let detail = hit
                    .snippets
                    .first()
                    .map_or_else(|| path.clone(), |snippet| snippet.text.clone());
                note_row(hit.title, detail, "icons/search.svg").action(Box::new(actions::OpenPath(path)))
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
        let (placeholder, nothing) = match self.mode {
            PaletteMode::Commands => ("Type a command", "No command matches."),
            PaletteMode::Notes => ("Go to a note", "No note matches."),
            PaletteMode::Search if self.query.trim().is_empty() => {
                ("Search in notes", "Type to search the text of every note.")
            }
            PaletteMode::Search => ("Search in notes", "No note has this text."),
        };
        div()
            .key_context(PALETTE_CONTEXT)
            .on_action(cx.listener(|this, _: &ClosePalette, window, cx| this.close(window, cx)))
            .child(
                CommandList::new(&self.state)
                    .items(self.items(cx))
                    // Ranked here: the list keeps the given order.
                    .filterable(false)
                    .bordered(false)
                    .placeholder(placeholder)
                    .max_h(px(ui::PALETTE_LIST_MAX_HEIGHT))
                    .empty(move |_, _, _| {
                        div()
                            .p_4()
                            .text_sm()
                            .text_color(muted)
                            .child(nothing)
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
    /// Opens the palette listing what `mode` names. When it already shows
    /// that, it closes instead; when it shows something else, it switches.
    pub(super) fn open_palette(&mut self, mode: PaletteMode, window: &mut Window, cx: &mut Context<Self>) {
        // One box at a time: Search Everything goes first.
        self.close_search_everything(window, cx);
        let palette = self.palette.clone();
        let showing = palette.read(cx).open && window.has_active_dialog(cx);
        if showing && palette.read(cx).mode == mode {
            palette.update(cx, |palette, cx| palette.close(window, cx));
            return;
        }
        // A fresh start: no query, everything listed.
        let state = palette.update(cx, |palette, cx| {
            palette.open = true;
            palette.mode = mode;
            palette.query.clear();
            cx.notify();
            palette.state.clone()
        });
        if showing {
            // Already up with another list: only its content changes.
            state.update(cx, |state, cx| state.set_query("", window, cx));
            return;
        }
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

impl Shell {
    /// Opens the palette listing what `mode` names with `query` typed in
    /// it (Search Everything's offer to search the notes' text).
    pub(super) fn open_palette_with(&mut self, mode: PaletteMode, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        let showing = self.palette.read(cx).open && window.has_active_dialog(cx);
        if !(showing && self.palette.read(cx).mode == mode) {
            self.open_palette(mode, window, cx);
        }
        let state = self.palette.update(cx, |palette, cx| {
            palette.query = query.to_string();
            cx.notify();
            palette.state.clone()
        });
        state.update(cx, |state, cx| state.set_query(query.to_string(), window, cx));
    }

    /// Closes the palette if it shows (Search Everything opens instead).
    pub(super) fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.read(cx).open && window.has_active_dialog(cx) {
            self.palette.update(cx, |palette, cx| palette.close(window, cx));
        }
    }
}

/// Search Everything (`search_box`): a dialog like the palette's, wider,
/// holding `content`. `focus` gives its field the keyboard once it shows;
/// `on_close` hears it go by Escape or a click outside.
pub(super) fn open_search_box(
    content: AnyView,
    focus: impl Fn(&mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let (focus, on_close) = (Rc::new(focus), Rc::new(on_close));
    let focus_once = Rc::new(Cell::new(true));
    open(window, cx, move |dialog, window, cx| {
        if focus_once.replace(false) {
            let focus = focus.clone();
            window.defer(cx, move |window, cx| focus(window, cx));
        }
        let (content, on_close) = (content.clone(), on_close.clone());
        dialog
            .w(px(ui::SEARCH_WIDTH))
            .margin_top(px(ui::palette_top()))
            .p_0()
            .close_button(false)
            .entrance(DialogEntrance::None)
            .overlay_closable(true)
            .keyboard(true)
            .on_close(move |_, _, cx| on_close(cx))
            .content(move |body, _, _| body.child(content.clone()))
    });
}

/// Closes Search Everything (the newest overlay).
pub(super) fn close_search_box(window: &mut Window, cx: &mut App) {
    close(window, cx);
}

/// Settings (the title bar's gear, File > Settings..., Ctrl+,): a dialog
/// holding `content`, which follows the shell. Escape and a click outside
/// close it. The caller makes sure only one is open.
pub(super) fn open_settings(content: Entity<SettingsView>, window: &mut Window, cx: &mut App) {
    open(window, cx, move |dialog, _, _| {
        dialog
            .title("Settings")
            .w(px(ui::SETTINGS_WIDTH))
            .margin_top(px(ui::palette_top()))
            .entrance(DialogEntrance::None)
            .overlay_closable(true)
            .keyboard(true)
            .child(content.clone())
    });
}

/// Closes the Settings dialog (the newest overlay), as a link in it that
/// leads elsewhere does.
pub(super) fn close_settings(window: &mut Window, cx: &mut App) {
    close(window, cx);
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
