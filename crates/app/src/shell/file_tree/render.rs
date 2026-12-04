//! Drawing the file tree: the header with the folder's name and buttons,
//! the empty state, and the rows. Only the rows in view are built (GPUI's
//! `uniform_list`), so a folder of 10,000 entries costs what a screenful
//! does.

use std::ops::Range;

use app_core::{EntryKind, RelPath};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::actions;
use super::FileTree;
use crate::commands::{self, Command, FILE_TREE_CONTEXT, Labels, MenuEntry};
use crate::tree_model::{self, Row, RowKind};
use crate::ui;

/// Buttons in the header, left to right.
const HEADER_COMMANDS: [Command; 4] = [
    Command::NewFile,
    Command::NewFolder,
    Command::RefreshFileTree,
    Command::CollapseAllFolders,
];

impl Render for FileTree {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Listings that landed since the last frame, in one rebuild.
        self.sync(window, cx);
        v_flex()
            .size_full()
            .child(self.render_header(cx))
            .child(self.render_body(cx))
    }
}

impl FileTree {
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let title: SharedString = match &self.folder {
            Some(folder) if self.workspace.is_some() || self.opening => {
                tree_model::folder_label(folder).into()
            }
            _ => "WORKSPACE".into(),
        };
        let buttons = self.workspace.is_some().then(|| {
            h_flex()
                .flex_none()
                .gap(px(ui::TREE_HEADER_BUTTON_GAP))
                .children(HEADER_COMMANDS.map(|command| self.header_button(command, cx)))
        });
        h_flex()
            .flex_none()
            .h(px(ui::SIDEBAR_HEADER_HEIGHT))
            .pl(px(ui::SIDEBAR_HEADER_PADDING_X))
            .pr(px(ui::TREE_HEADER_PADDING_RIGHT))
            .gap(px(ui::TREE_HEADER_BUTTON_GAP))
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(title),
            )
            .children(buttons)
            .child(self.hide_button(cx))
    }

    fn header_button(&self, command: Command, cx: &mut Context<Self>) -> Button {
        // Quiet like the title next to them; the pointer brings them up.
        let muted = cx.theme().muted_foreground;
        Button::new(SharedString::from(format!("tree-{}", command.id())))
            .ghost()
            .xsmall()
            .text_color(muted)
            .w(px(ui::TREE_HEADER_BUTTON_SIZE))
            .h(px(ui::TREE_HEADER_BUTTON_SIZE))
            .rounded(px(ui::ROW_RADIUS))
            .child(
                Icon::default()
                    .path(command.icon_path())
                    .w(px(ui::TREE_HEADER_ICON_SIZE))
                    .h(px(ui::TREE_HEADER_ICON_SIZE)),
            )
            .tooltip_with_action(
                command.title(Labels::default()),
                actions::action(command).as_ref(),
                None,
            )
            .on_click(cx.listener(move |this, _, window, cx| this.run(command, window, cx)))
    }

    /// Hides the tree, at the right end of its header. The tree comes back
    /// with Files in the rail or Ctrl+B. It is the shell's command, so it
    /// is dispatched, not run here.
    fn hide_button(&self, cx: &mut Context<Self>) -> Button {
        let command = Command::ToggleFileTree;
        let muted = cx.theme().muted_foreground;
        Button::new("tree-hide")
            .ghost()
            .xsmall()
            .text_color(muted)
            .w(px(ui::TREE_HEADER_BUTTON_SIZE))
            .h(px(ui::TREE_HEADER_BUTTON_SIZE))
            .rounded(px(ui::ROW_RADIUS))
            .child(
                Icon::default()
                    .path("icons/panel-left-close.svg")
                    .w(px(ui::TREE_HEADER_ICON_SIZE))
                    .h(px(ui::TREE_HEADER_ICON_SIZE)),
            )
            .tooltip_with_action("Hide File Tree", actions::action(command).as_ref(), None)
            .on_click(move |_, window, cx| window.dispatch_action(actions::action(command), cx))
    }

    fn render_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.workspace.is_none() {
            return if self.opening {
                self.render_note("Opening\u{2026}", cx)
            } else {
                self.render_empty(cx)
            };
        }
        let root = RelPath::root();
        if !self.model.is_loaded(&root) {
            let note = if self.model.has_failed(&root) {
                "This folder could not be listed. Refresh to try again."
            } else {
                "Loading\u{2026}"
            };
            return self.render_note(note, cx);
        }
        let count = self.model.rows().len();
        let list = uniform_list(
            "file-tree-rows",
            count,
            cx.processor(|this, range: Range<usize>, window, cx| {
                range
                    .map(|ix| this.render_row(ix, window, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .px(px(ui::SIDEBAR_PADDING))
        .pb(px(ui::SIDEBAR_PADDING))
        .track_scroll(&self.scroll);
        let empty = (count == 0).then(|| self.render_note("This folder is empty.", cx));
        div()
            .id("file-tree")
            .key_context(FILE_TREE_CONTEXT)
            .track_focus(&self.focus)
            .flex_1()
            .min_h_0()
            .relative()
            .on_action(cx.listener(Self::on_select_previous))
            .on_action(cx.listener(Self::on_select_next))
            .on_action(cx.listener(Self::on_step_right))
            .on_action(cx.listener(Self::on_step_left))
            .on_action(cx.listener(Self::on_activate))
            .on_action(cx.listener(Self::on_cancel_edit))
            // Rows stop their clicks, so this is a click below them.
            .on_click(cx.listener(|this, _, window, cx| this.click_blank(window, cx)))
            .children(empty)
            .child(list)
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }

    /// No folder open: a line and the button that opens one.
    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap(px(ui::TREE_EMPTY_GAP))
            .p(px(ui::TREE_EMPTY_PADDING))
            .child(
                Icon::default()
                    .path("icons/folder-open.svg")
                    .w(px(ui::TREE_EMPTY_ICON_SIZE))
                    .h(px(ui::TREE_EMPTY_ICON_SIZE))
                    .text_color(muted),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .text_center()
                    .child("No folder is open."),
            )
            .child(
                Button::new("tree-empty-open-folder")
                    .small()
                    .icon(Icon::default().path(Command::OpenFolder.icon_path()))
                    .label("Open Folder")
                    .tooltip_with_action(
                        Command::OpenFolder.title(Labels::default()),
                        actions::action(Command::OpenFolder).as_ref(),
                        None,
                    )
                    .on_click(
                        cx.listener(|this, _, window, cx| this.prompt_for_folder(window, cx)),
                    ),
            )
            .into_any_element()
    }

    /// A short muted line where the rows go.
    fn render_note(&self, text: &'static str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_none()
            .px(px(ui::SIDEBAR_HEADER_PADDING_X))
            .py(px(ui::SIDEBAR_PADDING))
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(text)
            .into_any_element()
    }

    fn render_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(Row { depth, kind }) = self.model.rows().get(ix).cloned() else {
            return Empty.into_any_element();
        };
        let indent = px(ui::TREE_ROW_INSET + ui::TREE_INDENT * depth as f32);
        let (entry, expanded) = match kind {
            RowKind::NewEntry { is_dir } => {
                return self.render_name_field(ix, indent, kind_icon(is_dir, false, false), cx);
            }
            RowKind::Entry { entry, expanded } => (entry, expanded),
        };
        let is_dir = entry.kind == EntryKind::Dir;
        let icon = kind_icon(is_dir, expanded, entry.kind == EntryKind::Symlink);
        if self.is_renaming(&entry.path) {
            return self.render_name_field(ix, indent, icon, cx);
        }

        let theme = cx.theme();
        let selected = self.model.selected_ix() == Some(ix);
        // Orange is for focus: a selected row is grey while the tree is not
        // focused.
        let selected_fill = if self.focus.contains_focused(window, cx) {
            theme.list_active
        } else {
            theme.secondary
        };
        let (hover_fill, muted) = (theme.list_hover, theme.muted_foreground);
        let dim = entry.is_ignored || entry.is_hidden;
        let (click_path, menu_path) = (entry.path.clone(), entry.path.clone());
        let row_path = entry.path.clone();
        let focus = self.focus.clone();
        let tree = cx.weak_entity();
        h_flex()
            .id(SharedString::from(format!("file-row:{}", entry.path)))
            .w_full()
            .h(px(ui::TREE_ROW_HEIGHT))
            .pl(indent)
            .pr(px(ui::TREE_ROW_PADDING_RIGHT))
            .gap(px(ui::TREE_ICON_GAP))
            .items_center()
            .rounded(px(ui::ROW_RADIUS))
            .text_size(px(ui::TREE_TEXT_SIZE))
            .map(|row| {
                if selected {
                    row.bg(selected_fill)
                } else {
                    row.hover(move |style| style.bg(hover_fill))
                }
            })
            .child(
                Icon::default()
                    .path(icon)
                    .w(px(ui::TREE_ICON_SIZE))
                    .h(px(ui::TREE_ICON_SIZE))
                    .flex_none()
                    .text_color(muted)
                    .when(dim, |icon| icon.opacity(ui::TREE_DIM_OPACITY)),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when(dim, |name| name.opacity(ui::TREE_DIM_OPACITY))
                    .child(entry.name.clone()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                cx.stop_propagation();
                this.click_row(click_path.clone(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, window, cx| {
                    this.select_for_menu(menu_path.clone(), window, cx);
                }),
            )
            .context_menu(move |menu, _, _| tree_menu(menu, &focus, &tree, &row_path))
            .into_any_element()
    }

    /// A row with a name field: a rename in place, or a new entry. Why the
    /// name cannot be used shows in a bubble under it.
    fn render_name_field(
        &self,
        ix: usize,
        indent: Pixels,
        icon: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(edit) = &self.edit else {
            return Empty.into_any_element();
        };
        let theme = cx.theme();
        let (danger, popover, muted) = (theme.danger, theme.popover, theme.muted_foreground);
        let error = edit.error.clone().map(|error| {
            deferred(
                div()
                    .absolute()
                    .top(px(ui::TREE_ROW_HEIGHT + ui::TREE_EDIT_ERROR_OFFSET))
                    // Under the field, past the icon.
                    .left(indent + px(ui::TREE_ICON_SIZE + ui::TREE_ICON_GAP))
                    .max_w(px(ui::TREE_EDIT_ERROR_MAX_WIDTH))
                    .px(px(ui::TREE_EDIT_ERROR_PADDING_X))
                    .py(px(ui::TREE_EDIT_ERROR_PADDING_Y))
                    .rounded(px(ui::ROW_RADIUS))
                    .border(px(ui::CARD_BORDER))
                    .border_color(danger)
                    .bg(popover)
                    .text_xs()
                    .text_color(danger)
                    .child(error),
            )
        });
        h_flex()
            .id(("file-name-field", ix))
            .relative()
            .w_full()
            .h(px(ui::TREE_ROW_HEIGHT))
            .pl(indent)
            .pr(px(ui::TREE_ROW_PADDING_RIGHT))
            .gap(px(ui::TREE_ICON_GAP))
            .items_center()
            .text_size(px(ui::TREE_TEXT_SIZE))
            .child(
                Icon::default()
                    .path(icon)
                    .w(px(ui::TREE_ICON_SIZE))
                    .h(px(ui::TREE_ICON_SIZE))
                    .flex_none()
                    .text_color(muted),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&edit.input)
                        .small()
                        .h(px(ui::TREE_EDIT_HEIGHT))
                        .disabled(edit.busy),
                ),
            )
            .children(error)
            // A click in the field must not reach the list below it (that
            // would clear the selection and close the field).
            .on_click(|_, _, cx| cx.stop_propagation())
            .into_any_element()
    }
}

/// The icon for an entry's kind.
fn kind_icon(is_dir: bool, expanded: bool, is_link: bool) -> &'static str {
    match (is_dir, expanded, is_link) {
        (true, true, _) => "icons/folder-open.svg",
        (true, false, _) => "icons/folder.svg",
        (false, _, true) => "icons/file-symlink.svg",
        (false, _, false) => "icons/file.svg",
    }
}

/// A row's context menu, from the registry. Each item acts on `path`, the
/// row that was right-clicked, whatever the selection has become since
/// (the disk can change while the menu is open). The items still carry
/// their actions, with the tree's focus, so F2 and Delete show as their
/// keys.
fn tree_menu(menu: PopupMenu, focus: &FocusHandle, tree: &WeakEntity<FileTree>, path: &RelPath) -> PopupMenu {
    let labels = Labels::default();
    commands::file_tree_menu().into_iter().fold(
        menu.action_context(focus.clone()),
        |menu, entry| match entry {
            MenuEntry::Separator => menu.separator(),
            MenuEntry::Command(command) => {
                let (tree, path) = (tree.clone(), path.clone());
                menu.item(
                    PopupMenuItem::new(command.title(labels))
                        .icon(Icon::default().path(command.icon_path()))
                        .action(actions::action(command))
                        .on_click(move |_, window, cx| {
                            let (tree, path) = (tree.clone(), path.clone());
                            // Once the menu has closed and handed the focus
                            // back: a rename then takes it for its field.
                            window.defer(cx, move |window, cx| {
                                let _ = tree.update(cx, |tree, cx| tree.run_on(command, path, window, cx));
                            });
                        }),
                )
            }
            // The tree's menu has none.
            MenuEntry::Submenu(..) => menu,
        },
    )
}
