//! The window frame: title bar with menus, navigation rail, file tree, the
//! section row above the active section's tiling panes, and status bar. Pane
//! bodies are placeholders (see `views`). Sizes and colours come from `ui`.
//!
//! This file holds the shell's state and what changes it, and lays the parts
//! out. Each part renders in its own file: `chrome` (title and status bars),
//! `nav_rail`, `sidebar` (the card around the file tree), `section_row`,
//! `tiles` (pane cards, tabs, drag and drop), `new_tab` (the chooser in an
//! empty tab), `storyboard` (Storyboard panes; their board is `board`),
//! `post_draft` and `calendar` (Post Draft and Content Calendar panes, over
//! the folder's posts in `posts`; an open post is `post_doc`),
//! `dock_view` (bottom and right docks). `file_tree` is a view
//! of its own: the open folder, listed from app-core. `actions` binds keys
//! and builds the menus from the command registry; `overlays` holds the
//! command palette, the About box and the notifications, and opens the
//! Settings dialog whose content is `settings`; `saving` keeps the saved
//! layout in step.

mod actions;
mod analytics;
mod arrange;
mod asset_library;
mod board;
mod browser;
mod calendar;
mod chrome;
mod clips;
mod converter;
mod developer;
mod dock_view;
#[cfg(windows)]
mod extension_page;
mod extensions;
mod file_tree;
mod frame_motion;
mod graph_view;
mod guide_view;
mod index;
mod log_view;
mod nav_rail;
mod new_tab;
mod notes;
mod open_where;
mod overlays;
mod post_doc;
mod post_draft;
mod posts;
mod publish;
mod publish_view;
mod saving;
mod search_box;
mod section_close;
mod section_row;
mod settings;
mod sidebar;
mod social;
mod social_deck;
mod status_note;
mod storyboard;
mod strip_motion;
mod tiles;

use std::collections::{HashMap, HashSet};

use app_core::RelPath;

use gpui_kit::component::{
    ActiveTheme as _, Theme, ThemeMode, h_flex,
    menu::AppMenuBar,
    resizable::{ResizableState, h_resizable, resizable_panel},
    v_flex,
};
use gpui_kit::base::ElementExt as _;
use gpui_kit::*;

pub use actions::register_actions;
pub use saving::window_bounds_for;

use crate::commands::Command;
use crate::docks::{DockSide, Docks};
use crate::nav::Nav;
use crate::panes::{PaneKind, Space};
use crate::persist::{Layout, SavedState, SavedWindow};
use crate::sections::Sections;
use crate::social::Columns;
use crate::store::Saver;
use crate::ui;
use crate::viewer::{self, Opened, OpenedFile};
use dock_view::DockDrag;
use file_tree::{FileTree, FileTreeEvent, Origin};
use overlays::Palette;
use tiles::DraggedTab;

pub struct Shell {
    sections: Sections,
    /// Whether the file tree card shows beside the panes.
    file_tree_visible: bool,
    /// File tree width until the tree's resize state has measured one.
    file_tree_width: f32,
    /// Whether the navigation rail shows names.
    nav: Nav,
    /// Whether the navigation rail lists the views below New Tab; saved.
    rail_views: bool,
    /// Whether Notes panes show the graph instead of the editor. Not saved
    /// yet: every start shows the editor.
    notes_graph: bool,
    /// Whether the section chips stretch across the row; saved.
    sections_fill: bool,
    /// The bottom and right docks; the same in every section.
    docks: Docks,
    /// Panes fading out before they close, by (section id, pane id).
    closing: HashSet<(u32, u32)>,
    /// Panes easing in: the ones that were not there a moment ago.
    entering: HashSet<(u32, u32)>,
    /// Tabs inside the strips easing in and out.
    strips: strip_motion::StripMotion,
    /// The file tree, the docks, the rail and rearranged panes gliding, and
    /// whether anything moves (the Animations setting).
    motion: frame_motion::Motion,
    /// The panes of every section at the last frame, to tell a new one.
    known_panes: HashSet<(u32, u32)>,
    /// What the app did and what went wrong, for the Log panel.
    log: crate::applog::Log,
    /// The folder last written to the log, so it is said once.
    logged_folder: Option<String>,
    /// The notes index of the open folder: links, backlinks, search.
    index: Entity<index::Index>,
    /// The laid-out graph of the notes, while the graph view is on.
    graph: Option<std::sync::Arc<index::GraphPicture>>,
    /// The open notes of Notes panes.
    notes: notes::Notes,
    /// The boards and texts of Storyboard panes.
    storyboards: storyboard::Storyboards,
    /// The Asset Library panes and the folder's media they list.
    assets: asset_library::AssetPanes,
    /// The folder's posts, and the Post Draft and Content Calendar panes.
    posts: posts::Posts,
    /// Convert / Compress: the chosen files and the queue of jobs.
    converter: converter::Converter,
    /// The embedded browsers of Browser and SNS Columns panes.
    web: browser::Web,
    /// Whether every post on X gets a Clip button inside the page; saved.
    post_clip_buttons: bool,
    /// Whether promoted posts on X are hidden; saved.
    post_hide_ads: bool,
    /// Whether every post on X shows its engagement score; saved.
    post_scores: bool,
    /// The SNS columns: which sites, in what order; saved.
    social: Columns,
    /// The column the SNS Columns panes show first; `None` is the first.
    social_selected: Option<usize>,
    /// How many columns fit in each SNS Columns pane, as last measured.
    social_room: HashMap<(u32, u32), usize>,
    /// Where each SNS Columns pane's run of columns starts (saved), and
    /// its row's width and More menu (`social_deck`).
    deck: social_deck::DeckState,
    /// How many tile columns each empty tab's chooser has, from the room
    /// last measured, by (section id, pane id).
    chooser_columns: HashMap<(u32, u32), usize>,
    /// Whether Developer mode is on; saved.
    developer_mode: bool,
    /// The orange theme that shows, light or dark; saved.
    theme: ThemeMode,
    /// Where each external tool was found; `None` until they are looked up.
    tools: Option<crate::developer::Found>,
    /// The user's extension folders (Developer mode) and what the browser
    /// made of them; the folders and their switches are saved.
    extensions: crate::extensions::Extensions,
    /// Size of the pane area, measured as it is painted; decides split
    /// directions and whether a pane is big enough to split.
    pane_area: (f32, f32),
    /// Split sizes per (section id, split id). Kept here so a section keeps
    /// its sizes while another one is shown.
    split_states: HashMap<(u32, u32), Entity<ResizableState>>,
    /// File tree width. Kept here so it survives hiding the tree.
    body_state: Entity<ResizableState>,
    app_menu_bar: Entity<AppMenuBar>,
    /// The open folder's tree; it also holds the folder that is saved.
    file_tree: Entity<FileTree>,
    /// The file last opened in the tree, relative to its folder; shown in
    /// the status bar until there are viewers.
    opened_file: Option<String>,
    /// The files the panes show: a note for Notes panes and another file
    /// for Preview panes.
    opened: Opened,
    /// Where the window is, as last reported; saved with the layout.
    window_bounds: Option<SavedWindow>,
    /// Writes the layout; `None` with `--fresh`.
    saver: Option<Saver>,
    /// The layout as last handed to the saver, to send only changes.
    last_saved: Option<SavedState>,
    /// The first frame is still to come. It opens the saved pages; what it
    /// shows then is the layout as loaded, taken as saved rather than as a
    /// change, so this run's start-up flags are not written by it.
    first_frame: bool,
    /// The command palette's content, kept between openings.
    palette: Entity<Palette>,
    /// Search Everything's box, kept between openings with what was
    /// opened lately.
    search_box: Entity<search_box::SearchBox>,
    /// The Settings dialog's content while the dialog is open; it goes
    /// with the dialog.
    settings: Option<WeakEntity<settings::SettingsView>>,
    /// The short note in the status bar, such as a saved clip.
    status_note: status_note::StatusNote,
    /// The folder's clips and the Clips panes that show them.
    clips: clips::Clips,
    /// The Guide panes.
    guides: guide_view::Guides,
    /// The guide's language as the reader chose it; `None` follows the
    /// system's. Saved.
    guide_language: Option<crate::guide::Lang>,
    /// Where views go (`open_where`): the panes used lately, the limit of
    /// panes per section (saved), a drag over a pane, the rail's menu.
    open_where: open_where::OpenWhere,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    /// A shell showing `layout`. With a `saver`, every change is saved.
    /// `scratch_profile`: the browsers keep their cookies and logins in a
    /// temporary folder instead of the user's.
    pub fn new(
        window: &mut Window,
        layout: Layout,
        saver: Option<Saver>,
        scratch_profile: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let Layout {
            sections,
            ratios,
            nav_expanded,
            rail_views,
            sections_fill,
            developer_mode,
            posts_need_approval,
            post_clip_buttons,
            post_hide_ads,
            post_scores,
            theme,
            guide_language,
            animations,
            panes_per_section,
            file_tree_visible,
            file_tree_width,
            docks,
            window: _,
            workspace_folder,
            social,
            social_runs,
            open_notes,
            open_pages,
            extensions,
        } = layout;
        let nav = Nav::new(nav_expanded);
        let app_menu_bar = AppMenuBar::new(cx);
        actions::install_menus(&app_menu_bar, nav, cx);

        let file_tree = cx.new(|cx| FileTree::new(workspace_folder, window, cx));
        let mut subscriptions = vec![cx.subscribe_in(
            &file_tree,
            window,
            |shell, _, event: &FileTreeEvent, window, cx| {
                match event {
                    FileTreeEvent::OpenFile(path) => shell.open_file(path.to_string(), window, cx),
                    FileTreeEvent::Renamed { from, to } => {
                        shell.notes_renamed(&from.to_string(), &to.to_string(), cx);
                        shell.posts_renamed(&from.to_string(), &to.to_string(), cx);
                        shell.index.update(cx, |index, cx| index.renamed(from, to, cx));
                    }
                    FileTreeEvent::Trashed(path) => {
                        shell.notes_trashed(&path.to_string(), cx);
                        shell.posts_trashed(&path.to_string(), cx);
                        shell.index.update(cx, |index, cx| index.removed(path, cx));
                    }
                    // The open notes there are saved before it goes.
                    FileTreeEvent::Trashing(path) => shell.trash_when_saved(path.clone(), window, cx),
                    FileTreeEvent::DiskChanged => {
                        shell.index.update(cx, |index, cx| index.reload_soon(cx));
                        shell.assets_disk_changed(cx);
                        shell.posts_disk_changed(cx);
                    }
                    FileTreeEvent::FolderChanged => {
                        let now = shell.file_tree.read(cx).folder().map(str::to_string);
                        // The index follows the folder.
                        let root = now.as_ref().map(std::path::PathBuf::from);
                        shell.index.update(cx, |index, cx| {
                            if index.root() != root.as_ref() {
                                index.open(root, cx);
                            }
                        });
                        if shell.logged_folder != now {
                            if let Some(folder) = &now {
                                shell.log_info(format!("Opened the folder {folder}"), cx);
                            }
                            shell.logged_folder = now;
                        }
                        // The tree also reports the folder it has just
                        // finished listing; a file opened from that same
                        // folder stays.
                        let folder = shell.file_tree.read(cx).folder().map(str::to_string);
                        shell.opened.retain_under(folder.as_deref());
                        if shell.opened == Opened::default() {
                            shell.opened_file = None;
                        }
                    }
                }
                cx.notify();
            },
        )];
        if saver.is_some() {
            subscriptions.extend(saving::watch(window, cx));
        }
        // The graph and what links where follow the index.
        let index = cx.new(|_| index::Index::new());
        subscriptions.push(cx.observe(&index, |_, _, cx| cx.notify()));
        // Whatever the run saves of its layout, notes and boards are the
        // user's files: what is unsaved is written before the app goes.
        subscriptions.push(cx.on_app_quit(|shell, cx| {
            // A running conversion stops and leaves nothing half written.
            shell.stop_conversions();
            shell.save_storyboards(cx);
            shell.save_posts(cx);
            shell.flush_notes(cx);
            async {}
        }));

        let web = browser::Web::new(scratch_profile, open_pages, cx);
        let clips = clips::Clips::new(&file_tree, cx);
        let mut shell = Self {
            closing: HashSet::new(),
            entering: HashSet::new(),
            strips: strip_motion::StripMotion::default(),
            motion: frame_motion::Motion::new(animations),
            // What was there at the start does not ease in.
            known_panes: pane_keys(&sections),
            log: crate::applog::Log::new(),
            logged_folder: None,
            index: index.clone(),
            graph: None,
            notes: notes::Notes::new(open_notes),
            storyboards: storyboard::Storyboards::default(),
            assets: asset_library::AssetPanes::new(cx),
            posts: posts::Posts::new(posts_need_approval),
            converter: converter::Converter::default(),
            web,
            post_clip_buttons,
            post_hide_ads,
            post_scores,
            social,
            social_selected: None,
            social_room: HashMap::new(),
            deck: social_deck::DeckState::new(social_runs),
            chooser_columns: HashMap::new(),
            pane_area: ui::initial_pane_area(nav_expanded),
            notes_graph: false,
            sections_fill,
            rail_views,
            split_states: saving::seed_split_states(&sections, &ratios, cx),
            sections,
            file_tree_visible,
            file_tree_width,
            nav,
            docks,
            developer_mode,
            theme,
            tools: None,
            extensions: crate::extensions::Extensions::new(extensions, Vec::new()),
            body_state: cx.new(|_| ResizableState::default()),
            app_menu_bar,
            file_tree,
            opened_file: None,
            opened: Opened::default(),
            window_bounds: saving::read_window_bounds(window),
            saver,
            last_saved: None,
            first_frame: true,
            palette: {
                let shell = cx.weak_entity();
                cx.new(|cx| Palette::new(window, shell, cx))
            },
            search_box: {
                let shell = cx.weak_entity();
                cx.new(|cx| search_box::SearchBox::new(window, shell, cx))
            },
            settings: None,
            status_note: Default::default(),
            clips,
            guides: guide_view::Guides::default(),
            guide_language,
            open_where: open_where::OpenWhere::new(panes_per_section),
            _subscriptions: subscriptions,
        };
        // A restored SNS run keeps its place: its first column is selected.
        shell.select_restored_column();
        if shell.developer_mode {
            shell.find_tools(cx);
        }
        // Before any page opens: what the browsing profile loads.
        shell.init_extensions(cx);
        // Posting through Postiz: a test run keeps its key in memory.
        shell.init_publishing(scratch_profile, cx);
        // What was loaded needs no saving.
        shell.mark_saved(cx);
        shell
    }

    /// Where the panes of section `index` are drawn: the measured pane area,
    /// the gap around each card and each split's current share, so a new
    /// pane splits what the user really sees.
    fn space(&self, index: usize, cx: &App) -> Space {
        let mut space = Space {
            gap: ui::GAP,
            ..Space::even(self.pane_area)
        };
        let Some(section) = self.sections.items().get(index) else {
            return space;
        };
        for split in section.panes.split_ids() {
            if let Some(ratio) = self.split_ratio(section.id, split, cx) {
                space.ratios.insert(split, ratio);
            }
        }
        space
    }

    /// Opens `kind` in a pane of its own in the active section, within its
    /// limit and never in place of another view; one of a kind the section
    /// has is focused instead (`Shell::open_view`).
    pub fn open(&mut self, kind: PaneKind, cx: &mut Context<Self>) {
        self.open_view(kind, cx);
    }

    /// Ctrl+T: an empty tab in the active section, focused, to pick a view
    /// in (see `PaneTree::new_tab`). When no pane has room to split, says
    /// so instead.
    pub fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let space = self.space(self.sections.active_index(), cx);
        let limit = self.open_where.limit;
        let made = self.sections.active_mut().panes.new_tab_within(&space, limit);
        if let Err(crate::panes::Blocked::Full(limit)) = made {
            // At the section's limit of panes (`open_where`).
            self.refuse_new_tab(limit, cx);
        } else if made.is_ok() {
            cx.notify();
        } else {
            overlays::notify_info(
                "This section has no room for another tab. Close one first.".to_string(),
                window,
                cx,
            );
        }
    }

    /// Turns the empty tab `pane` of `section` into `kind`, as a tile of its
    /// chooser does.
    fn show_in(&mut self, section: u32, pane: u32, kind: PaneKind, cx: &mut Context<Self>) {
        // One of a kind this section has: that one, not a second.
        if self.go_to_single_here(kind, cx) {
            return;
        }
        let active = self.sections.active_mut();
        if active.id == section && active.panes.show_in(pane, kind) {
            cx.notify();
        }
    }

    /// Shows the file at `rel` in the open folder: text as a note in a
    /// Notes pane, anything else in a Preview pane. A pane of that kind in
    /// the active section is reused; otherwise one opens.
    pub fn open_file(&mut self, rel: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.file_tree.read(cx).folder().map(str::to_string) else {
            return;
        };
        let file = OpenedFile::new(&folder, &rel);
        let (path, kind) = (file.abs.clone(), file.kind);
        self.opened_file = Some(rel.clone());
        // Search Everything lists it among the things opened lately.
        self.remember_opened(&rel, cx);
        if kind.is_text() {
            return self.open_note(rel, window, cx);
        }
        self.opened.set(file);

        let target = kind.pane();
        let panes = &mut self.sections.active_mut().panes;
        let existing = panes
            .leaf_ids()
            .into_iter()
            .find(|id| panes.kind_of(*id) == Some(target));
        match existing {
            Some(id) => {
                panes.focus(id);
            }
            None => self.open(target, cx),
        }
        cx.notify();

        // The disk is read off the UI thread; a result for a file that is
        // no longer the opened one is dropped.
        let task = cx.background_spawn({
            let path = path.clone();
            async move { viewer::load(&path, kind) }
        });
        cx.spawn(async move |this, cx| {
            let (size, content) = task.await;
            let _ = this.update(cx, |shell, cx| {
                if shell.opened.loaded(&path, size, content) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A part of the saved layout was repaired while loading: said in the
    /// log, since the layout the user sees may differ from the one saved.
    pub fn note_layout_repair(&mut self, issue: &str, cx: &mut Context<Self>) {
        self.log_warning(format!("Repaired the saved layout: {issue}"), cx);
    }

    /// Ctrl+PageDown / PageUp: the next or previous tab of the focused
    /// pane, whatever its tabs are (pages, notes or SNS columns).
    pub fn step_tab(&mut self, forward: bool, cx: &mut Context<Self>) {
        let active = self.sections.active();
        let (section, pane) = (active.id, active.panes.focused());
        match active.panes.kind_of(pane) {
            Some(PaneKind::Browser) => self.step_browser_tab(section, pane, forward, cx),
            Some(PaneKind::Notes) => self.step_note_tab(section, pane, forward, cx),
            Some(PaneKind::Social) => self.step_column(forward, cx),
            _ => {}
        }
    }

    /// Closes the focused pane; a Browser pane with several tabs loses its
    /// showing tab first.
    pub fn close_focused(&mut self, cx: &mut Context<Self>) {
        if self.close_focused_tab(cx) || self.close_focused_note_tab(cx) {
            return;
        }
        let active = self.sections.active();
        let (section, pane) = (active.id, active.panes.focused());
        self.close_pane(section, pane, cx);
    }

    pub fn toggle_file_tree(&mut self, cx: &mut Context<Self>) {
        self.file_tree_visible = !self.file_tree_visible;
        cx.notify();
    }

    /// Opens `folder` in the file tree for this run (`--folder`), then
    /// opens `expand` and selects `select` in it (`--expand`, `--select`).
    pub fn open_folder(
        &mut self,
        folder: String,
        expand: Vec<RelPath>,
        select: Option<RelPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.file_tree.update(cx, |tree, cx| {
            tree.open_folder(folder, Origin::User, window, cx);
            tree.reveal_when_open(expand, select);
        });
    }

    /// Runs a file tree command. The tree shows first for the ones that put
    /// a name field or a picked folder in it.
    fn run_file_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        let shows_tree = matches!(
            command,
            Command::OpenFolder | Command::NewFile | Command::NewFolder | Command::Rename
        );
        if shows_tree && !self.file_tree_visible {
            self.file_tree_visible = true;
            cx.notify();
        }
        self.file_tree
            .update(cx, |tree, cx| tree.run(command, window, cx));
    }

    /// The file tree's width: as the user left it, or as it starts.
    fn file_tree_width(&self, cx: &App) -> f32 {
        self.body_state
            .read(cx)
            .sizes()
            .first()
            .map(|width| f32::from(*width))
            // Before its first layout the state holds a placeholder.
            .filter(|width| *width >= ui::SIDEBAR_MIN_WIDTH)
            .unwrap_or(self.file_tree_width)
    }

    pub fn toggle_dock(&mut self, side: DockSide, cx: &mut Context<Self>) {
        self.docks.dock_mut(side).toggle();
        cx.notify();
    }

    pub fn show_dock(&mut self, side: DockSide, cx: &mut Context<Self>) {
        self.set_dock_visible(side, true, cx);
    }

    pub fn hide_dock(&mut self, side: DockSide, cx: &mut Context<Self>) {
        self.set_dock_visible(side, false, cx);
    }

    fn set_dock_visible(&mut self, side: DockSide, visible: bool, cx: &mut Context<Self>) {
        let dock = self.docks.dock_mut(side);
        if dock.is_visible() != visible {
            dock.set_visible(visible);
            cx.notify();
        }
    }

    /// Shows a dock panel, opening its dock. Unknown ids do nothing.
    pub fn show_panel(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.docks.show_panel(id) {
            cx.notify();
        }
    }

    /// Shows the names in the navigation rail.
    pub fn expand_nav(&mut self, cx: &mut Context<Self>) {
        if !self.nav.is_expanded() {
            self.toggle_nav(cx);
        }
    }

    /// Shows or hides the names in the navigation rail. The pane area is
    /// measured again on the next frame, so splits follow the new width.
    pub fn toggle_section_fill(&mut self, cx: &mut Context<Self>) {
        self.sections_fill = !self.sections_fill;
        cx.notify();
    }

    /// Switches between the orange dark and light themes.
    pub fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_theme(ui::other_mode(self.theme), window, cx);
    }

    /// Shows the orange theme of `mode`. Every window redraws in it, and
    /// the layout saves it with the next frame.
    pub fn set_theme(&mut self, mode: ThemeMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.theme == mode {
            return;
        }
        self.theme = mode;
        Theme::change(mode, Some(window), cx);
        cx.notify();
    }

    pub fn toggle_notes_graph(&mut self, cx: &mut Context<Self>) {
        self.notes_graph = !self.notes_graph;
        cx.notify();
    }

    pub fn toggle_nav(&mut self, cx: &mut Context<Self>) {
        self.nav.toggle();
        // The View menu names what the next toggle does.
        actions::install_menus(&self.app_menu_bar, self.nav, cx);
        cx.notify();
    }

    pub fn switch_section(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.sections.active_index() != index && self.sections.switch_to(index) {
            cx.notify();
        }
    }

    pub fn next_section(&mut self, cx: &mut Context<Self>) {
        self.sections.next();
        cx.notify();
    }

    pub fn previous_section(&mut self, cx: &mut Context<Self>) {
        self.sections.previous();
        cx.notify();
    }

    pub fn new_section(&mut self, cx: &mut Context<Self>) {
        if self.sections.add().is_some() {
            cx.notify();
        }
    }

    /// Panes only render for the active section, so pane events act there.
    fn focus_pane(&mut self, section: u32, pane: u32, cx: &mut Context<Self>) {
        // A closing pane has handed its focus on.
        if self.closing.contains(&(section, pane)) {
            return;
        }
        let active = self.sections.active_mut();
        if active.id == section && active.panes.focused() != pane && active.panes.focus(pane) {
            cx.notify();
        }
    }

    /// Whether `pane` of `section` is an empty tab with no other pane
    /// beside it: closing it would only bring another, so it has no close.
    fn is_lone_blank(&self, section: u32, pane: u32) -> bool {
        self.sections
            .index_of(section)
            .map(|index| &self.sections.items()[index].panes)
            .is_some_and(|panes| panes.leaf_count() == 1 && panes.blank() == Some(pane))
    }

    /// Closes a pane of the active section: it fades out, then goes. An
    /// empty tab alone in its section stays.
    fn close_pane(&mut self, section: u32, pane: u32, cx: &mut Context<Self>) {
        let active = self.sections.active();
        if active.id != section
            || active.panes.kind_of(pane).is_none()
            || self.is_lone_blank(section, pane)
        {
            return;
        }
        // Already on its way out.
        if !self.closing.insert((section, pane)) {
            return;
        }
        // The pane that takes its place has the focus at once, so a second
        // Ctrl+W closes that one.
        let closing = &self.closing;
        let panes = &mut self.sections.active_mut().panes;
        if panes.focused() == pane {
            let staying = |leaf: &u32| !closing.contains(&(section, *leaf));
            let heir = panes
                .heir(pane)
                .filter(staying)
                .or_else(|| panes.leaf_ids().into_iter().find(staying));
            if let Some(heir) = heir {
                panes.focus(heir);
            }
        }
        cx.notify();
        // With animations off it goes at once.
        if !self.animations_on() {
            self.finish_close(section, pane, cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(
                    ui::PANE_EXIT_MS + ui::PANE_SETTLE_MS,
                ))
                .await;
            let _ = this.update(cx, |shell, cx| shell.finish_close(section, pane, cx));
        })
        .detach();
    }

    /// Panes that were not there at the last frame ease in.
    fn note_new_panes(&mut self, cx: &mut Context<Self>) {
        let now = pane_keys(&self.sections);
        let fresh: Vec<(u32, u32)> = now.difference(&self.known_panes).copied().collect();
        self.known_panes = now;
        self.begin_enter(fresh, cx);
    }

    /// Lets `panes` ease in, then draws them plainly again.
    fn begin_enter(&mut self, panes: Vec<(u32, u32)>, cx: &mut Context<Self>) {
        // With animations off a pane is simply there.
        if panes.is_empty() || !self.animations_on() {
            return;
        }
        self.entering.extend(panes.iter().copied());
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(
                    ui::PANE_ENTER_MS + ui::PANE_SETTLE_MS,
                ))
                .await;
            let _ = this.update(cx, |shell, cx| {
                for pane in &panes {
                    shell.entering.remove(pane);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn finish_close(&mut self, section: u32, pane: u32, cx: &mut Context<Self>) {
        self.closing.remove(&(section, pane));
        // Found by its id: the section may no longer be the active one.
        let Some(index) = self.sections.index_of(section) else {
            return;
        };
        if self.sections.close_pane(index, pane) {
            cx.notify();
        }
    }

    /// A pane tab dropped on a section tab moves its pane there, unless that
    /// section is full.
    fn drop_on_section(&mut self, drag: &DraggedTab, target: u32, cx: &mut Context<Self>) {
        // A pane that began to close during the drag stays to close.
        if self.closing.contains(&(drag.section, drag.pane)) {
            return;
        }
        // One of a kind that section has already: refused, said why.
        if drag.section != target && self.refuse_second_single(drag.kind, target, cx) {
            return;
        }
        let (Some(from), Some(to)) = (
            self.sections.index_of(drag.section),
            self.sections.index_of(target),
        ) else {
            return;
        };
        let space = self.space(to, cx);
        if let Some(moved) = self.sections.move_pane(from, drag.pane, to, &space) {
            // What the shell keeps for the pane follows it to its new id
            // before the next frame drops what no pane has: pages stay
            // loaded, notes stay open with their unsaved text. (The strip
            // motion's memory is only the active section's, which the
            // pane leaves or was never in: nothing to carry.)
            let (old, new) = ((drag.section, drag.pane), (target, moved));
            self.move_browsers(old, new);
            self.move_column_runs(old, new);
            self.move_notes(old, new);
            self.move_storyboards(old, new);
            self.move_clips(old, new);
            self.move_asset_views(old, new);
            self.move_posts(old, new);
            self.move_guides(old, new);
            cx.notify();
        }
    }

    /// A tab dropped on another pane of its section swaps the two panes.
    fn drop_on_pane(&mut self, drag: &DraggedTab, section: u32, pane: u32, cx: &mut Context<Self>) {
        if drag.section != section {
            // The section was switched from the keyboard during the drag.
            self.drop_on_section(drag, section, cx);
            return;
        }
        // Neither a closing pane nor one dragged as it began to close.
        if self.closing.contains(&(section, pane)) || self.closing.contains(&(section, drag.pane)) {
            return;
        }
        let active = self.sections.active_mut();
        if active.id == section && active.panes.swap(drag.pane, pane) {
            self.swap_browsers(section, drag.pane, pane);
            self.swap_column_runs(section, drag.pane, pane);
            self.swap_notes(section, drag.pane, pane);
            self.swap_storyboards(section, drag.pane, pane);
            self.swap_clips(section, drag.pane, pane);
            self.swap_asset_views(section, drag.pane, pane);
            self.strips.swap(section, drag.pane, pane);
            self.swap_posts(section, drag.pane, pane);
            self.swap_guides(section, drag.pane, pane);
            cx.notify();
        }
    }

    /// Two panes left one above the other across a wide area sit side by
    /// side instead (see `PaneTree::settle_pair`). The turned split starts
    /// even: its old sizes were heights. Both panes ease into their new
    /// places.
    fn settle_pair(&mut self, cx: &mut Context<Self>) {
        let space = self.space(self.sections.active_index(), cx);
        let section = self.sections.active_mut();
        if let Some(split) = section.panes.settle_pair(&space) {
            let id = section.id;
            let moved = section.panes.leaf_ids().into_iter().map(|pane| (id, pane)).collect();
            self.split_states.remove(&(id, split));
            self.begin_enter(moved, cx);
        }
    }

    /// Creates split states for the active section and drops the states of
    /// splits that no longer exist in any section, and what was measured in
    /// panes that are gone.
    fn sync_split_states(&mut self, cx: &mut Context<Self>) {
        let live: HashSet<(u32, u32)> = self
            .sections
            .items()
            .iter()
            .flat_map(|section| {
                let id = section.id;
                section.panes.split_ids().into_iter().map(move |split| (id, split))
            })
            .collect();
        self.split_states.retain(|key, _| live.contains(key));
        // What was measured in panes that are gone. `known_panes` is this
        // frame's set (`note_new_panes` ran first): no new set per frame.
        let panes = &self.known_panes;
        self.social_room.retain(|key, _| panes.contains(key));
        self.chooser_columns.retain(|key, _| panes.contains(key));

        let active = self.sections.active();
        for split in active.panes.split_ids() {
            self.split_states
                .entry((active.id, split))
                .or_insert_with(|| cx.new(|_| ResizableState::default()));
        }
    }
}

/// Every pane of every section, by (section id, pane id).
fn pane_keys(sections: &Sections) -> HashSet<(u32, u32)> {
    sections
        .items()
        .iter()
        .flat_map(|section| {
            let id = section.id;
            section.panes.leaf_ids().into_iter().map(move |pane| (id, pane))
        })
        .collect()
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.settle_pair(cx);
        self.note_new_panes(cx);
        self.sync_open_where(window, cx);
        self.sync_split_states(cx);
        self.sync_notes(window, cx);
        self.sync_storyboards(window, cx);
        self.sync_clips(window, cx);
        self.sync_guides(cx);
        self.sync_assets(window, cx);
        self.sync_posts(window, cx);
        self.sync_converter(cx);
        self.sync_graph(cx);
        self.sync_browsers(window, cx);
        self.sync_strips(cx);
        self.sync_motion(window, cx);
        // Every change notifies, so each one passes here; split and file
        // tree sizes from the last frame's layout are in by now. The first
        // frame only restored what was loaded: taken as saved.
        if std::mem::take(&mut self.first_frame) {
            self.mark_saved(cx);
        } else {
            self.save_if_changed(cx);
        }

        let scale = window.scale_factor();
        let active = self.sections.active();
        let shell = cx.entity().downgrade();
        let pane_tree = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.render_panes(active.id, active.panes.root(), scale, cx))
            // Measured rather than computed: the file tree can be resized,
            // the rail changes width, and the section row takes its share
            // first.
            .on_prepaint(move |bounds, _, cx| {
                let area = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                // A minimized window reports nothing useful; keep the last size.
                if area.0 > 0. && area.1 > 0. {
                    let _ = shell.update(cx, |shell, _| shell.pane_area = area);
                }
            });
        // Only half a gap above the panes: the cards' own half gaps make one
        // gap to the file tree and docks.
        let pane_column = v_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .min_w_0()
            .pt(ui::half_gap())
            .child(pane_tree);
        // The bottom dock sits under the panes, between the file tree and
        // the right dock.
        let bottom = self.dock_in_place(DockSide::Bottom, window, cx);
        let center = v_flex()
            .size_full()
            .min_w_0()
            .child(pane_column)
            .children(bottom)
            .into_any_element();
        // The file tree stays full height beside the panes and bottom dock.
        let main = if let Some(open) = self.tree_gliding() {
            self.render_tree_gliding(open, center, cx)
        } else if self.file_tree_visible {
            h_resizable("body")
                .with_state(&self.body_state)
                .with_handle_appearance(ui::gap_handle())
                .child(
                    resizable_panel()
                        .size(px(self.file_tree_width))
                        .size_range(px(ui::SIDEBAR_MIN_WIDTH)..px(ui::SIDEBAR_MAX_WIDTH))
                        // Keeps its width when a dock opens or the window
                        // resizes; the panes take the difference.
                        .fixed()
                        .child(self.render_sidebar(cx)),
                )
                .child(resizable_panel().child(center))
                .into_any_element()
        } else {
            center
        };
        let right = self.dock_in_place(DockSide::Right, window, cx);
        // Docks are global: the same whatever section shows.
        let workspace = h_flex()
            .size_full()
            .child(div().flex_1().min_w_0().h_full().child(main))
            .children(right)
            .on_drag_move::<DockDrag>(cx.listener(Self::drag_dock));

        v_flex()
            .size_full()
            .bg(ui::canvas(cx))
            .text_color(cx.theme().foreground)
            .children(self.web_tracker())
            .child(self.render_title_bar(cx))
            .child(self.render_section_row(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.render_nav(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_hidden()
                            .p(ui::half_gap())
                            .child(workspace),
                    ),
            )
            .child(self.render_status_bar(cx))
    }
}
