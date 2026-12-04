//! Clips panes: every clip in the open folder's `clips/`, newest first, with
//! a search. A click opens the clip's note; a row's buttons open the page
//! or copy its link.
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
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::actions;
use super::file_tree::{FileTree, FileTreeEvent};
use crate::clip_io::{self, ClipScan};
use crate::clip_list::{self, ClipRow};
use crate::commands::{Command, Labels};
use crate::panes::PaneKind;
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
    /// A link was copied as Markdown.
    Copied,
}

/// One Clips pane: its search over the folder's clips.
pub(super) struct ClipsView {
    shelf: Entity<ClipShelf>,
    search: Entity<InputState>,
    scroll: UniformListScrollHandle,
    query: String,
    /// The rows the search keeps, newest first.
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
            query: String::new(),
            shown: Arc::default(),
            today: chrono::Local::now().date_naive(),
            _subscriptions: subscriptions,
        };
        view.filter(cx);
        view
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let rows = self.shelf.read(cx).rows.clone();
        self.shown = Arc::new(clip_list::filter(&rows, &self.query));
        cx.notify();
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.shown.get(ix).cloned() else {
            return div().h(px(ui::CLIPS_ROW_HEIGHT)).into_any_element();
        };
        let theme = cx.theme();
        let (muted, hover, rule) = (theme.muted_foreground, theme.list_hover, theme.border);
        let meta = format!("{} \u{b7} {}", row.host, clip_list::day_label(&row.date, self.today));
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
                    cx.emit(ClipsEvent::Copied);
                },
            ))
        };
        let note = row.path.clone();
        div()
            .id(SharedString::from(format!("clip-row:{}", row.path)))
            .h(px(ui::CLIPS_ROW_HEIGHT))
            .w_full()
            .px(px(ui::CLIPS_ROW_PADDING_X))
            .py(px(ui::CLIPS_ROW_PADDING_Y))
            .rounded(px(ui::ROW_RADIUS))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ClipsEvent::OpenNote(note.clone()))))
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
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(row.title.clone()),
                            )
                            .child(open_page)
                            .child(copy_link),
                    )
                    .child(
                        div()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .text_color(muted)
                            .child(meta),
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
        let muted = cx.theme().muted_foreground;
        let shown = self.shown.len();
        // The number stands apart from the word (design.md, section 9).
        let count = if shown == all {
            format!("Clips: {all}")
        } else {
            format!("{shown} of {all}")
        };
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
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(muted)
                    .whitespace_nowrap()
                    .child(count),
            );
        let body = if shown == 0 {
            div()
                .flex_1()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .p(px(ui::CLIPS_PADDING))
                .text_sm()
                .text_color(muted)
                .child(format!("No clip matches \u{201c}{}\u{201d}.", self.query.trim()))
                .into_any_element()
        } else {
            uniform_list(
                "clips-rows",
                shown,
                cx.processor(|this, range: Range<usize>, _window, cx| {
                    range.map(|ix| this.render_row(ix, cx)).collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .w_full()
            .px(px(ui::CLIPS_PADDING - ui::CLIPS_ROW_PADDING_X / 2.))
            .pb(px(ui::CLIPS_PADDING))
            .track_scroll(&self.scroll)
            .into_any_element()
        };
        v_flex().size_full().child(header).child(body).into_any_element()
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
            let events = cx.subscribe_in(&view, window, |shell, _, event: &ClipsEvent, window, cx| match event {
                ClipsEvent::OpenNote(rel) => shell.open_file(rel.clone(), window, cx),
                ClipsEvent::OpenPage(url) => shell.open_url(url.clone(), cx),
                ClipsEvent::Copied => shell.show_status("Copied the link as Markdown.", cx),
            });
            self.clips.panes.insert(key, ClipsPane { view, _events: events });
        }
        let wanted = !self.clips.panes.is_empty();
        self.clips.shelf.update(cx, |shelf, cx| shelf.set_wanted(wanted, cx));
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
