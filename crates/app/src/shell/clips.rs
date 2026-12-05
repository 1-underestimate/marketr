//! Clips panes: every clip in the open folder's `clips/`, newest first or
//! by engagement score, with a search and a filter by label. A click opens
//! the clip's note; Ctrl+Click and Shift+Click select several; a row's
//! buttons open the page or copy its link; its menu (right click) does
//! everything else (`clip_actions`), on every clip selected.
//!
//! The list is one for the folder (`ClipShelf`), read off the UI thread by
//! `clip_io::scan_clips` and read again whenever the file tree sees the
//! disk change, so a clip saved, renamed or trashed shows at once. Each
//! pane has its own search over it (`ClipsView`). Only the rows in view
//! are built.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use chrono::NaiveDate;
use app_core::{RelPath, Workspace};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::actions;
use super::file_tree::{FileTree, FileTreeEvent};
use super::overlays;
use crate::clip_actions::{self, Check, ClipAction, ClipSelection};
use crate::clip_io::{self, ClipScan};
use crate::clip_list::{self, ClipOrder, ClipRow};
use crate::commands::{Command, Labels};
use crate::panes::PaneKind;
use crate::tree_model;
use crate::ui;

/// What the empty states say.
const NO_FOLDER: &str = "Open a folder to see the pages you clipped into it.";
const NO_CLIPS: &str = "Clip a page from the Browser or an SNS column with the Clip button.";

/// The clips of the open folder, for every Clips pane. Read only while a
/// Clips pane exists; a change meanwhile is read when one opens.
pub(super) struct ClipShelf {
    folder: Option<String>,
    /// What the last read found, handed to the next so unchanged files are
    /// not read again.
    scan: Arc<ClipScan>,
    rows: Arc<Vec<Arc<ClipRow>>>,
    /// The folder has been read once (or there is none).
    loaded: bool,
    /// Why `clips/` could not be read.
    error: Option<String>,
    /// A Clips pane exists.
    wanted: bool,
    /// The disk changed while no pane wanted the list.
    stale: bool,
    /// The disk changed during a read: read again after it.
    again: bool,
    reading: Option<Task<()>>,
    _tree: Subscription,
}

impl ClipShelf {
    fn new(tree: &Entity<FileTree>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(tree, |shelf, tree, event: &FileTreeEvent, cx| match event {
            FileTreeEvent::FolderChanged => {
                let folder = tree.read(cx).folder().map(str::to_string);
                shelf.set_folder(folder, cx);
            }
            FileTreeEvent::DiskChanged | FileTreeEvent::Renamed { .. } | FileTreeEvent::Trashed(_) => {
                shelf.refresh(cx);
            }
            FileTreeEvent::OpenFile(_) | FileTreeEvent::Trashing(_) => {}
        });
        Self {
            folder: tree.read(cx).folder().map(str::to_string),
            scan: Arc::default(),
            rows: Arc::default(),
            loaded: false,
            error: None,
            wanted: false,
            stale: false,
            again: false,
            reading: None,
            _tree: subscription,
        }
    }

    fn set_folder(&mut self, folder: Option<String>, cx: &mut Context<Self>) {
        if self.folder == folder {
            return;
        }
        self.folder = folder;
        self.scan = Arc::default();
        self.rows = Arc::default();
        self.loaded = false;
        self.error = None;
        cx.notify();
        self.refresh(cx);
    }

    /// Opens with the first Clips pane, and stops reading with the last.
    fn set_wanted(&mut self, wanted: bool, cx: &mut Context<Self>) {
        if self.wanted == wanted {
            return;
        }
        self.wanted = wanted;
        if wanted && (self.stale || !self.loaded) {
            self.refresh(cx);
        }
    }

    /// Reads `clips/` again, off the UI thread. A read already running is
    /// followed by another.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.wanted {
            self.stale = true;
            return;
        }
        self.stale = false;
        let Some(folder) = self.folder.clone() else {
            self.loaded = true;
            cx.notify();
            return;
        };
        if self.reading.is_some() {
            self.again = true;
            return;
        }
        let previous = self.scan.clone();
        let root = PathBuf::from(&folder);
        let task = cx.background_spawn(async move { clip_io::scan_clips(&root, &previous) });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let read = task.await;
            let _ = this.update(cx, |shelf, cx| {
                shelf.reading = None;
                // Another folder opened meanwhile: not its clips.
                if shelf.folder.as_deref() == Some(folder.as_str()) {
                    match read {
                        Ok(scan) => {
                            shelf.rows = Arc::new(scan.rows());
                            shelf.scan = Arc::new(scan);
                            shelf.error = None;
                        }
                        Err(reason) => {
                            shelf.rows = Arc::default();
                            shelf.scan = Arc::default();
                            shelf.error = Some(reason);
                        }
                    }
                    shelf.loaded = true;
                    cx.notify();
                }
                if std::mem::take(&mut shelf.again) {
                    shelf.refresh(cx);
                }
            });
        }));
    }
}

/// What a Clips pane asks of the shell.
pub(super) enum ClipsEvent {
    /// Open the clip's note (its path in the folder).
    OpenNote(String),
    /// Open the clipped page in a Browser pane.
    OpenPage(String),
    /// The note as Markdown source, the cursor at `line` (from 0).
    Edit { path: String, line: usize },
    /// Select the note in the file tree.
    ShowInFileTree(String),
    /// Cards of these notes on the board open in this section.
    PutOnBoard(Vec<String>),
    /// A line for the status bar (what was copied, deleted, labelled).
    Status(String),
    /// The pane was used: palette commands act on its selection.
    Used,
}

/// The title field of a clip being renamed.
struct Renaming {
    path: String,
    input: Entity<InputState>,
    /// Why the name typed cannot be used.
    error: Option<String>,
    busy: bool,
    _subscription: Subscription,
}

/// One Clips pane: its search over the folder's clips, its order, the
/// labels it is filtered by and the clips selected in it.
pub(super) struct ClipsView {
    shelf: Entity<ClipShelf>,
    search: Entity<InputState>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    query: String,
    order: ClipOrder,
    /// The labels the list is filtered by (all of them).
    labels: Vec<String>,
    selection: ClipSelection,
    renaming: Option<Renaming>,
    /// A board is open in this section (Put on Board can act).
    board_here: bool,
    /// The rows the search keeps, in the order chosen.
    shown: Arc<Vec<Arc<ClipRow>>>,
    /// The user's day, for naming the days rows were clipped.
    today: NaiveDate,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ClipsEvent> for ClipsView {}

impl ClipsView {
    fn new(shelf: Entity<ClipShelf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search clips"));
        let subscriptions = vec![
            cx.observe(&shelf, |view, _, cx| view.filter(cx)),
            cx.subscribe(&search, |view, search, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    view.query = search.read(cx).value().to_string();
                    view.filter(cx);
                }
            }),
        ];
        let mut view = Self {
            shelf,
            search,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            query: String::new(),
            order: ClipOrder::default(),
            labels: Vec::new(),
            selection: ClipSelection::default(),
            renaming: None,
            board_here: false,
            shown: Arc::default(),
            today: chrono::Local::now().date_naive(),
            _subscriptions: subscriptions,
        };
        view.filter(cx);
        view
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let rows = self.shelf.read(cx).rows.clone();
        // A label no clip has any more filters nothing.
        let in_use = clip_list::labels_in_use(&rows);
        self.labels.retain(|label| in_use.iter().any(|(known, _)| known.eq_ignore_ascii_case(label)));
        let kept = clip_list::filter_by(&rows, &self.query, &self.labels);
        self.shown = Arc::new(clip_list::ordered(kept, self.order));
        let paths = self.shown_paths();
        self.selection.keep(&paths);
        cx.notify();
    }

    fn shown_paths(&self) -> Vec<String> {
        self.shown.iter().map(|row| row.path.clone()).collect()
    }

    /// The selected rows, in the order shown.
    fn selected_rows(&self) -> Vec<Arc<ClipRow>> {
        self.shown.iter().filter(|row| self.selection.contains(&row.path)).cloned().collect()
    }

    fn set_order(&mut self, order: ClipOrder, cx: &mut Context<Self>) {
        self.order = order;
        self.filter(cx);
    }

    fn toggle_label(&mut self, label: String, cx: &mut Context<Self>) {
        match self.labels.iter().position(|known| known.eq_ignore_ascii_case(&label)) {
            Some(at) => {
                self.labels.remove(at);
            }
            None => self.labels.push(label),
        }
        self.filter(cx);
    }

    /// A click on a row: alone it opens the note; with Ctrl it adds or
    /// takes the row from the selection, with Shift it selects the rows
    /// from the last one chosen.
    fn click_row(&mut self, path: String, event: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        cx.emit(ClipsEvent::Used);
        let modifiers = event.modifiers();
        let (toggle, range) = (modifiers.control || modifiers.platform, modifiers.shift);
        let paths = self.shown_paths();
        self.selection.click(&path, &paths, toggle, range);
        if !toggle && !range {
            cx.emit(ClipsEvent::OpenNote(path));
        }
        cx.notify();
    }

    /// A right click: the row joins nothing; it is selected alone unless it
    /// is one of the rows already selected.
    fn select_for_menu(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        cx.emit(ClipsEvent::Used);
        if !self.selection.contains(path) {
            self.selection.only(path);
        }
        cx.notify();
    }

    /// Does `action` to the selected clips.
    pub(super) fn run(&mut self, action: ClipAction, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.selected_rows();
        if let Some(why) = action.unavailable(rows.len(), self.board_here) {
            cx.emit(ClipsEvent::Status(why.to_string()));
            return;
        }
        let first = rows[0].clone();
        match action {
            ClipAction::OpenNote => cx.emit(ClipsEvent::OpenNote(first.path.clone())),
            ClipAction::OpenPage => cx.emit(ClipsEvent::OpenPage(first.url.clone())),
            ClipAction::Edit => cx.emit(ClipsEvent::Edit { path: first.path.clone(), line: first.edit_line }),
            ClipAction::CopyLink | ClipAction::CopyAddress | ClipAction::CopyText => {
                let (parts, what, blank): (Vec<String>, &str, bool) = match action {
                    ClipAction::CopyLink => (rows.iter().map(|r| r.link.clone()).collect(), "link as Markdown", false),
                    ClipAction::CopyAddress => (rows.iter().map(|r| r.url.clone()).collect(), "address", false),
                    _ => (rows.iter().map(|r| r.text.clone()).filter(|t| !t.is_empty()).collect(), "text", true),
                };
                if parts.is_empty() {
                    cx.emit(ClipsEvent::Status("The clip holds no text to copy.".to_string()));
                    return;
                }
                cx.write_to_clipboard(ClipboardItem::new_string(clip_actions::joined(&parts, blank)));
                cx.emit(ClipsEvent::Status(clip_actions::copied_message(what, parts.len())));
            }
            ClipAction::PutOnBoard => cx.emit(ClipsEvent::PutOnBoard(rows.iter().map(|r| r.path.clone()).collect())),
            ClipAction::ShowInFileTree => cx.emit(ClipsEvent::ShowInFileTree(first.path.clone())),
            ClipAction::Rename => self.begin_rename(&first.path, window, cx),
            ClipAction::Labels => self.open_labels(rows, window, cx),
            ClipAction::Delete => self.ask_delete(rows, window, cx),
        }
    }

    // --- Rename ---------------------------------------------------------

    fn begin_rename(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.rsplit('/').next().unwrap_or(path);
        let stem = name.strip_suffix(".md").unwrap_or(name).to_string();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(stem.clone()));
        input.update(cx, |input, cx| {
            input.set_selected_range(0..stem.len(), cx);
            input.focus(window, cx);
        });
        let subscription = cx.subscribe_in(&input, window, |view, input, event: &InputEvent, window, cx| match event {
            InputEvent::Change => {
                let name = format!("{}.md", input.read(cx).value());
                if let Some(renaming) = view.renaming.as_mut() {
                    renaming.error = tree_model::name_problem(&name);
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } => view.confirm_rename(window, cx),
            InputEvent::Blur => {
                // Leaving the field without Enter keeps the old name.
                if view.renaming.as_ref().is_some_and(|r| !r.busy) {
                    view.end_rename(window, cx);
                }
            }
            InputEvent::Focus => {}
        });
        self.renaming = Some(Renaming {
            path: path.to_string(),
            input,
            error: None,
            busy: false,
            _subscription: subscription,
        });
        if let Some(ix) = self.shown.iter().position(|row| row.path == path) {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn end_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn confirm_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.shelf.read(cx).folder.clone() else {
            return;
        };
        let Some(renaming) = self.renaming.as_mut() else {
            return;
        };
        if renaming.busy {
            return;
        }
        let name = format!("{}.md", renaming.input.read(cx).value().trim());
        if let Some(problem) = tree_model::name_problem(&name) {
            renaming.error = Some(problem);
            cx.notify();
            return;
        }
        let from = renaming.path.clone();
        if from.rsplit('/').next() == Some(name.as_str()) {
            return self.end_rename(window, cx);
        }
        renaming.busy = true;
        let task = cx.background_spawn({
            let from = from.clone();
            async move {
                let folder = Workspace::open(&folder).map_err(|e| tree_model::error_text(&e))?;
                folder.rename(&from, &name).map(|to| to.as_str().to_string()).map_err(|e| tree_model::error_text(&e))
            }
        });
        cx.spawn_in(window, async move |view, cx| {
            let result = task.await;
            let _ = view.update_in(cx, |view, window, cx| match result {
                Ok(to) => {
                    view.selection.renamed(&from, &to);
                    view.end_rename(window, cx);
                    view.shelf.update(cx, |shelf, cx| shelf.refresh(cx));
                    cx.emit(ClipsEvent::Status(format!("Renamed the clip to {to}.")));
                }
                Err(reason) => {
                    if let Some(renaming) = view.renaming.as_mut() {
                        renaming.busy = false;
                        renaming.error = Some(reason);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    // --- Delete ---------------------------------------------------------

    fn ask_delete(&mut self, rows: Vec<Arc<ClipRow>>, window: &mut Window, cx: &mut Context<Self>) {
        let names: Vec<String> = rows.iter().map(|r| r.path.rsplit('/').next().unwrap_or(&r.path).to_string()).collect();
        let paths: Vec<String> = rows.iter().map(|r| r.path.clone()).collect();
        let (title, text, ok) = clip_actions::delete_question(&names);
        let view = cx.entity().downgrade();
        overlays::confirm(
            title,
            text,
            ok,
            move |_, cx| {
                let _ = view.update(cx, |view, cx| view.trash(paths.clone(), cx));
            },
            window,
            cx,
        );
    }

    fn trash(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let Some(folder) = self.shelf.read(cx).folder.clone() else {
            return;
        };
        let count = paths.len();
        let task = cx.background_spawn(async move {
            let folder = Workspace::open(&folder).map_err(|e| tree_model::error_text(&e))?;
            folder.trash(paths).map_err(|e| tree_model::error_text(&e))
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |view, cx| {
                let line = match result {
                    Ok(_) if count == 1 => format!("Moved the clip to the {}.", tree_model::trash_place()),
                    Ok(_) => format!("Moved {count} clips to the {}.", tree_model::trash_place()),
                    Err(reason) => format!("The clips could not be deleted: {reason}"),
                };
                view.selection.clear();
                view.shelf.update(cx, |shelf, cx| shelf.refresh(cx));
                cx.emit(ClipsEvent::Status(line));
            });
        })
        .detach();
    }

    // --- Labels ---------------------------------------------------------

    fn open_labels(&mut self, rows: Vec<Arc<ClipRow>>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.shelf.read(cx).folder.clone() else {
            return;
        };
        let all = self.shelf.read(cx).rows.clone();
        let in_use: Vec<String> = clip_list::labels_in_use(&all).into_iter().map(|(label, _)| label).collect();
        let selected: Vec<Vec<String>> = rows.iter().map(|r| r.tags.clone()).collect();
        let checks = clip_actions::label_checks(&in_use, &selected);
        let paths: Vec<String> = rows.iter().map(|r| r.path.clone()).collect();
        let view = cx.entity().downgrade();
        let form = cx.new(|cx| LabelsForm::new(folder, paths, checks, view, window, cx));
        let title = if rows.len() == 1 { "Labels".to_string() } else { format!("Labels of {} clips", rows.len()) };
        overlays::open_form(title, ui::CLIPS_LABELS_WIDTH, form.clone().into(), window, cx);
        form.update(cx, |form, cx| form.input.update(cx, |input, cx| input.focus(window, cx)));
    }

    /// The Labels dialog wrote what it could: the list reads it again.
    fn labels_written(&mut self, line: String, cx: &mut Context<Self>) {
        self.shelf.update(cx, |shelf, cx| shelf.refresh(cx));
        cx.emit(ClipsEvent::Status(line));
    }

    // --- Keys -----------------------------------------------------------

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if self.renaming.is_some() {
            if key == "escape" {
                cx.stop_propagation();
                self.end_rename(window, cx);
            }
            return;
        }
        let plain = !mods.modified();
        let action = match key {
            "enter" if plain => Some(ClipAction::OpenNote),
            "f2" if plain => Some(ClipAction::Rename),
            "delete" if plain => Some(ClipAction::Delete),
            _ => None,
        };
        if let Some(action) = action {
            cx.stop_propagation();
            return self.run(action, window, cx);
        }
        match key {
            "up" | "down" if plain => {
                cx.stop_propagation();
                let paths = self.shown_paths();
                self.selection.step(&paths, key == "down");
                if let Some(ix) = self.selection.single().and_then(|p| paths.iter().position(|q| q == p)) {
                    self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
                }
                cx.notify();
            }
            // The menu key and Shift+F10: what can be done, in the palette.
            "menu" | "contextmenu" => {
                cx.stop_propagation();
                window.dispatch_action(actions::action(Command::CommandPalette), cx);
            }
            "f10" if mods.shift && !mods.control && !mods.alt => {
                cx.stop_propagation();
                window.dispatch_action(actions::action(Command::CommandPalette), cx);
            }
            _ => {}
        }
    }

    // --- Drawing --------------------------------------------------------

    fn render_row(&self, ix: usize, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.shown.get(ix).cloned() else {
            return div().h(px(ui::CLIPS_ROW_HEIGHT)).into_any_element();
        };
        let theme = cx.theme();
        let (muted, hover, rule, border, danger) =
            (theme.muted_foreground, theme.list_hover, theme.border, theme.border, theme.danger);
        // Orange is for focus: selected rows are grey while the list is not
        // focused.
        let selected_fill = if self.focus.contains_focused(window, cx) { theme.list_active } else { theme.secondary };
        let selected = self.selection.contains(&row.path);
        let mut meta = format!("{} \u{b7} {}", row.host, clip_list::day_label(&row.date, self.today));
        if let Some(score) = row.score {
            meta.push_str(&format!(" \u{b7} score {score}"));
        }
        let button = |name: &str, icon: &'static str, tip: &'static str| {
            Button::new(SharedString::from(format!("clip-{name}:{}", row.path)))
                .ghost()
                .xsmall()
                .text_color(muted)
                .rounded(px(ui::ROW_RADIUS))
                .icon(Icon::default().path(icon))
                .tooltip(tip)
        };
        // A row's buttons keep their click: the row under them would open
        // the note as well.
        let open_page = {
            let url = row.url.clone();
            button("page", "icons/external-link.svg", "Open the page in the browser").on_click(cx.listener(
                move |_, _, _, cx| {
                    cx.stop_propagation();
                    cx.emit(ClipsEvent::OpenPage(url.clone()));
                },
            ))
        };
        let copy_link = {
            let link = row.link.clone();
            button("link", "icons/link.svg", "Copy the link as Markdown").on_click(cx.listener(
                move |_, _, _, cx| {
                    cx.stop_propagation();
                    cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                    cx.emit(ClipsEvent::Status("Copied the link as Markdown.".to_string()));
                },
            ))
        };
        let title: AnyElement = match self.renaming.as_ref().filter(|r| r.path == row.path) {
            Some(renaming) => v_flex()
                .flex_1()
                .min_w_0()
                .child(Input::new(&renaming.input).xsmall())
                .when_some(renaming.error.clone(), |field, error| {
                    field.child(div().text_xs().text_color(danger).overflow_hidden().whitespace_nowrap().text_ellipsis().child(error))
                })
                .into_any_element(),
            None => div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(row.title.clone())
                .into_any_element(),
        };
        let chips = row.tags.iter().take(ui::CLIPS_ROW_MAX_CHIPS).map(|tag| chip(tag.clone(), border, muted));
        let more = row.tags.len().saturating_sub(ui::CLIPS_ROW_MAX_CHIPS);
        let (click_path, menu_path) = (row.path.clone(), row.path.clone());
        let view = cx.entity().downgrade();
        let menu_state = (self.selection.len().max(1), self.board_here);
        div()
            .id(SharedString::from(format!("clip-row:{}", row.path)))
            .h(px(ui::CLIPS_ROW_HEIGHT))
            .w_full()
            .px(px(ui::CLIPS_ROW_PADDING_X))
            .py(px(ui::CLIPS_ROW_PADDING_Y))
            .rounded(px(ui::ROW_RADIUS))
            .cursor_pointer()
            .map(|el| if selected { el.bg(selected_fill) } else { el.hover(move |style| style.bg(hover)) })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.click_row(click_path.clone(), event, window, cx)
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, window, cx| this.select_for_menu(&menu_path, window, cx)),
            )
            .context_menu(move |menu, _, _| clip_menu(menu, view.clone(), menu_state))
            .child(
                v_flex()
                    .size_full()
                    .gap(px(ui::CLIPS_ROW_LINE_GAP))
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(ui::CLIPS_BUTTON_GAP))
                            .items_center()
                            .child(title)
                            .child(open_page)
                            .child(copy_link),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .gap(px(ui::CLIPS_CHIP_GAP))
                            .items_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .flex_shrink(1.)
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(meta),
                            )
                            .children(chips)
                            .when(more > 0, |line| line.child(div().text_xs().text_color(muted).child(format!("+{more}")))),
                    )
                    .when(!row.excerpt.is_empty(), |lines| {
                        lines.child(
                            div()
                                .border_l(px(ui::CLIPS_QUOTE_RULE))
                                .border_color(rule)
                                .pl(px(ui::CLIPS_QUOTE_INSET))
                                .text_xs()
                                .text_color(muted)
                                .line_clamp(2)
                                .child(row.excerpt.clone()),
                        )
                    }),
            )
            .into_any_element()
    }

    /// A state with nothing to list: an icon, a heading, what to do, and a
    /// button when there is one to press.
    fn render_empty(
        &self,
        icon: &'static str,
        heading: &'static str,
        line: SharedString,
        button: Option<Button>,
        cx: &App,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(ui::CLIPS_EMPTY_GAP))
            .p(px(ui::CLIPS_PADDING))
            .child(
                Icon::default()
                    .path(icon)
                    .w(px(ui::CLIPS_EMPTY_ICON_SIZE))
                    .h(px(ui::CLIPS_EMPTY_ICON_SIZE))
                    .text_color(muted),
            )
            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(heading))
            .child(
                div()
                    .max_w(px(ui::CLIPS_EMPTY_MAX_WIDTH))
                    .text_sm()
                    .text_color(muted)
                    .text_center()
                    .child(line),
            )
            .children(button)
            .into_any_element()
    }

    fn render_list(&self, all: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let (accent, accent_text) = (theme.accent, theme.accent_foreground);
        let shown = self.shown.len();
        // The number stands apart from the word (design.md, section 9).
        let count = if shown == all {
            format!("Clips: {all}")
        } else {
            format!("{shown} of {all}")
        };
        let order = self.order;
        let sort = Button::new("clips-order")
            .ghost()
            .xsmall()
            .text_color(muted)
            .icon(Icon::default().path("icons/arrow-down-wide-narrow.svg"))
            .label(order.label())
            .tooltip(match order {
                ClipOrder::Newest => "Newest first. Click to sort by engagement score",
                ClipOrder::Score => "Highest engagement score first. Click to sort by newest",
            })
            .on_click(cx.listener(move |view, _, _, cx| view.set_order(order.other(), cx)));
        let header = h_flex()
            .flex_none()
            .w_full()
            .gap(px(ui::CLIPS_HEADER_GAP))
            .items_center()
            .px(px(ui::CLIPS_PADDING))
            .pt(px(ui::CLIPS_PADDING))
            .pb(px(ui::CLIPS_HEADER_GAP))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.search)
                        .small()
                        .cleanable(true)
                        .prefix(Icon::default().path("icons/search.svg").small().text_color(muted)),
                ),
            )
            .child(sort)
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(muted)
                    .whitespace_nowrap()
                    .child(count),
            );
        // The labels in use: a click filters by one, again clears it.
        let in_use = clip_list::labels_in_use(&self.shelf.read(cx).rows);
        let filters = (!in_use.is_empty()).then(|| {
            h_flex()
                .flex_none()
                .w_full()
                .flex_wrap()
                .gap(px(ui::CLIPS_CHIP_GAP))
                .px(px(ui::CLIPS_PADDING))
                .pb(px(ui::CLIPS_HEADER_GAP))
                .children(in_use.into_iter().map(|(label, n)| {
                    let on = self.labels.iter().any(|known| known.eq_ignore_ascii_case(&label));
                    let name = label.clone();
                    div()
                        .id(SharedString::from(format!("clips-label:{label}")))
                        .px(px(ui::CLIPS_CHIP_PADDING_X))
                        .rounded(px(ui::CLIPS_CHIP_RADIUS))
                        .border_1()
                        .border_color(border)
                        .text_xs()
                        .cursor_pointer()
                        .map(|chip| if on { chip.bg(accent).text_color(accent_text) } else { chip.text_color(muted) })
                        .child(format!("{label} {n}"))
                        .on_click(cx.listener(move |view, _, _, cx| view.toggle_label(name.clone(), cx)))
                }))
        });
        let body = if shown == 0 {
            let why = if self.labels.is_empty() {
                format!("No clip matches \u{201c}{}\u{201d}.", self.query.trim())
            } else {
                "No clip has every label chosen.".to_string()
            };
            div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .p(px(ui::CLIPS_PADDING))
                .text_sm()
                .text_color(muted)
                .child(why)
                .into_any_element()
        } else {
            div()
                .id("clips-list")
                .key_context(CLIPS_CONTEXT)
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::on_key_down))
                .flex_1()
                .w_full()
                .min_h_0()
                .child(
                    uniform_list(
                        "clips-rows",
                        shown,
                        cx.processor(|this, range: Range<usize>, window, cx| {
                            range.map(|ix| this.render_row(ix, window, cx)).collect::<Vec<_>>()
                        }),
                    )
                    .size_full()
                    .px(px(ui::CLIPS_PADDING - ui::CLIPS_ROW_PADDING_X / 2.))
                    .pb(px(ui::CLIPS_PADDING))
                    .track_scroll(&self.scroll),
                )
                .into_any_element()
        };
        v_flex().size_full().child(header).children(filters).child(body).into_any_element()
    }
}

/// The key context of the list, where Enter, F2, Delete and the arrows act
/// on its rows.
const CLIPS_CONTEXT: &str = "Clips";

/// A label on a row: small and quiet.
fn chip(label: String, border: Hsla, text: Hsla) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(ui::CLIPS_CHIP_PADDING_X))
        .rounded(px(ui::CLIPS_CHIP_RADIUS))
        .border_1()
        .border_color(border)
        .text_xs()
        .text_color(text)
        .whitespace_nowrap()
        .child(label)
}

/// A row's menu: every action of the Clips view, acting on the selected
/// clips (`state`: how many, and whether a board is open in this section).
/// One that can not act now is shown, greyed; Put on Board says why.
fn clip_menu(menu: PopupMenu, view: WeakEntity<ClipsView>, state: (usize, bool)) -> PopupMenu {
    let (selected, board) = state;
    clip_actions::CLIP_MENU.into_iter().fold(menu, |menu, entry| match entry {
        None => menu.separator(),
        Some(action) => {
            let why = action.unavailable(selected, board);
            let mut title = action.title().to_string();
            if action == ClipAction::PutOnBoard && why.is_some() && selected > 0 {
                title = "Put on Board (open a board in this section first)".to_string();
            }
            if let Some(key) = action.key_hint() {
                title = format!("{title}\t{key}");
            }
            let view = view.clone();
            menu.item(
                PopupMenuItem::new(title)
                    .icon(Icon::default().path(action.icon()))
                    .disabled(why.is_some())
                    .on_click(move |_, window, cx| {
                        let _ = view.update(cx, |view, cx| view.run(action, window, cx));
                    }),
            )
        }
    })
}

/// The Labels dialog: every label in use in the folder's clips, with a box
/// that says whether the selected clips have it, and a field for a new
/// one. Enter (or Apply) writes the labels to the clips' notes.
struct LabelsForm {
    folder: String,
    paths: Vec<String>,
    checks: Vec<(String, Check)>,
    input: Entity<InputState>,
    /// Why the label typed can not be one, or why writing failed.
    problem: Option<String>,
    busy: bool,
    view: WeakEntity<ClipsView>,
    _subscription: Subscription,
}

impl LabelsForm {
    fn new(
        folder: String,
        paths: Vec<String>,
        checks: Vec<(String, Check)>,
        view: WeakEntity<ClipsView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("New label, then Enter"));
        let subscription = cx.subscribe_in(&input, window, |form, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => form.apply(window, cx),
            InputEvent::Change => {
                form.problem = None;
                cx.notify();
            }
            _ => {}
        });
        Self { folder, paths, checks, input, problem: None, busy: false, view, _subscription: subscription }
    }

    fn toggle(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some((_, check)) = self.checks.get_mut(at) {
            *check = check.next();
            cx.notify();
        }
    }

    /// Takes the label typed (checked), then writes the labels to every
    /// clip, off the UI thread.
    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let typed = self.input.read(cx).value().to_string();
        if !typed.trim().is_empty() {
            match app_core::clean_label(&typed) {
                Ok(label) => {
                    match self.checks.iter_mut().find(|(known, _)| known.eq_ignore_ascii_case(&label)) {
                        Some((_, check)) => *check = Check::All,
                        None => self.checks.push((label, Check::All)),
                    }
                    self.input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                Err(problem) => {
                    self.problem = Some(problem.to_string());
                    cx.notify();
                    return;
                }
            }
        }
        self.busy = true;
        cx.notify();
        let (folder, paths, checks) = (self.folder.clone(), self.paths.clone(), self.checks.clone());
        let task = cx.background_spawn(async move {
            let folder = Workspace::open(&folder).map_err(|e| tree_model::error_text(&e))?;
            let mut failed: Vec<String> = Vec::new();
            for path in &paths {
                let done = RelPath::new(path)
                    .and_then(|rel| folder.set_clip_tags(&rel, |now| clip_actions::apply_checks(now, &checks)));
                if let Err(error) = done {
                    failed.push(tree_model::error_text(&error));
                }
            }
            Ok::<_, String>((paths.len(), failed))
        });
        cx.spawn_in(window, async move |form, cx| {
            let result = task.await;
            let _ = form.update_in(cx, |form, window, cx| {
                let line = match result {
                    Ok((n, failed)) if failed.is_empty() => {
                        if n == 1 { "Set the clip's labels.".to_string() } else { format!("Set the labels of {n} clips.") }
                    }
                    Ok((n, failed)) => format!(
                        "Set the labels of {} of {n} clips. Not changed: {}",
                        n - failed.len(),
                        failed.first().cloned().unwrap_or_default()
                    ),
                    Err(reason) => format!("The labels could not be set: {reason}"),
                };
                let _ = form.view.update(cx, |view, cx| view.labels_written(line, cx));
                overlays::close_form(window, cx);
            });
        })
        .detach();
    }
}

impl Render for LabelsForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, hover, danger) = (theme.muted_foreground, theme.list_hover, theme.danger);
        let rows = self.checks.iter().enumerate().map(|(at, (label, check))| {
            let icon = match check {
                Check::All => ui::CLIPS_CHECK_ALL,
                Check::Some => ui::CLIPS_CHECK_SOME,
                Check::None => ui::CLIPS_CHECK_NONE,
            };
            h_flex()
                .id(SharedString::from(format!("clips-label-check:{label}")))
                .h(px(ui::CLIPS_LABELS_ROW_HEIGHT))
                .px(px(ui::CLIPS_ROW_PADDING_X))
                .gap(px(ui::CLIPS_HEADER_GAP))
                .items_center()
                .rounded(px(ui::ROW_RADIUS))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .child(Icon::default().path(icon).w(px(ui::CLIPS_LABELS_CHECK_SIZE)).h(px(ui::CLIPS_LABELS_CHECK_SIZE)))
                .child(div().text_sm().child(label.clone()))
                .on_click(cx.listener(move |form, _, _, cx| form.toggle(at, cx)))
        });
        let list = if self.checks.is_empty() {
            div().text_sm().text_color(muted).child("No labels yet. Type one below.").into_any_element()
        } else {
            div()
                .id("clips-labels-list")
                .max_h(px(ui::CLIPS_LABELS_LIST_HEIGHT))
                .overflow_y_scroll()
                .child(v_flex().children(rows))
                .into_any_element()
        };
        v_flex()
            .gap(px(ui::CLIPS_HEADER_GAP))
            .child(list)
            .child(Input::new(&self.input).small())
            .when_some(self.problem.clone(), |form, problem| form.child(div().text_xs().text_color(danger).child(problem)))
            .child(
                h_flex()
                    .justify_end()
                    .gap(px(ui::CLIPS_HEADER_GAP))
                    .child(
                        Button::new("clips-labels-cancel")
                            .small()
                            .ghost()
                            .label("Cancel")
                            .on_click(|_, window, cx| overlays::close_form(window, cx)),
                    )
                    .child(
                        Button::new("clips-labels-apply")
                            .small()
                            .primary()
                            .label("Apply")
                            .disabled(self.busy)
                            .on_click(cx.listener(|form, _, window, cx| form.apply(window, cx))),
                    ),
            )
    }
}

impl Render for ClipsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.today = chrono::Local::now().date_naive();
        let shelf = self.shelf.read(cx);
        let (has_folder, error, loaded, all) = (
            shelf.folder.is_some(),
            shelf.error.clone(),
            shelf.loaded,
            shelf.rows.len(),
        );
        let muted = cx.theme().muted_foreground;
        let body = if !has_folder {
            let open = Button::new("clips-open-folder")
                .small()
                .icon(Icon::default().path(Command::OpenFolder.icon_path()))
                .label("Open Folder")
                .tooltip_with_action(
                    Command::OpenFolder.title(Labels::default()),
                    actions::action(Command::OpenFolder).as_ref(),
                    None,
                )
                .on_click(|_, window, cx| window.dispatch_action(actions::action(Command::OpenFolder), cx));
            self.render_empty("icons/folder-open.svg", "No folder is open", NO_FOLDER.into(), Some(open), cx)
        } else if let Some(reason) = error {
            let line = format!("The clips folder could not be read. {reason}");
            self.render_empty("icons/triangle-alert.svg", "Could not read the clips", line.into(), None, cx)
        } else if !loaded {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(muted)
                .child("Reading the clips\u{2026}")
                .into_any_element()
        } else if all == 0 {
            self.render_empty(PaneKind::Clips.icon_path(), "No clips yet", NO_CLIPS.into(), None, cx)
        } else {
            self.render_list(all, cx)
        };
        div().size_full().child(body)
    }
}

/// The Clips panes that have been shown, by (section id, pane id), and the
/// list they share.
pub(super) struct Clips {
    shelf: Entity<ClipShelf>,
    panes: HashMap<(u32, u32), ClipsPane>,
    /// The pane last used: the palette's Clips commands act on its
    /// selection when no Clips pane is focused.
    last: Option<(u32, u32)>,
}

struct ClipsPane {
    view: Entity<ClipsView>,
    _events: Subscription,
}

impl Clips {
    pub(super) fn new(tree: &Entity<FileTree>, cx: &mut App) -> Self {
        Self {
            shelf: cx.new(|cx| ClipShelf::new(tree, cx)),
            panes: HashMap::new(),
            last: None,
        }
    }
}

impl Shell {
    /// Keeps a view in every Clips pane: one that shows for the first time
    /// is made, one whose pane is gone is dropped. The list is read while
    /// any exists. Called at the start of a frame.
    pub(super) fn sync_clips(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_clips = |section: &crate::sections::Section, pane: &u32| {
            section.panes.kind_of(*pane) == Some(PaneKind::Clips)
        };
        let live: HashSet<(u32, u32)> = self
            .sections
            .items()
            .iter()
            .flat_map(|section| {
                let panes = section.panes.leaf_ids().into_iter();
                panes
                    .filter(move |pane| is_clips(section, pane))
                    .map(move |pane| (section.id, pane))
            })
            .collect();
        self.clips.panes.retain(|key, _| live.contains(key));
        let active = self.sections.active();
        let new: Vec<(u32, u32)> = active
            .panes
            .leaf_ids()
            .into_iter()
            .filter(|pane| is_clips(active, pane))
            .map(|pane| (active.id, pane))
            .filter(|key| !self.clips.panes.contains_key(key))
            .collect();
        for key in new {
            let shelf = self.clips.shelf.clone();
            let view = cx.new(|cx| ClipsView::new(shelf, window, cx));
            let events = cx.subscribe_in(&view, window, move |shell, _, event: &ClipsEvent, window, cx| match event {
                ClipsEvent::OpenNote(rel) => shell.open_file(rel.clone(), window, cx),
                ClipsEvent::OpenPage(url) => shell.open_url(url.clone(), cx),
                ClipsEvent::Edit { path, line } => {
                    shell.open_file(path.clone(), window, cx);
                    shell.reveal_note_line(path, *line, window, cx);
                }
                ClipsEvent::ShowInFileTree(rel) => shell.show_in_file_tree(rel, window, cx),
                ClipsEvent::PutOnBoard(paths) => shell.put_clips_on_board(paths.clone(), cx),
                ClipsEvent::Status(line) => shell.show_status(line.clone(), cx),
                ClipsEvent::Used => shell.clips.last = Some(key),
            });
            self.clips.panes.insert(key, ClipsPane { view, _events: events });
        }
        let wanted = !self.clips.panes.is_empty();
        self.clips.shelf.update(cx, |shelf, cx| shelf.set_wanted(wanted, cx));
        // Put on Board acts when a board is open in the section; the views
        // of this section are told (without a redraw: the menu reads it
        // when it opens).
        let board_here = self.board_in_section().is_some();
        let section = self.sections.active().id;
        for (key, pane) in &self.clips.panes {
            if key.0 == section && pane.view.read(cx).board_here != board_here {
                pane.view.update(cx, |view, _| view.board_here = board_here);
            }
        }
    }

    /// Runs a Clips command (the palette, a menu) on the selected clips of
    /// the focused Clips pane, else of the one last used in this section.
    pub(super) fn run_clip_action(&mut self, action: ClipAction, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.sections.active();
        let focused = (active.id, active.panes.focused());
        let key = [Some(focused), self.clips.last]
            .into_iter()
            .flatten()
            .find(|key| key.0 == active.id && self.clips.panes.contains_key(key));
        let Some(view) = key.and_then(|key| self.clips.panes.get(&key)).map(|pane| pane.view.clone()) else {
            return self.show_status("Open Clips and select a clip first.", cx);
        };
        view.update(cx, |view, cx| view.run(action, window, cx));
    }

    /// Selects the note at `rel` in the file tree, showing the tree.
    fn show_in_file_tree(&mut self, rel: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(path) = RelPath::new(rel) else {
            return;
        };
        if !self.file_tree_visible {
            self.file_tree_visible = true;
            cx.notify();
        }
        self.file_tree.update(cx, |tree, cx| tree.reveal(path, window, cx));
    }

    /// Two panes swapped what they show: a Clips view goes with its pane,
    /// so its search and place in the list stay.
    pub(super) fn swap_clips(&mut self, section: u32, a: u32, b: u32) {
        let first = self.clips.panes.remove(&(section, a));
        let second = self.clips.panes.remove(&(section, b));
        if let Some(pane) = first {
            self.clips.panes.insert((section, b), pane);
        }
        if let Some(pane) = second {
            self.clips.panes.insert((section, a), pane);
        }
    }

    /// A pane moved to another section and has a new id there: its Clips
    /// view goes with it.
    pub(super) fn move_clips(&mut self, from: crate::pane_state::PaneKey, to: crate::pane_state::PaneKey) {
        crate::pane_state::move_pane(&mut self.clips.panes, from, to);
    }

    /// The body of a Clips pane; `None` before its view exists.
    pub(super) fn clips_view(&self, section: u32, pane: u32) -> Option<AnyElement> {
        let open = self.clips.panes.get(&(section, pane))?;
        Some(open.view.clone().into_any_element())
    }

    /// A clip was saved here: the list reads it now, without waiting for
    /// the watcher.
    pub(super) fn clips_changed(&mut self, cx: &mut Context<Self>) {
        self.clips.shelf.update(cx, |shelf, cx| shelf.refresh(cx));
    }
}
