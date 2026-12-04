//! Asset Library panes: the images, videos, sounds and PDFs of the open
//! folder as a grid of thumbnails, with a search, a filter per kind, a sort
//! and three sizes. A click selects a file and the line at the bottom says
//! where it is, how big and when it changed; a double click or Enter opens
//! it in a Preview pane; a right click offers to open, reveal or copy it.
//!
//! The folder's list is one for all panes (`Library`): walked off the UI
//! thread when a pane first shows it, and again a moment after the disk
//! changes while one shows (otherwise when one next shows). Each pane has
//! its own search, filter, sort, size and selection (`AssetView`). Only the
//! rows in view are built, and only their pictures are decoded, as small
//! squares within a memory budget (`crate::thumbnail`). The list's logic is
//! `crate::asset_library`.

use std::collections::{HashMap, HashSet};
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use app_core::FsError;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::actions::{self, OpenPath};
use crate::asset_library::{self as library, Asset, Counts, Filter, MediaKind, Sort, Step, TileSize};
use crate::commands::{Command, Labels};
use crate::panes::PaneKind;
use crate::thumbnail::{self, ThumbCache, ThumbKey, ThumbState};
use crate::ui;

/// Key context of an Asset Library pane, for its arrows and Enter.
const ASSET_LIBRARY_CONTEXT: &str = "AssetLibrary";

/// Quiet time after a change on disk before the folder is walked again.
const RESCAN_DELAY: Duration = Duration::from_millis(700);

actions!(
    asset_library,
    [SelectLeft, SelectRight, SelectUp, SelectDown, OpenSelected]
);

/// The arrows and Enter of a pane, while it has the focus. The search
/// field takes the keys it uses itself first.
pub(super) fn bind_keys(cx: &mut App) {
    let context = Some(ASSET_LIBRARY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("left", SelectLeft, context),
        KeyBinding::new("right", SelectRight, context),
        KeyBinding::new("up", SelectUp, context),
        KeyBinding::new("down", SelectDown, context),
        KeyBinding::new("enter", OpenSelected, context),
    ]);
}

/// The Asset Library panes that have been shown, by (section id, pane id),
/// and the list they share.
pub(super) struct AssetPanes {
    library: Entity<Library>,
    views: HashMap<(u32, u32), Entity<AssetView>>,
}

impl AssetPanes {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            library: cx.new(Library::new),
            views: HashMap::new(),
        }
    }

    /// The folder's media list and its thumbnails, which a post's files
    /// share (`post_doc`).
    pub(super) fn library(&self) -> Entity<Library> {
        self.library.clone()
    }
}

/// How far the walk of the folder has come.
enum Listing {
    /// Not walked: no pane has shown this folder yet.
    Idle,
    /// The first walk is running.
    Walking,
    Ready,
    Failed(String),
}

/// The open folder's media, for every pane.
pub(super) struct Library {
    /// The open folder, as the file tree names it.
    root: Option<PathBuf>,
    listing: Listing,
    assets: Arc<Vec<Asset>>,
    /// The folder has more than the walk took in.
    cut: bool,
    /// Bumped whenever `assets` changes; a pane keeps what it shows by it.
    generation: u64,
    /// The disk changed while no pane showed the list.
    stale: bool,
    /// Whether a pane of the active section shows the list, as of the last
    /// frame.
    shown: bool,
    /// Stops the walk that runs.
    cancel: Option<Arc<AtomicBool>>,
    walk: Option<Task<()>>,
    rescan: Option<Task<()>>,
    thumbs: ThumbCache<Arc<RenderImage>>,
    /// Thumbnails let go, dropped from the window at the next chance.
    retired: Vec<Arc<RenderImage>>,
    svg: SvgRenderer,
}

impl Library {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            root: None,
            listing: Listing::Idle,
            assets: Arc::new(Vec::new()),
            cut: false,
            generation: 0,
            stale: false,
            shown: false,
            cancel: None,
            walk: None,
            rescan: None,
            thumbs: ThumbCache::default(),
            retired: Vec::new(),
            svg: cx.svg_renderer(),
        }
    }

    /// Follows the open folder and whether a pane shows the list; walks the
    /// folder when one shows it and it was not walked, or the disk changed.
    /// Called by the shell at the start of every frame.
    fn sync(&mut self, root: Option<PathBuf>, shown: bool, cx: &mut Context<Self>) {
        if self.root != root {
            self.open(root, cx);
        }
        self.shown = shown;
        let due = matches!(self.listing, Listing::Idle) || self.stale;
        if shown && due && self.root.is_some() && self.walk.is_none() {
            self.start_walk(cx);
        }
    }

    /// Another folder, or none: what was listed and decoded goes.
    fn open(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        self.stop_walk();
        self.rescan = None;
        self.root = root;
        self.listing = Listing::Idle;
        self.assets = Arc::new(Vec::new());
        self.cut = false;
        self.stale = false;
        self.generation += 1;
        let gone = self.thumbs.clear();
        self.retired.extend(gone);
        cx.notify();
    }

    fn stop_walk(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.walk = None;
    }

    /// Something changed on disk: the folder is walked again once the
    /// changes pause, or when a pane next shows the list.
    fn disk_changed(&mut self, cx: &mut Context<Self>) {
        if self.root.is_none() || matches!(self.listing, Listing::Idle) {
            return;
        }
        if !self.shown {
            self.stale = true;
            return;
        }
        self.rescan = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESCAN_DELAY).await;
            let _ = this.update(cx, |library, cx| {
                library.rescan = None;
                // A walk that runs is let finish, so a disk that keeps
                // changing still gets a list; another follows it.
                if library.walk.is_some() {
                    library.stale = true;
                } else {
                    library.start_walk(cx);
                }
            });
        }));
    }

    /// Walks the folder off the UI thread. The list shown stays until the
    /// new one is ready.
    fn start_walk(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.stop_walk();
        if matches!(self.listing, Listing::Idle | Listing::Failed(_)) {
            self.listing = Listing::Walking;
        }
        self.stale = false;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let task = cx.background_spawn({
            let root = root.clone();
            async move { library::scan(&root, &cancel) }
        });
        self.walk = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |library, cx| {
                if library.root.as_ref() != Some(&root) {
                    return;
                }
                library.walk = None;
                library.cancel = None;
                match result {
                    Ok(scan) => {
                        library.assets = Arc::new(scan.assets);
                        library.cut = scan.cut;
                        library.listing = Listing::Ready;
                        library.generation += 1;
                    }
                    // Stopped for another folder: that one says what is there.
                    Err(error) if is_interrupted(&error) => return,
                    Err(error) => {
                        library.listing = Listing::Failed(crate::tree_model::error_text(&error));
                    }
                }
                // The disk changed while it walked.
                if library.stale && library.shown {
                    library.start_walk(cx);
                }
                cx.notify();
            });
        }));
    }

    /// The thumbnail of `key` as it stands.
    pub(super) fn thumb(&self, key: &ThumbKey) -> ThumbState<'_, Arc<RenderImage>> {
        self.thumbs.state(key)
    }

    /// A pane is drawing a frame: what is shown from now on counts as
    /// shown in it, and thumbnails let go leave the window.
    fn begin_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.thumbs.next_frame();
        self.drop_retired(window, cx);
    }

    fn drop_retired(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for image in self.retired.drain(..) {
            cx.drop_image(image, Some(window));
        }
    }

    /// A tile showing `key` is being drawn: asks for its thumbnail, starts
    /// what can be decoded, and lets go of what is over the budget.
    pub(super) fn want(&mut self, key: &ThumbKey, window: &mut Window, cx: &mut Context<Self>) {
        self.thumbs.want(key);
        self.pump(cx);
        let gone = self.thumbs.evict(thumbnail::BUDGET_BYTES);
        self.retired.extend(gone);
        self.drop_retired(window, cx);
    }

    /// Starts decoding the thumbnails next in line, off the UI thread.
    fn pump(&mut self, cx: &mut Context<Self>) {
        while let Some(key) = self.thumbs.next_job() {
            let svg = self.svg.clone();
            let task = cx.background_spawn({
                let key = key.clone();
                async move {
                    let thumb = thumbnail::decode(&key.path, key.px, &svg).ok()?;
                    let bytes = thumb.as_raw().len();
                    let frame = image::Frame::new(thumb);
                    Some((Arc::new(RenderImage::new(vec![frame])), bytes))
                }
            });
            cx.spawn(async move |this, cx| {
                let done = task.await;
                let _ = this.update(cx, |library, cx| {
                    library.thumbs.finished(&key, done);
                    library.pump(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }
}

fn is_interrupted(error: &FsError) -> bool {
    matches!(error, FsError::Io { source, .. } if source.kind() == io::ErrorKind::Interrupted)
}

/// Where the file at `rel` inside `root` is, with the system's separators.
pub(super) fn abs_path(root: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(root.to_path_buf(), |path, part| path.join(part))
}

/// One Asset Library pane.
pub(super) struct AssetView {
    library: Entity<Library>,
    search: Entity<InputState>,
    filter: Filter,
    size: TileSize,
    /// The selected file by its path inside the folder, so it stays
    /// selected when the folder is walked again.
    selected: Option<String>,
    /// The width the tiles share, as last measured.
    width: f32,
    /// What the grid shows, as places in the library's list, the counts
    /// beside the filters, and the list and filter they were made from.
    shown: Vec<usize>,
    counts: Counts,
    shown_for: Option<(u64, Filter)>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl AssetView {
    fn new(library: Entity<Library>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search by name or folder"));
        let subscriptions = vec![
            cx.observe(&library, |_, _, cx| cx.notify()),
            cx.subscribe_in(&search, window, |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.filter.query = input.read(cx).value().to_string();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.confirm_search(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            }),
        ];
        Self {
            library,
            search,
            filter: Filter::default(),
            size: TileSize::default(),
            selected: None,
            width: ui::ASSET_GRID_FIRST_WIDTH,
            shown: Vec::new(),
            counts: Counts::default(),
            shown_for: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Brings what the grid shows up to date with the list and the filter.
    /// A new filter scrolls to the selection, or to the top.
    fn refresh_shown(&mut self, cx: &App) {
        let library = self.library.read(cx);
        let made_from = (library.generation, self.filter.clone());
        if self.shown_for.as_ref() == Some(&made_from) {
            return;
        }
        let filter_changed = self
            .shown_for
            .as_ref()
            .is_none_or(|(_, filter)| *filter != self.filter);
        self.shown = library::shown(&library.assets, &self.filter);
        self.counts = library::counts(&library.assets, &self.filter.query);
        self.shown_for = Some(made_from);
        if filter_changed {
            match self.selected_place(cx) {
                Some(place) => self.scroll.scroll_to_item(place / self.columns(), ScrollStrategy::Nearest),
                None => self.scroll.scroll_to_item(0, ScrollStrategy::Top),
            }
        }
    }

    fn columns(&self) -> usize {
        library::columns(self.width, self.size.min_width(), ui::ASSET_TILE_GAP)
    }

    /// The selected file's place in the grid, if it shows.
    fn selected_place(&self, cx: &App) -> Option<usize> {
        let selected = self.selected.as_deref()?;
        let assets = &self.library.read(cx).assets;
        self.shown
            .iter()
            .position(|&ix| assets.get(ix).is_some_and(|asset| asset.rel == selected))
    }

    fn select(&mut self, rel: String, cx: &mut Context<Self>) {
        if self.selected.as_deref() != Some(rel.as_str()) {
            self.selected = Some(rel);
            cx.notify();
        }
    }

    /// An arrow: the selection moves through the grid and stays in view.
    fn step(&mut self, step: Step, cx: &mut Context<Self>) {
        self.refresh_shown(cx);
        let columns = self.columns();
        let Some(place) = library::step(self.selected_place(cx), step, self.shown.len(), columns) else {
            return;
        };
        let rel = self.library.read(cx).assets.get(self.shown[place]).map(|asset| asset.rel.clone());
        if let Some(rel) = rel {
            self.select(rel, cx);
            self.scroll.scroll_to_item(place / columns, ScrollStrategy::Nearest);
        }
    }

    fn open_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_shown(cx);
        if self.selected_place(cx).is_some()
            && let Some(rel) = self.selected.clone()
        {
            open_file(rel, window, cx);
        }
    }

    /// Enter in the search: opens the selected file, or selects the first
    /// that matches and moves to the grid.
    fn confirm_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_shown(cx);
        if self.selected_place(cx).is_some() {
            return self.open_selected(window, cx);
        }
        if !self.shown.is_empty() {
            self.step(Step::Right, cx);
            self.focus.focus(window, cx);
        }
    }

    /// A click on a tile selects it; the second of a double click opens it.
    fn click(&mut self, rel: String, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if count >= 2 {
            open_file(rel.clone(), window, cx);
        }
        self.select(rel, cx);
    }

    fn set_kind(&mut self, kind: Option<MediaKind>, cx: &mut Context<Self>) {
        if self.filter.kind != kind {
            self.filter.kind = kind;
            cx.notify();
        }
    }

    fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        if self.filter.sort != sort {
            self.filter.sort = sort;
            cx.notify();
        }
    }

    fn set_size(&mut self, size: TileSize, cx: &mut Context<Self>) {
        if self.size != size {
            self.size = size;
            // The rows change: keep the selection in view.
            if let Some(place) = self.selected_place(cx) {
                self.scroll.scroll_to_item(place / self.columns(), ScrollStrategy::Nearest);
            }
            cx.notify();
        }
    }
}

/// What a pane's body shows.
enum Body {
    NoFolder,
    /// A line with an icon over it where the grid goes.
    Note(Option<&'static str>, SharedString),
    Grid,
}

/// Opens the file at `rel` in a Preview pane, as the file tree does.
fn open_file(rel: String, window: &mut Window, cx: &mut App) {
    window.dispatch_action(Box::new(OpenPath(rel)), cx);
}

impl Render for AssetView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.library.update(cx, |library, cx| library.begin_frame(window, cx));
        self.refresh_shown(cx);
        let library = self.library.read(cx);
        let body = match (&library.root, &library.listing) {
            (None, _) => Body::NoFolder,
            (Some(_), Listing::Idle | Listing::Walking) => Body::Note(
                None,
                "Looking for images, videos, sounds and PDFs\u{2026}".into(),
            ),
            (Some(_), Listing::Failed(reason)) => Body::Note(
                Some("icons/folder-open.svg"),
                format!("This folder could not be read: {reason}").into(),
            ),
            (Some(_), Listing::Ready) if library.assets.is_empty() => Body::Note(
                Some(PaneKind::Assets.icon_path()),
                "Put images or videos in this folder and they show here.".into(),
            ),
            (Some(_), Listing::Ready) if self.shown.is_empty() => {
                Body::Note(Some("icons/search.svg"), self.nothing_matches().into())
            }
            (Some(_), Listing::Ready) => Body::Grid,
        };
        let listed = matches!(library.listing, Listing::Ready) && !library.assets.is_empty();
        let (cut, open) = (listed && library.cut, library.root.is_some());
        let body = match body {
            Body::NoFolder => self.render_no_folder(cx),
            Body::Note(icon, text) => self.render_note(icon, text, cx),
            Body::Grid => self.render_grid(window, cx),
        };
        let cut = cut.then(|| self.render_cut_notice(cx));
        let status = listed.then(|| self.render_status(cx));
        let bar = open.then(|| self.render_bar(cx));

        v_flex()
            .id("asset-library")
            .key_context(ASSET_LIBRARY_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .on_action(cx.listener(|this, _: &SelectLeft, _, cx| this.step(Step::Left, cx)))
            .on_action(cx.listener(|this, _: &SelectRight, _, cx| this.step(Step::Right, cx)))
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.step(Step::Up, cx)))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.step(Step::Down, cx)))
            .on_action(cx.listener(|this, _: &OpenSelected, window, cx| this.open_selected(window, cx)))
            .children(bar)
            .children(cut)
            .child(div().flex_1().min_h_0().child(body))
            .children(status)
    }
}

impl AssetView {
    /// What to say when nothing shows for the search and the filter.
    fn nothing_matches(&self) -> String {
        let query = self.filter.query.trim();
        match (query.is_empty(), self.filter.kind) {
            (true, Some(kind)) => format!("No {} in this folder.", kind.plural()),
            (false, Some(kind)) => format!("No {} match \u{201c}{query}\u{201d}.", kind.plural()),
            _ => format!("Nothing matches \u{201c}{query}\u{201d}."),
        }
    }

    /// The search, the sort and the sizes; under them a filter per kind,
    /// each with how many files of that kind match the search.
    fn render_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let search = div()
            .flex_1()
            .min_w(px(ui::ASSET_SEARCH_MIN_WIDTH))
            .child(
                Input::new(&self.search)
                    .small()
                    .cleanable(true)
                    .prefix(Icon::default().path("icons/search.svg").small().text_color(muted)),
            );
        let sort = ButtonGroup::new("asset-sort")
            .outline()
            .small()
            .children(Sort::ALL.map(|sort| {
                Button::new(SharedString::from(format!("asset-sort-{}", sort.label())))
                    .label(sort.label())
                    .selected(self.filter.sort == sort)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(sort) = clicked.first().and_then(|&ix| Sort::ALL.get(ix)) {
                    this.set_sort(*sort, cx);
                }
            }));
        let sizes = ButtonGroup::new("asset-size")
            .outline()
            .small()
            .children(TileSize::ALL.map(|size| {
                let icon = match size {
                    TileSize::Small => "icons/grid-3x3.svg",
                    TileSize::Medium => "icons/grid-2x2.svg",
                    TileSize::Large => "icons/square.svg",
                };
                Button::new(SharedString::from(format!("asset-size-{size:?}")))
                    .icon(Icon::default().path(icon))
                    .tooltip(size.label())
                    .selected(self.size == size)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(size) = clicked.first().and_then(|&ix| TileSize::ALL.get(ix)) {
                    this.set_size(*size, cx);
                }
            }));

        let mut filters = h_flex().flex_wrap().gap(px(ui::ASSET_BAR_GAP / 2.));
        for kind in std::iter::once(None).chain(MediaKind::ALL.map(Some)) {
            let label = kind.map_or("All", MediaKind::filter_label);
            let id = SharedString::from(format!("asset-filter-{label}"));
            filters = filters.child(
                Button::new(id)
                    .ghost()
                    .small()
                    .label(format!("{label} {}", self.counts.of(kind)))
                    .selected(self.filter.kind == kind)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_kind(kind, cx))),
            );
        }

        v_flex()
            .flex_none()
            .gap(px(ui::ASSET_BAR_GAP))
            .px(px(ui::ASSET_PADDING))
            .pt(px(ui::ASSET_PADDING))
            .pb(px(ui::ASSET_BAR_GAP))
            .child(
                h_flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(ui::ASSET_BAR_GAP))
                    .child(search)
                    .child(sort)
                    .child(sizes),
            )
            .child(filters)
            .into_any_element()
    }

    /// The folder holds more than the walk takes in: said above the grid.
    fn render_cut_notice(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.library.read(cx).assets.len();
        div()
            .flex_none()
            .px(px(ui::ASSET_PADDING))
            .pb(px(ui::ASSET_BAR_GAP))
            .text_xs()
            .text_color(cx.theme().warning)
            .child(format!(
                "This folder is too large to list in full: these are the first {count} files found."
            ))
            .into_any_element()
    }

    /// The line at the bottom: the selected file, or how many show.
    fn render_status(&self, cx: &mut Context<Self>) -> AnyElement {
        let library = self.library.read(cx);
        let selected = self
            .selected_place(cx)
            .and_then(|place| library.assets.get(self.shown[place]));
        let line = match selected {
            Some(asset) => library::detail_line(asset),
            None => library::count_line(self.shown.len(), library.assets.len()),
        };
        h_flex()
            .flex_none()
            .h(px(ui::ASSET_STATUS_HEIGHT))
            .px(px(ui::ASSET_PADDING))
            .border_t(px(ui::HAIRLINE))
            .border_color(cx.theme().border)
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(line),
            )
            .into_any_element()
    }

    /// No folder is open: a line and the button that opens one.
    fn render_no_folder(&self, cx: &mut Context<Self>) -> AnyElement {
        let command = Command::OpenFolder;
        let button = Button::new("asset-open-folder")
            .small()
            .icon(Icon::default().path(command.icon_path()))
            .label("Open Folder")
            .tooltip_with_action(
                command.title(Labels::default()),
                actions::action(command).as_ref(),
                None,
            )
            .on_click(move |_, window, cx| window.dispatch_action(actions::action(command), cx));
        self.render_empty(
            Some("icons/folder-open.svg"),
            "No folder is open. Open one to see its images, videos, sounds and PDFs.".into(),
            Some(button.into_any_element()),
            cx,
        )
    }

    /// A short line where the grid goes, with an icon over it.
    fn render_note(&self, icon: Option<&'static str>, text: SharedString, cx: &mut Context<Self>) -> AnyElement {
        self.render_empty(icon, text, None, cx)
    }

    fn render_empty(
        &self,
        icon: Option<&'static str>,
        text: SharedString,
        action: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(ui::ASSET_EMPTY_GAP))
            .p(px(ui::ASSET_PADDING))
            .children(icon.map(|icon| {
                Icon::default()
                    .path(icon)
                    .w(px(ui::ASSET_EMPTY_ICON_SIZE))
                    .h(px(ui::ASSET_EMPTY_ICON_SIZE))
                    .text_color(muted)
            }))
            .child(div().text_sm().text_color(muted).text_center().child(text))
            .children(action)
            .into_any_element()
    }

    /// The tiles, a row per list item: only the rows in view are built.
    fn render_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let columns = self.columns();
        let rows = self.shown.len().div_ceil(columns);
        let px_side = self.size.thumb_pixels(window.scale_factor());
        let tile = library::tile_width(self.width, columns, ui::ASSET_TILE_GAP);
        let list = uniform_list(
            "asset-grid",
            rows,
            cx.processor(move |this, range: Range<usize>, window, cx| {
                range
                    .map(|row| this.render_row(row, columns, tile, px_side, window, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .size_full()
        .pb(px(ui::ASSET_PADDING))
        .track_scroll(&self.scroll);
        let view = cx.entity().downgrade();
        div()
            .size_full()
            .relative()
            // Measures the room the tiles share, to fit the columns to it.
            .on_prepaint(move |bounds, _, cx| {
                let width = f32::from(bounds.size.width) - 2. * ui::ASSET_PADDING;
                // After the frame: this one is being drawn.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |view, cx| {
                        if (view.width - width).abs() >= 0.5 {
                            view.width = width;
                            cx.notify();
                        }
                    });
                });
            })
            .child(list)
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }

    fn render_row(
        &mut self,
        row: usize,
        columns: usize,
        tile: f32,
        px_side: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let start = row * columns;
        let end = (start + columns).min(self.shown.len());
        let places: Vec<usize> = (start..end).collect();
        let mut tiles = h_flex()
            .w_full()
            .px(px(ui::ASSET_PADDING))
            .pb(px(ui::ASSET_TILE_GAP))
            .gap(px(ui::ASSET_TILE_GAP))
            .items_start();
        for place in places {
            tiles = tiles.child(self.render_tile(place, tile, px_side, window, cx));
        }
        tiles.into_any_element()
    }

    fn render_tile(
        &mut self,
        place: usize,
        tile: f32,
        px_side: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let library = self.library.read(cx);
        let Some(asset) = library.assets.get(self.shown[place]).cloned() else {
            return Empty.into_any_element();
        };
        let Some(root) = library.root.clone() else {
            return Empty.into_any_element();
        };
        let abs = abs_path(&root, &asset.rel);
        // A picture shows itself once decoded; a failed one, and every
        // other kind, its kind's face.
        let picture = (asset.kind == MediaKind::Image).then(|| ThumbKey {
            path: abs.clone(),
            modified: asset.modified,
            px: px_side,
        });
        let face = match picture.as_ref().map(|key| library.thumb(key)) {
            Some(ThumbState::Ready(image)) => Face::Picture(image.clone()),
            Some(ThumbState::Pending) => Face::Waiting,
            Some(ThumbState::Failed) | None => Face::Kind,
        };
        // Asked for only when drawn, so what is scrolled past is not
        // decoded; drawn again, it counts as shown.
        let wanted = picture.filter(|_| !matches!(face, Face::Kind));

        let theme = cx.theme();
        let (muted, border, hover) = (theme.muted_foreground, theme.border, theme.list_hover);
        let fill = theme.muted.opacity(ui::ASSET_THUMB_FILL_ALPHA);
        // Orange is for focus: a selected tile is grey while the pane is not
        // focused.
        let selected_fill = if self.focus.contains_focused(window, cx) {
            theme.list_active
        } else {
            theme.secondary
        };
        let selected = self.selected.as_deref() == Some(asset.rel.as_str());
        let side = (tile - 2. * ui::ASSET_TILE_PADDING).max(1.);

        let face = match face {
            Face::Picture(image) => img(image)
                .size_full()
                .rounded(px(ui::ASSET_THUMB_RADIUS))
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            // The quiet fill alone.
            Face::Waiting => div().into_any_element(),
            Face::Kind => kind_face(&asset, muted).into_any_element(),
        };
        let mut frame = div()
            .size(px(side))
            .flex_none()
            .relative()
            .rounded(px(ui::ASSET_THUMB_RADIUS))
            .border(px(ui::HAIRLINE))
            .border_color(border)
            .bg(fill)
            .overflow_hidden()
            .child(face);
        if let Some(key) = wanted {
            let library = self.library.clone();
            frame = frame.on_prepaint(move |_, window, cx| {
                library.update(cx, |library, cx| library.want(&key, window, cx));
            });
        }

        let (click_rel, menu_rel) = (asset.rel.clone(), asset.rel.clone());
        let markdown = library::markdown_link(&asset);
        v_flex()
            .id(SharedString::from(format!("asset:{}", asset.rel)))
            .w(px(tile))
            .flex_none()
            .p(px(ui::ASSET_TILE_PADDING))
            .gap(px(ui::ASSET_NAME_GAP))
            .rounded(px(ui::ASSET_TILE_RADIUS))
            .cursor_pointer()
            .map(|tile| {
                if selected {
                    tile.bg(selected_fill)
                } else {
                    tile.hover(move |style| style.bg(hover))
                }
            })
            .child(frame)
            .child(
                div()
                    .h(px(ui::ASSET_NAME_HEIGHT))
                    .w_full()
                    .text_size(px(ui::ASSET_NAME_TEXT_SIZE))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(asset.name.clone()),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.click(click_rel.clone(), event.click_count(), window, cx);
            }))
            // A right click selects the tile its menu acts on.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.select(menu_rel.clone(), cx);
                }),
            )
            .context_menu(move |menu, _, _| {
                asset_menu(menu, asset.rel.clone(), abs.clone(), markdown.clone())
            })
            .into_any_element()
    }
}

/// What a tile's square shows.
enum Face {
    Picture(Arc<RenderImage>),
    /// A picture not decoded yet.
    Waiting,
    /// Its kind's icon and extension: not a picture, or one that cannot be
    /// decoded.
    Kind,
}

/// The face of a tile without a picture: its kind's icon and extension.
fn kind_face(asset: &Asset, muted: Hsla) -> impl IntoElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(ui::ASSET_KIND_GAP))
        .child(
            Icon::default()
                .path(asset.kind.icon_path())
                .w(px(ui::ASSET_KIND_ICON_SIZE))
                .h(px(ui::ASSET_KIND_ICON_SIZE))
                .text_color(muted),
        )
        .child(div().text_xs().text_color(muted).child(asset.extension()))
}

/// A tile's menu: open it, show it in the system's file manager, or copy
/// its path or a Markdown link to it.
fn asset_menu(menu: PopupMenu, rel: String, abs: PathBuf, markdown: String) -> PopupMenu {
    let labels = Labels::default();
    let open = rel.clone();
    let copy = rel;
    menu.item(
        PopupMenuItem::new("Open")
            .icon(Icon::default().path(PaneKind::Preview.icon_path()))
            .on_click(move |_, window, cx| open_file(open.clone(), window, cx)),
    )
    .item(
        PopupMenuItem::new(Command::RevealInFileManager.title(labels))
            .icon(Icon::default().path(Command::RevealInFileManager.icon_path()))
            .on_click(move |_, _, cx| cx.reveal_path(&abs)),
    )
    .separator()
    .item(
        PopupMenuItem::new(Command::CopyRelativePath.title(labels))
            .icon(Icon::default().path(Command::CopyRelativePath.icon_path()))
            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))),
    )
    .item(
        PopupMenuItem::new("Copy as Markdown")
            .icon(Icon::default().path("icons/link.svg"))
            .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(markdown.clone()))),
    )
}

impl Shell {
    /// Keeps a view for every Asset Library pane of the active section and
    /// drops the views of panes that are gone; tells the list which folder
    /// is open and whether a pane shows it. Called at the start of a frame.
    pub(super) fn sync_assets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tree = self.file_tree.read(cx);
        let root = tree
            .is_open()
            .then(|| tree.folder())
            .flatten()
            .map(PathBuf::from);
        let is_assets = |section: &crate::sections::Section, pane: &u32| {
            section.panes.kind_of(*pane) == Some(PaneKind::Assets)
        };
        let live: HashSet<(u32, u32)> = self
            .sections
            .items()
            .iter()
            .flat_map(|section| {
                let panes = section.panes.leaf_ids().into_iter();
                panes
                    .filter(move |pane| is_assets(section, pane))
                    .map(move |pane| (section.id, pane))
            })
            .collect();
        self.assets.views.retain(|key, _| live.contains(key));

        let active = self.sections.active();
        let here: Vec<(u32, u32)> = active
            .panes
            .leaf_ids()
            .into_iter()
            .filter(|pane| is_assets(active, pane))
            .map(|pane| (active.id, pane))
            .collect();
        let library = self.assets.library.clone();
        for key in &here {
            if !self.assets.views.contains_key(key) {
                let view = cx.new(|cx| AssetView::new(library.clone(), window, cx));
                self.assets.views.insert(*key, view);
            }
        }
        let shown = !here.is_empty();
        library.update(cx, |library, cx| library.sync(root, shown, cx));
    }

    /// The body of an Asset Library pane.
    pub(super) fn asset_view(&self, section: u32, pane: u32) -> Option<AnyElement> {
        let view = self.assets.views.get(&(section, pane))?;
        Some(view.clone().into_any_element())
    }

    /// Two panes swapped what they show: their views go with it.
    pub(super) fn swap_asset_views(&mut self, section: u32, a: u32, b: u32) {
        let views = &mut self.assets.views;
        let (first, second) = (views.remove(&(section, a)), views.remove(&(section, b)));
        views.extend(first.map(|view| ((section, b), view)));
        views.extend(second.map(|view| ((section, a), view)));
    }

    /// A pane moved to another section and has a new id there: its view
    /// goes with it.
    pub(super) fn move_asset_views(&mut self, from: crate::pane_state::PaneKey, to: crate::pane_state::PaneKey) {
        crate::pane_state::move_pane(&mut self.assets.views, from, to);
    }

    /// Something changed on disk (the file tree's watcher saw it).
    pub(super) fn assets_disk_changed(&mut self, cx: &mut Context<Self>) {
        self.assets.library.update(cx, |library, cx| library.disk_changed(cx));
    }
}
