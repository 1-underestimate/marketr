//! The saved layout: what goes into `state.json` and how it comes back.
//!
//! Saving captures the model as plain data (`SavedState`) and writes it as
//! JSON with a schema version. Loading never fails: a part that is missing
//! or has the wrong shape takes its default, a pane showing a view this
//! version does not know is dropped (its sibling takes its place), a bad
//! split ratio becomes even, an index past the end becomes the first, and a
//! file from a newer version is read for the parts this version knows. Each
//! repair is reported as an `Issue`. Pure data with no file access (`store`
//! reads and writes the file), tested without a window.

use std::collections::{HashMap, HashSet};

use gpui_kit::component::ThemeMode;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::docks::{DockSide, Docks};
use crate::extensions::SavedExtension;
use crate::guide::Lang;
use crate::motion::Animations;
use crate::open_where;
use crate::panes::{MAX_PANES, Node, PaneKind, PaneTree, SplitAxis};
use crate::sections::{MAX_SECTIONS, Section, Sections};
use crate::social::Columns;
use crate::ui;

/// Raised when the file's shape changes in a way older readers would
/// misread.
pub const SCHEMA_VERSION: u32 = 1;

/// A split ratio outside this range is treated as broken and loads even;
/// saving holds ratios inside it, so what is written always loads.
const MIN_RATIO: f32 = 0.05;
const MAX_RATIO: f32 = 0.95;

/// A window larger than this in either direction is not a real window.
const MAX_WINDOW_EXTENT: f32 = 100_000.;

/// How the window was left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowMode {
    Windowed,
    Maximized,
    Fullscreen,
}

/// The window's place and size in logical pixels; for a maximized or full
/// screen window, the place it returns to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct SavedWindow {
    pub mode: WindowMode,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Everything saved, in the order it is written.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SavedState {
    pub version: u32,
    /// Position of the active section in `sections`.
    pub active_section: usize,
    pub nav_expanded: bool,
    /// Whether the navigation rail lists the views (it always lists Files
    /// and New Tab).
    pub rail_views: bool,
    /// Whether the section chips stretch across their row.
    pub sections_fill: bool,
    /// Whether Developer mode is on.
    pub developer_mode: bool,
    /// Whether a post asks first before it goes out by hand without a yes.
    pub posts_need_approval: bool,
    /// Whether every post on X gets a Clip button inside the page.
    pub post_clip_buttons: bool,
    /// Whether promoted posts on X are hidden.
    pub post_hide_ads: bool,
    /// Whether every post on X shows its engagement score.
    pub post_scores: bool,
    /// The orange theme that shows: `"dark"` or `"light"`.
    pub theme: ThemeMode,
    /// The language the reader chose for the guide: `"en"`, `"ja"`, or
    /// `null` to follow the system's.
    pub guide_language: Option<Lang>,
    /// Whether things move: `"system"` (as Windows says), `"on"` or `"off"`.
    pub animations: Animations,
    /// Most panes a section holds before a new view is refused (4 to 8).
    pub panes_per_section: usize,
    pub file_tree: SavedFileTree,
    pub docks: SavedDocks,
    pub window: Option<SavedWindow>,
    /// The folder the file tree opens; the file tree stage fills it in.
    pub workspace_folder: Option<String>,
    /// Site ids of the SNS columns, left to right.
    pub social_columns: Vec<String>,
    /// Where the columns each SNS Columns pane shows start.
    pub social_runs: Vec<SavedRun>,
    /// The notes open in each Notes pane that has any.
    pub open_notes: Vec<SavedNotes>,
    /// The pages open in each Browser pane.
    pub open_pages: Vec<SavedPages>,
    /// The user's extension folders (Developer mode), with their switches.
    /// Not written while the list is empty, so a file without extensions is
    /// the same as before the list existed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extensions: Vec<SavedExtension>,
    pub sections: Vec<SavedSection>,
}

/// The notes open in one Notes pane, as tabs from left to right.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SavedNotes {
    /// Ids of the section and the pane, as in `sections`.
    pub section: u32,
    pub pane: u32,
    /// Paths inside the workspace folder, with forward slashes.
    pub files: Vec<String>,
    /// Position in `files` of the note that shows.
    pub active: usize,
}

/// The columns one SNS Columns pane shows side by side, kept as the
/// first of them: a place in `social_columns`, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SavedRun {
    /// Ids of the section and the pane, as in `sections`.
    pub section: u32,
    pub pane: u32,
    pub first: usize,
}

/// The pages open in one Browser pane, as tabs from left to right.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SavedPages {
    pub section: u32,
    pub pane: u32,
    /// `http` and `https` addresses.
    pub urls: Vec<String>,
    /// Position in `urls` of the page that shows.
    pub active: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SavedFileTree {
    pub visible: bool,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SavedDocks {
    pub bottom: SavedDock,
    pub right: SavedDock,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SavedDock {
    pub visible: bool,
    pub size: f32,
    /// Id of the panel it shows.
    pub panel: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SavedSection {
    pub id: u32,
    pub name: String,
    /// Id of the focused pane.
    pub focused: u32,
    pub panes: SavedNode,
}

/// A pane (`{"pane": id, "view": "notes"}`) or a split of two nodes.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum SavedNode {
    Pane {
        pane: u32,
        view: String,
    },
    Split {
        split: SavedAxis,
        id: u32,
        /// Share of the length that `first` gets.
        ratio: f32,
        first: Box<SavedNode>,
        second: Box<SavedNode>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SavedAxis {
    Horizontal,
    Vertical,
}

/// A repair made while loading.
#[derive(Clone, Debug, PartialEq)]
pub enum Issue {
    /// Not JSON, or not an object: everything is default.
    Unreadable,
    /// Written by a newer version; only the parts this one knows are read.
    NewerVersion(u64),
    /// A part had the wrong shape and took its default.
    BadPart(&'static str),
    /// A pane showed a view this version does not know; it was dropped.
    UnknownView(String),
    /// A dock named a panel this version does not know; it shows its first.
    UnknownPanel(String),
    /// A section entry was dropped: bad shape, repeated id, or past the
    /// maximum. The number is its position in the file.
    DroppedSection(usize),
    /// A section had more than `MAX_PANES` panes; the rest were dropped.
    DroppedPane,
    /// A pane or split id was missing or repeated and got a new one.
    NewId,
    /// A split ratio was out of range and became even.
    BadRatio,
    /// An index pointed past the end; the first was used.
    OutOfRange(&'static str),
}

/// The layout the shell runs with.
pub struct Layout {
    pub sections: Sections,
    /// Share of each split's first child, by (section id, split id).
    pub ratios: HashMap<(u32, u32), f32>,
    pub nav_expanded: bool,
    /// Whether the rail lists the views; on unless the file says off.
    pub rail_views: bool,
    /// Whether the section chips stretch; `ui::SECTION_TABS_FILL` unless
    /// the file says otherwise.
    pub sections_fill: bool,
    /// Whether Developer mode is on.
    pub developer_mode: bool,
    /// Whether a post asks first before it goes out by hand without a
    /// yes; off unless the file says on.
    pub posts_need_approval: bool,
    /// Whether every post on X gets a Clip button inside the page; on
    /// unless the file says off.
    pub post_clip_buttons: bool,
    /// Whether promoted posts on X are hidden; on unless the file says
    /// off.
    pub post_hide_ads: bool,
    /// Whether every post on X shows its engagement score; on unless the
    /// file says off.
    pub post_scores: bool,
    /// The orange theme that shows; dark unless the file says light.
    pub theme: ThemeMode,
    /// The guide's language as the reader chose it; `None` (the system's)
    /// until they do.
    pub guide_language: Option<Lang>,
    /// Whether things move; as the system says until the file says else.
    pub animations: Animations,
    /// Most panes a section holds; `open_where::DEFAULT_PANE_LIMIT` until
    /// the file says else.
    pub panes_per_section: usize,
    pub file_tree_visible: bool,
    pub file_tree_width: f32,
    pub docks: Docks,
    pub window: Option<SavedWindow>,
    pub workspace_folder: Option<String>,
    /// The SNS columns: which sites, in what order.
    pub social: Columns,
    /// Where each SNS Columns pane's columns start. A pane missing here,
    /// or with a place past the last column, starts where the selected
    /// column is, as before runs were saved.
    pub social_runs: Vec<SavedRun>,
    /// The notes to open again, per Notes pane. They belong to
    /// `workspace_folder`: a start that opens another folder drops them.
    pub open_notes: Vec<SavedNotes>,
    /// The pages to open again, per Browser pane.
    pub open_pages: Vec<SavedPages>,
    /// The user's extension folders and their switches.
    pub extensions: Vec<SavedExtension>,
}

impl Default for Layout {
    /// What a first start shows.
    fn default() -> Self {
        Self {
            sections: Sections::defaults(),
            ratios: HashMap::new(),
            nav_expanded: false,
            rail_views: true,
            sections_fill: ui::SECTION_TABS_FILL,
            developer_mode: false,
            posts_need_approval: false,
            post_clip_buttons: true,
            post_hide_ads: true,
            post_scores: true,
            theme: ThemeMode::Dark,
            guide_language: None,
            animations: Animations::FollowSystem,
            panes_per_section: open_where::DEFAULT_PANE_LIMIT,
            file_tree_visible: true,
            file_tree_width: ui::SIDEBAR_WIDTH,
            docks: Docks::new(),
            window: None,
            workspace_folder: None,
            social: Columns::default(),
            social_runs: Vec::new(),
            open_notes: Vec::new(),
            open_pages: Vec::new(),
            extensions: Vec::new(),
        }
    }
}

#[cfg(test)]
impl Layout {
    /// This layout as it would be saved, with its own ratios. The shell
    /// captures through `LayoutView` instead, with live split sizes.
    pub fn capture(&self) -> SavedState {
        let ratio = |section: u32, split: u32| self.ratios.get(&(section, split)).copied();
        capture(&LayoutView {
            sections: &self.sections,
            ratio: &ratio,
            nav_expanded: self.nav_expanded,
            rail_views: self.rail_views,
            sections_fill: self.sections_fill,
            developer_mode: self.developer_mode,
            posts_need_approval: self.posts_need_approval,
            post_clip_buttons: self.post_clip_buttons,
            post_hide_ads: self.post_hide_ads,
            post_scores: self.post_scores,
            theme: self.theme,
            guide_language: self.guide_language,
            animations: self.animations,
            panes_per_section: self.panes_per_section,
            file_tree_visible: self.file_tree_visible,
            file_tree_width: self.file_tree_width,
            docks: &self.docks,
            window: self.window,
            workspace_folder: self.workspace_folder.as_deref(),
            social: &self.social,
            social_runs: self.social_runs.clone(),
            open_notes: self.open_notes.clone(),
            open_pages: self.open_pages.clone(),
            extensions: self.extensions.clone(),
        })
    }
}

/// The live layout, borrowed from where it is kept, for `capture`.
pub struct LayoutView<'a> {
    pub sections: &'a Sections,
    /// Share of a split's first child, by (section id, split id); `None`
    /// saves it even.
    pub ratio: &'a dyn Fn(u32, u32) -> Option<f32>,
    pub nav_expanded: bool,
    /// Whether the rail lists the views.
    pub rail_views: bool,
    /// Whether the section chips stretch across their row.
    pub sections_fill: bool,
    /// Whether Developer mode is on.
    pub developer_mode: bool,
    /// Whether a post asks first before it goes out without a yes.
    pub posts_need_approval: bool,
    /// Whether every post on X gets a Clip button inside the page.
    pub post_clip_buttons: bool,
    /// Whether promoted posts on X are hidden.
    pub post_hide_ads: bool,
    /// Whether every post on X shows its engagement score.
    pub post_scores: bool,
    pub theme: ThemeMode,
    /// The guide's language as the reader chose it.
    pub guide_language: Option<Lang>,
    pub animations: Animations,
    /// Most panes a section holds.
    pub panes_per_section: usize,
    pub file_tree_visible: bool,
    pub file_tree_width: f32,
    pub docks: &'a Docks,
    pub window: Option<SavedWindow>,
    pub workspace_folder: Option<&'a str>,
    pub social: &'a Columns,
    pub social_runs: Vec<SavedRun>,
    pub open_notes: Vec<SavedNotes>,
    pub open_pages: Vec<SavedPages>,
    pub extensions: Vec<SavedExtension>,
}

/// The layout as it is saved. Sizes are rounded so that a value that only
/// jitters by a fraction of a pixel does not count as a change.
pub fn capture(view: &LayoutView) -> SavedState {
    let sections = view
        .sections
        .items()
        .iter()
        .map(|section| SavedSection {
            id: section.id,
            name: section.name.clone(),
            focused: section.panes.focused(),
            panes: capture_node(section.id, section.panes.root(), view.ratio),
        })
        .collect();
    let dock = |side: DockSide| {
        let dock = view.docks.dock(side);
        SavedDock {
            visible: dock.is_visible(),
            size: round_size(dock.size()),
            panel: dock.active().map_or("", |panel| panel.id).to_string(),
        }
    };
    SavedState {
        version: SCHEMA_VERSION,
        active_section: view.sections.active_index(),
        nav_expanded: view.nav_expanded,
        rail_views: view.rail_views,
        sections_fill: view.sections_fill,
        developer_mode: view.developer_mode,
        posts_need_approval: view.posts_need_approval,
        post_clip_buttons: view.post_clip_buttons,
        post_hide_ads: view.post_hide_ads,
        post_scores: view.post_scores,
        theme: view.theme,
        guide_language: view.guide_language,
        animations: view.animations,
        panes_per_section: open_where::clamp_limit(view.panes_per_section),
        file_tree: SavedFileTree {
            visible: view.file_tree_visible,
            width: round_size(view.file_tree_width),
        },
        docks: SavedDocks {
            bottom: dock(DockSide::Bottom),
            right: dock(DockSide::Right),
        },
        window: view.window.map(|window| SavedWindow {
            x: round_size(window.x),
            y: round_size(window.y),
            width: round_size(window.width),
            height: round_size(window.height),
            ..window
        }),
        workspace_folder: view.workspace_folder.map(str::to_string),
        social_columns: view
            .social
            .site_ids()
            .into_iter()
            .map(str::to_string)
            .collect(),
        social_runs: view.social_runs.clone(),
        open_notes: view.open_notes.clone(),
        open_pages: view.open_pages.clone(),
        extensions: view.extensions.clone(),
        sections,
    }
}

fn capture_node(section: u32, node: &Node, ratio: &dyn Fn(u32, u32) -> Option<f32>) -> SavedNode {
    match node {
        Node::Leaf { id, kind } => SavedNode::Pane {
            pane: *id,
            view: kind.id().to_string(),
        },
        Node::Split {
            id,
            axis,
            first,
            second,
        } => SavedNode::Split {
            split: match axis {
                SplitAxis::Horizontal => SavedAxis::Horizontal,
                SplitAxis::Vertical => SavedAxis::Vertical,
            },
            id: *id,
            ratio: ratio(section, *id)
                .filter(|ratio| ratio.is_finite())
                .map_or(0.5, |ratio| round_ratio(ratio.clamp(MIN_RATIO, MAX_RATIO))),
            first: Box::new(capture_node(section, first, ratio)),
            second: Box::new(capture_node(section, second, ratio)),
        },
    }
}

/// Tenths of a pixel.
fn round_size(value: f32) -> f32 {
    (value * 10.).round() / 10.
}

/// Four decimals: a tenth of a pixel on a 1000px split.
fn round_ratio(value: f32) -> f32 {
    (value * 10_000.).round() / 10_000.
}

/// The text written to the file.
pub fn to_json(state: &SavedState) -> String {
    // Plain data with string keys; serializing it cannot fail.
    serde_json::to_string_pretty(state).unwrap_or_default()
}

/// A loaded layout and the repairs loading made.
pub struct Restored {
    pub layout: Layout,
    pub issues: Vec<Issue>,
}

impl Default for Restored {
    fn default() -> Self {
        Self {
            layout: Layout::default(),
            issues: Vec::new(),
        }
    }
}

/// Reads a saved layout. Never fails; see the module comment.
pub fn parse(text: &str) -> Restored {
    let mut issues = Vec::new();
    let value: Option<Value> = serde_json::from_str(text).ok();
    let Some(root) = value.as_ref().and_then(Value::as_object) else {
        return Restored {
            layout: Layout::default(),
            issues: vec![Issue::Unreadable],
        };
    };
    match root.get("version").map(Value::as_u64) {
        Some(Some(version)) if version > u64::from(SCHEMA_VERSION) => {
            issues.push(Issue::NewerVersion(version));
        }
        Some(Some(_)) => {}
        _ => issues.push(Issue::BadPart("version")),
    }

    let mut layout = Layout::default();
    let mut ratios = HashMap::new();
    if let Some(sections) = parse_sections(root, &mut ratios, &mut issues) {
        layout.sections = sections;
        layout.ratios = ratios;
    }
    layout.nav_expanded = bool_at(root, "nav_expanded", false, &mut issues);
    layout.rail_views = bool_at(root, "rail_views", true, &mut issues);
    layout.sections_fill = bool_at(root, "sections_fill", ui::SECTION_TABS_FILL, &mut issues);
    layout.developer_mode = bool_at(root, "developer_mode", false, &mut issues);
    layout.posts_need_approval = bool_at(root, "posts_need_approval", false, &mut issues);
    layout.post_clip_buttons = bool_at(root, "post_clip_buttons", true, &mut issues);
    layout.post_hide_ads = bool_at(root, "post_hide_ads", true, &mut issues);
    layout.post_scores = bool_at(root, "post_scores", true, &mut issues);
    // Missing is dark; a name this version does not know is dark too.
    if let Some(value) = root.get("theme") {
        match value.as_str().and_then(ui::theme_mode_named) {
            Some(mode) => layout.theme = mode,
            None => issues.push(Issue::BadPart("theme")),
        }
    }
    // Missing or null: the system's, until the reader chooses.
    match root.get("guide_language") {
        None | Some(Value::Null) => {}
        Some(value) => match value.as_str().and_then(Lang::from_id) {
            Some(lang) => layout.guide_language = Some(lang),
            None => issues.push(Issue::BadPart("guide_language")),
        },
    }
    // Missing: as the system says; a name this version does not know too.
    if let Some(value) = root.get("animations") {
        match value.as_str().and_then(Animations::from_id) {
            Some(choice) => layout.animations = choice,
            None => issues.push(Issue::BadPart("animations")),
        }
    }
    // Missing: the default; a number out of range comes into it.
    if let Some(value) = root.get("panes_per_section") {
        match value.as_u64().and_then(|count| usize::try_from(count).ok()) {
            Some(count) => layout.panes_per_section = open_where::clamp_limit(count),
            None => issues.push(Issue::BadPart("panes_per_section")),
        }
    }
    if let Some(tree) = object_at(root, "file_tree", &mut issues) {
        layout.file_tree_visible = bool_at(tree, "visible", true, &mut issues);
        layout.file_tree_width = number_at(tree, "width", &mut issues)
            .map_or(ui::SIDEBAR_WIDTH, |width| {
                width.clamp(ui::SIDEBAR_MIN_WIDTH, ui::SIDEBAR_MAX_WIDTH)
            });
    }
    if let Some(docks) = object_at(root, "docks", &mut issues) {
        for side in DockSide::ALL {
            if let Some(saved) = object_at(docks, side.id(), &mut issues) {
                parse_dock(saved, layout.docks.dock_mut(side), &mut issues);
            }
        }
    }
    layout.window = parse_window(root.get("window"), &mut issues);
    layout.workspace_folder = match root.get("workspace_folder") {
        None | Some(Value::Null) => None,
        Some(Value::String(folder)) => Some(folder.clone()),
        Some(_) => {
            issues.push(Issue::BadPart("workspace_folder"));
            None
        }
    };
    // Missing: a first start, with the default columns. An empty list is
    // the user's own choice and stays empty. Unknown sites are skipped.
    match root.get("social_columns") {
        None => {}
        Some(Value::Array(ids)) => {
            layout.social = Columns::from_site_ids(ids.iter().filter_map(Value::as_str));
        }
        Some(_) => issues.push(Issue::BadPart("social_columns")),
    }
    // Missing (a file from before runs were saved): every pane starts where
    // the selected column is, as it did then.
    match root.get("social_runs") {
        None => {}
        Some(Value::Array(entries)) => {
            layout.social_runs = entries.iter().filter_map(parse_social_run).collect();
        }
        Some(_) => issues.push(Issue::BadPart("social_runs")),
    }
    match root.get("open_notes") {
        None => {}
        Some(Value::Array(entries)) => {
            layout.open_notes = entries.iter().filter_map(parse_open_notes).collect();
        }
        Some(_) => issues.push(Issue::BadPart("open_notes")),
    }
    match root.get("open_pages") {
        None => {}
        Some(Value::Array(entries)) => {
            layout.open_pages = entries.iter().filter_map(parse_open_pages).collect();
        }
        Some(_) => issues.push(Issue::BadPart("open_pages")),
    }
    match root.get("extensions") {
        None => {}
        Some(Value::Array(entries)) => {
            layout.extensions = entries.iter().filter_map(parse_extension).collect();
        }
        Some(_) => issues.push(Issue::BadPart("extensions")),
    }
    Restored { layout, issues }
}

/// One SNS Columns pane's run. An entry of the wrong shape, or with a place
/// no column can have, is skipped: the pane starts where the selected
/// column is. Whether the pane exists, and a place past the last column of
/// fewer, is the shell's to check.
fn parse_social_run(value: &Value) -> Option<SavedRun> {
    let object = value.as_object()?;
    let id = |key: &str| object.get(key)?.as_u64().and_then(|id| u32::try_from(id).ok());
    let first = object
        .get("first")?
        .as_u64()
        .filter(|first| *first < crate::social::MAX_COLUMNS as u64)?;
    Some(SavedRun {
        section: id("section")?,
        pane: id("pane")?,
        first: first as usize,
    })
}

/// One extension folder. An entry of the wrong shape, or whose folder is not
/// a full path, is skipped. A missing switch is off: nothing runs that the
/// user did not switch on.
fn parse_extension(value: &Value) -> Option<SavedExtension> {
    let object = value.as_object()?;
    let folder = object.get("folder")?.as_str()?;
    if folder.is_empty() || folder.chars().any(char::is_control) || !std::path::Path::new(folder).is_absolute() {
        return None;
    }
    let on = object.get("on").and_then(Value::as_bool).unwrap_or(false);
    Some(SavedExtension {
        folder: folder.to_string(),
        on,
    })
}

/// One pane's open notes. An entry of the wrong shape, or without a usable
/// file, is skipped: the pane just opens empty. Whether the pane and the
/// files still exist is the shell's to check when it opens them.
fn parse_open_notes(value: &Value) -> Option<SavedNotes> {
    let object = value.as_object()?;
    let id = |key: &str| object.get(key)?.as_u64().and_then(|id| u32::try_from(id).ok());
    let files: Vec<String> = object
        .get("files")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        // Inside the folder only: no absolute path, no way up.
        .filter(|file| {
            !file.is_empty()
                && !file.starts_with('/')
                && !file.contains('\\')
                && !file.contains(':')
                && file.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
        })
        .map(str::to_string)
        .collect();
    if files.is_empty() {
        return None;
    }
    let active = object
        .get("active")
        .and_then(Value::as_u64)
        .map_or(0, |active| active as usize)
        .min(files.len() - 1);
    Some(SavedNotes {
        section: id("section")?,
        pane: id("pane")?,
        files,
        active,
    })
}

/// One pane's open pages. Only web addresses are kept: the file is the
/// user's, but nothing in it may make a browser open anything else.
fn parse_open_pages(value: &Value) -> Option<SavedPages> {
    let object = value.as_object()?;
    let id = |key: &str| object.get(key)?.as_u64().and_then(|id| u32::try_from(id).ok());
    let urls: Vec<String> = object
        .get("urls")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .filter(|url| {
            let lower = url.to_ascii_lowercase();
            (lower.starts_with("https://") || lower.starts_with("http://"))
                && !url.chars().any(|c| c.is_control() || c.is_whitespace())
        })
        .map(str::to_string)
        .collect();
    if urls.is_empty() {
        return None;
    }
    let active = object
        .get("active")
        .and_then(Value::as_u64)
        .map_or(0, |active| active as usize)
        .min(urls.len() - 1);
    Some(SavedPages {
        section: id("section")?,
        pane: id("pane")?,
        urls,
        active,
    })
}

/// The object at `key`. Missing is fine (`None`, no issue); anything but an
/// object is reported.
fn object_at<'a>(
    map: &'a Map<String, Value>,
    key: &'static str,
    issues: &mut Vec<Issue>,
) -> Option<&'a Map<String, Value>> {
    let value = map.get(key)?;
    let object = value.as_object();
    if object.is_none() {
        issues.push(Issue::BadPart(key));
    }
    object
}

fn bool_at(
    map: &Map<String, Value>,
    key: &'static str,
    default: bool,
    issues: &mut Vec<Issue>,
) -> bool {
    match map.get(key) {
        None => default,
        Some(Value::Bool(value)) => *value,
        Some(_) => {
            issues.push(Issue::BadPart(key));
            default
        }
    }
}

/// A finite number at `key`; missing gives `None` quietly, anything else
/// is reported.
fn number_at(map: &Map<String, Value>, key: &'static str, issues: &mut Vec<Issue>) -> Option<f32> {
    let value = map.get(key)?;
    let number = value
        .as_f64()
        .map(|number| number as f32)
        .filter(|number| number.is_finite());
    if number.is_none() {
        issues.push(Issue::BadPart(key));
    }
    number
}

fn id_of(value: Option<&Value>) -> Option<u32> {
    value
        .and_then(Value::as_u64)
        .and_then(|id| u32::try_from(id).ok())
        .filter(|id| *id > 0)
}

fn parse_sections(
    root: &Map<String, Value>,
    ratios: &mut HashMap<(u32, u32), f32>,
    issues: &mut Vec<Issue>,
) -> Option<Sections> {
    let list = match root.get("sections") {
        None => return None,
        Some(Value::Array(list)) => list,
        Some(_) => {
            issues.push(Issue::BadPart("sections"));
            return None;
        }
    };
    let mut items = Vec::new();
    let mut ids = HashSet::new();
    for (index, entry) in list.iter().enumerate() {
        let object = entry.as_object();
        let id = object.and_then(|object| id_of(object.get("id")));
        let (Some(object), Some(id)) = (object, id) else {
            issues.push(Issue::DroppedSection(index));
            continue;
        };
        if items.len() >= MAX_SECTIONS || !ids.insert(id) {
            issues.push(Issue::DroppedSection(index));
            continue;
        }
        let name = match object.get("name").and_then(Value::as_str).map(str::trim) {
            Some(name) if !name.is_empty() => name.to_string(),
            _ => {
                issues.push(Issue::BadPart("section name"));
                format!("Section {}", items.len() + 1)
            }
        };
        let mut tree = TreeReader::new(object.get("panes"));
        let root = object
            .get("panes")
            .and_then(|panes| tree.node(panes, issues))
            .and_then(keep_first_blank)
            .unwrap_or_else(|| Node::Leaf {
                id: tree.fresh_id(),
                kind: PaneKind::Welcome,
            });
        if tree.new_ids {
            issues.push(Issue::NewId);
        }
        let focused = id_of(object.get("focused")).unwrap_or(0);
        for (split, ratio) in tree.ratios {
            ratios.insert((id, split), ratio);
        }
        items.push(Section {
            id,
            name,
            panes: PaneTree::restore(root, focused),
        });
    }
    let active = match root.get("active_section") {
        None => 0,
        Some(value) => match value.as_u64() {
            Some(active) if (active as usize) < items.len() => active as usize,
            _ => {
                issues.push(Issue::OutOfRange("active_section"));
                0
            }
        },
    };
    let sections = Sections::restore(items, active);
    if sections.is_none() {
        issues.push(Issue::BadPart("sections"));
    }
    sections
}

/// Rebuilds one section's pane tree from its saved nodes.
struct TreeReader {
    /// Ids taken so far; a repeated or missing id gets a fresh one.
    taken: HashSet<u32>,
    next_fresh: u32,
    new_ids: bool,
    /// Panes kept so far; past `MAX_PANES` the rest are dropped.
    leaves: usize,
    ratios: Vec<(u32, f32)>,
}

impl TreeReader {
    fn new(root: Option<&Value>) -> Self {
        Self {
            taken: HashSet::new(),
            next_fresh: root.map_or(0, largest_id).saturating_add(1),
            new_ids: false,
            leaves: 0,
            ratios: Vec::new(),
        }
    }

    fn fresh_id(&mut self) -> u32 {
        let id = self.next_fresh;
        self.next_fresh = self.next_fresh.saturating_add(1);
        self.taken.insert(id);
        id
    }

    /// `id` if it is usable and not taken, else a fresh one.
    fn claim(&mut self, id: Option<u32>) -> u32 {
        match id {
            Some(id) if self.taken.insert(id) => id,
            _ => {
                self.new_ids = true;
                self.fresh_id()
            }
        }
    }

    fn node(&mut self, value: &Value, issues: &mut Vec<Issue>) -> Option<Node> {
        let Some(object) = value.as_object() else {
            issues.push(Issue::BadPart("pane"));
            return None;
        };
        if let Some(view) = object.get("view") {
            let Some(kind) = view.as_str().and_then(PaneKind::from_id) else {
                issues.push(Issue::UnknownView(match view {
                    Value::String(view) => view.clone(),
                    other => other.to_string(),
                }));
                return None;
            };
            if self.leaves >= MAX_PANES {
                issues.push(Issue::DroppedPane);
                return None;
            }
            self.leaves += 1;
            let id = self.claim(id_of(object.get("pane")));
            return Some(Node::Leaf { id, kind });
        }
        let Some(axis) = object.get("split") else {
            issues.push(Issue::BadPart("pane"));
            return None;
        };
        let axis = match axis.as_str() {
            Some("horizontal") => SplitAxis::Horizontal,
            Some("vertical") => SplitAxis::Vertical,
            _ => {
                issues.push(Issue::BadPart("split"));
                SplitAxis::Horizontal
            }
        };
        let mut child = |key: &str, issues: &mut Vec<Issue>| match object.get(key) {
            Some(value) => self.node(value, issues),
            None => {
                issues.push(Issue::BadPart("split"));
                None
            }
        };
        let first = child("first", issues);
        let second = child("second", issues);
        match (first, second) {
            (Some(first), Some(second)) => {
                let id = self.claim(id_of(object.get("id")));
                let ratio = match object.get("ratio") {
                    None => 0.5,
                    Some(value) => match value.as_f64().map(|ratio| ratio as f32) {
                        Some(ratio) if ratio >= MIN_RATIO && ratio <= MAX_RATIO => ratio,
                        _ => {
                            issues.push(Issue::BadRatio);
                            0.5
                        }
                    },
                };
                self.ratios.push((id, ratio));
                Some(Node::Split {
                    id,
                    axis,
                    first: Box::new(first),
                    second: Box::new(second),
                })
            }
            // A split that lost a child is replaced by the other one.
            (Some(only), None) | (None, Some(only)) => Some(only),
            (None, None) => None,
        }
    }
}

/// The largest pane or split id written anywhere under `value`.
fn largest_id(value: &Value) -> u32 {
    let Some(object) = value.as_object() else {
        return 0;
    };
    let own = ["pane", "id"]
        .into_iter()
        .filter_map(|key| id_of(object.get(key)))
        .max()
        .unwrap_or(0);
    ["first", "second"]
        .into_iter()
        .filter_map(|key| object.get(key))
        .map(largest_id)
        .fold(own, u32::max)
}

/// A section holds at most one empty tab: the first one in reading order is
/// kept, and any further one is dropped (its sibling takes its place). The
/// first leaf always stays, so the result is never `None` for a real tree.
fn keep_first_blank(root: Node) -> Option<Node> {
    /// `kept`: whether an empty tab was kept already, earlier in the tree.
    fn strip(node: Node, kept: &mut bool) -> Option<Node> {
        match node {
            leaf @ Node::Leaf {
                kind: PaneKind::Welcome,
                ..
            } => {
                if *kept {
                    return None;
                }
                *kept = true;
                Some(leaf)
            }
            leaf @ Node::Leaf { .. } => Some(leaf),
            Node::Split {
                id,
                axis,
                first,
                second,
            } => {
                let first = strip(*first, kept);
                let second = strip(*second, kept);
                match (first, second) {
                    (Some(first), Some(second)) => Some(Node::Split {
                        id,
                        axis,
                        first: Box::new(first),
                        second: Box::new(second),
                    }),
                    (Some(only), None) | (None, Some(only)) => Some(only),
                    (None, None) => None,
                }
            }
        }
    }
    strip(root, &mut false)
}

fn parse_dock(saved: &Map<String, Value>, dock: &mut crate::docks::Dock, issues: &mut Vec<Issue>) {
    dock.set_visible(bool_at(saved, "visible", false, issues));
    if let Some(size) = number_at(saved, "size", issues) {
        dock.set_size(size);
    }
    match saved.get("panel") {
        None => {}
        Some(Value::String(id)) => {
            if !dock.select(id) {
                issues.push(Issue::UnknownPanel(id.clone()));
            }
        }
        Some(other) => issues.push(Issue::UnknownPanel(other.to_string())),
    }
}

fn parse_window(value: Option<&Value>, issues: &mut Vec<Issue>) -> Option<SavedWindow> {
    let object = match value? {
        Value::Null => return None,
        Value::Object(object) => object,
        _ => {
            issues.push(Issue::BadPart("window"));
            return None;
        }
    };
    let mode = match object.get("mode").and_then(Value::as_str) {
        Some("maximized") => WindowMode::Maximized,
        Some("fullscreen") => WindowMode::Fullscreen,
        Some("windowed") | None => WindowMode::Windowed,
        Some(_) => {
            issues.push(Issue::BadPart("window"));
            WindowMode::Windowed
        }
    };
    let mut part = |key: &'static str| number_at(object, key, issues);
    let (Some(x), Some(y), Some(width), Some(height)) =
        (part("x"), part("y"), part("width"), part("height"))
    else {
        issues.push(Issue::BadPart("window"));
        return None;
    };
    if width > MAX_WINDOW_EXTENT
        || height > MAX_WINDOW_EXTENT
        || x.abs() > MAX_WINDOW_EXTENT
        || y.abs() > MAX_WINDOW_EXTENT
    {
        issues.push(Issue::BadPart("window"));
        return None;
    }
    Some(SavedWindow {
        mode,
        x,
        y,
        width: width.max(ui::WINDOW_MIN_WIDTH),
        height: height.max(ui::WINDOW_MIN_HEIGHT),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::Space;

    fn kinds(section: &Section) -> Vec<PaneKind> {
        section
            .panes
            .leaf_ids()
            .into_iter()
            .filter_map(|id| section.panes.kind_of(id))
            .collect()
    }

    /// Saved, written, read back and saved again.
    fn round_trip(layout: &Layout) -> (SavedState, Restored) {
        let saved = layout.capture();
        let restored = parse(&to_json(&saved));
        (saved, restored)
    }

    /// Everything differs from the defaults.
    fn changed_layout() -> Layout {
        let mut layout = Layout::default();
        let sections = &mut layout.sections;
        sections.switch_to(1);
        let space = Space::even((2400., 1600.));
        sections
            .active_mut()
            .panes
            .open_in(PaneKind::Converter, &space);
        sections.add();
        sections.active_mut().name = "Launch".to_string();
        sections
            .active_mut()
            .panes
            .open(PaneKind::Browser, (1200., 800.));
        sections
            .active_mut()
            .panes
            .open(PaneKind::Social, (1200., 800.));
        assert!(sections.remove(0));
        sections.switch_to(2);
        for section in sections.items() {
            for (n, split) in section.panes.split_ids().into_iter().enumerate() {
                layout
                    .ratios
                    .insert((section.id, split), 0.3 + n as f32 * 0.1);
            }
        }
        layout.nav_expanded = true;
        layout.rail_views = false;
        layout.sections_fill = !ui::SECTION_TABS_FILL;
        layout.developer_mode = true;
        layout.theme = ThemeMode::Light;
        layout.guide_language = Some(Lang::Ja);
        layout.animations = Animations::Off;
        layout.panes_per_section = 4;
        layout.file_tree_visible = false;
        layout.file_tree_width = 300.;
        layout.docks.show_panel("collab");
        layout.docks.dock_mut(DockSide::Right).set_size(410.);
        layout.docks.dock_mut(DockSide::Bottom).select("log");
        layout.docks.dock_mut(DockSide::Bottom).set_size(300.);
        layout.window = Some(SavedWindow {
            mode: WindowMode::Maximized,
            x: -1200.,
            y: 40.,
            width: 1600.,
            height: 1000.,
        });
        layout.workspace_folder = Some("C:/Users/me/vault".to_string());
        layout.social = Columns::from_site_ids(["x", "threads", "x"]);
        layout.social_runs = vec![SavedRun {
            section: 4,
            pane: 2,
            first: 1,
        }];
        layout.open_notes = vec![SavedNotes {
            section: 1,
            pane: 2,
            files: vec!["notes/plan.md".to_string(), "日本語.md".to_string()],
            active: 1,
        }];
        layout.open_pages = vec![SavedPages {
            section: 4,
            pane: 1,
            urls: vec!["https://example.com/".to_string()],
            active: 0,
        }];
        layout
    }

    #[test]
    fn open_pages_load_back_as_web_addresses_only() {
        let text = r#"{"version":1,"open_pages":[
            {"section":4,"pane":1,"urls":["https://example.com/a?b=c","file:///C:/x","javascript:alert(1)","HTTP://Example.org/","https://bad url/"],"active":1},
            {"section":4,"pane":2,"urls":["about:blank"]},
            {"section":4,"urls":["https://example.com/"]}]}"#;
        let restored = parse(text);
        assert_eq!(restored.issues, vec![]);
        assert_eq!(
            restored.layout.open_pages,
            vec![SavedPages {
                section: 4,
                pane: 1,
                urls: vec!["https://example.com/a?b=c".to_string(), "HTTP://Example.org/".to_string()],
                active: 1,
            }]
        );
        let bad = parse("{\"version\":1,\"open_pages\":7}");
        assert_eq!(bad.issues, vec![Issue::BadPart("open_pages")]);
    }

    #[test]
    fn open_notes_load_back_and_unusable_entries_are_skipped() {
        let text = r#"{"version":1,"open_notes":[
            {"section":1,"pane":2,"files":["a.md","notes/b.md"],"active":9},
            {"section":1,"pane":3,"files":["../outside.md","C:/abs.md","/root.md","a//b.md",7]},
            {"section":"x","pane":2,"files":["a.md"]},
            {"pane":2,"files":["a.md"]},
            "nonsense"]}"#;
        let restored = parse(text);
        assert_eq!(restored.issues, vec![]);
        assert_eq!(
            restored.layout.open_notes,
            vec![SavedNotes {
                section: 1,
                pane: 2,
                files: vec!["a.md".to_string(), "notes/b.md".to_string()],
                // Past the end: the last note.
                active: 1,
            }]
        );
        assert!(parse("{\"version\":1}").layout.open_notes.is_empty());
        let bad = parse("{\"version\":1,\"open_notes\":{}}");
        assert_eq!(bad.issues, vec![Issue::BadPart("open_notes")]);
    }

    #[test]
    fn the_sns_columns_load_back_and_bad_ones_are_repaired() {
        // Missing: the default columns. Empty: the user closed them all.
        assert_eq!(parse("{\"version\":1}").layout.social, Columns::default());
        let empty = parse("{\"version\":1,\"social_columns\":[]}");
        assert!(empty.layout.social.items().is_empty());
        assert_eq!(empty.issues, vec![]);
        // Unknown sites and entries that are not text are skipped.
        let mixed = parse("{\"version\":1,\"social_columns\":[\"tiktok\",\"gone\",7,\"x\"]}");
        assert_eq!(mixed.layout.social.site_ids(), ["tiktok", "x"]);
        let bad = parse("{\"version\":1,\"social_columns\":\"x\"}");
        assert_eq!(bad.layout.social, Columns::default());
        assert_eq!(bad.issues, vec![Issue::BadPart("social_columns")]);
    }

    #[test]
    fn the_sns_runs_load_back_and_unusable_entries_are_skipped() {
        let text = r#"{"version":1,"social_columns":["x","tiktok","threads","youtube"],"social_runs":[
            {"section":1,"pane":2,"first":2},
            {"section":4,"pane":7,"first":0,"future_field":true},
            {"section":1,"pane":3,"first":6},
            {"section":1,"pane":4,"first":-1},
            {"section":1,"pane":5,"first":"2"},
            {"section":1,"first":1},
            {"section":99999999999,"pane":1,"first":1},
            "nonsense"]}"#;
        let restored = parse(text);
        assert_eq!(restored.issues, vec![]);
        assert_eq!(
            restored.layout.social_runs,
            vec![
                SavedRun {
                    section: 1,
                    pane: 2,
                    first: 2
                },
                SavedRun {
                    section: 4,
                    pane: 7,
                    first: 0
                },
            ]
        );
        // Not a list: none, and reported; the columns load all the same.
        let bad = parse(r#"{"version":1,"social_columns":["x"],"social_runs":{"first":1}}"#);
        assert!(bad.layout.social_runs.is_empty());
        assert_eq!(bad.layout.social.site_ids(), ["x"]);
        assert_eq!(bad.issues, vec![Issue::BadPart("social_runs")]);
        // Written under its own name, each run as its section, pane and
        // first column.
        let mut layout = Layout::default();
        layout.social_runs = vec![SavedRun {
            section: 1,
            pane: 2,
            first: 3,
        }];
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["social_runs"], serde_json::json!([{ "section": 1, "pane": 2, "first": 3 }]));
    }

    #[test]
    fn a_layout_saved_before_runs_were_kept_loads_as_before() {
        // What v0.3.50 wrote: the columns, and no runs.
        let text = r#"{"version":1,"active_section":0,"social_columns":["instagram","x","tiktok","threads"],
            "sections":[{"id":1,"name":"Social","focused":2,"panes":{"pane":2,"view":"social"}}]}"#;
        let restored = parse(text);
        assert_eq!(restored.issues, vec![]);
        assert!(restored.layout.social_runs.is_empty());
        assert_eq!(restored.layout.social.site_ids(), ["instagram", "x", "tiktok", "threads"]);
        assert_eq!(kinds(restored.layout.sections.active()), [PaneKind::Social]);
        // The runs change nothing else that loads: with them or without,
        // the rest comes back the same. (An older build passes over the
        // part it does not know, as `a_newer_version_is_read_...` shows.)
        let mut value: Value = serde_json::from_str(&to_json(&changed_layout().capture())).unwrap();
        let runs = value.as_object_mut().unwrap().remove("social_runs").unwrap();
        let without = parse(&value.to_string());
        value["social_runs"] = runs;
        let with = parse(&value.to_string());
        assert_eq!(with.issues, without.issues);
        let mut expected = without.layout.capture();
        expected.social_runs = changed_layout().social_runs;
        assert_eq!(with.layout.capture(), expected);
    }

    #[test]
    fn a_saved_default_layout_loads_back_equal() {
        let layout = Layout::default();
        let (saved, restored) = round_trip(&layout);
        assert_eq!(restored.issues, vec![]);
        assert_eq!(restored.layout.capture(), saved);
        // The model itself, not only its saved form.
        let back = &restored.layout;
        for (a, b) in back.sections.items().iter().zip(layout.sections.items()) {
            assert_eq!(
                (a.id, &a.name, a.panes.root()),
                (b.id, &b.name, b.panes.root())
            );
            assert_eq!(a.panes.focused(), b.panes.focused());
        }
        assert_eq!(back.sections.len(), layout.sections.len());
        assert_eq!(back.docks, layout.docks);
        assert_eq!(saved.version, SCHEMA_VERSION);
    }

    #[test]
    fn a_changed_layout_round_trips() {
        let layout = changed_layout();
        let (saved, restored) = round_trip(&layout);
        assert_eq!(restored.issues, vec![]);
        assert_eq!(restored.layout.capture(), saved);

        let back = &restored.layout;
        assert_eq!(back.sections.active_index(), 2);
        let names: Vec<&str> = back
            .sections
            .items()
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, ["Story", "Contents", "Research", "Launch"]);
        assert_eq!(
            kinds(&back.sections.items()[3]),
            [PaneKind::Browser, PaneKind::Social]
        );
        assert!(kinds(&back.sections.items()[0]).contains(&PaneKind::Converter));
        assert_eq!(back.ratios, layout.ratios);
        assert!(back.nav_expanded && !back.file_tree_visible);
        assert!(back.developer_mode);
        // Off unless the file says so.
        assert!(!parse("{\"version\":1}").layout.developer_mode);
        assert!(!back.rail_views);
        assert_eq!(back.sections_fill, !ui::SECTION_TABS_FILL);
        assert_eq!(back.theme, ThemeMode::Light);
        assert_eq!(back.guide_language, Some(Lang::Ja));
        assert_eq!(back.animations, Animations::Off);
        assert_eq!(back.panes_per_section, 4);
        assert_eq!(back.file_tree_width, 300.);
        assert_eq!(back.docks, layout.docks);
        assert_eq!(back.window, layout.window);
        assert_eq!(back.workspace_folder.as_deref(), Some("C:/Users/me/vault"));
        // New ids after a load never repeat a saved one.
        let mut sections = restored.layout.sections;
        let max = sections.items().iter().map(|s| s.id).max().unwrap();
        sections.add();
        assert!(sections.active().id > max);
    }

    #[test]
    fn the_theme_loads_back_and_is_dark_unless_the_file_says_light() {
        // Missing: dark, quietly.
        let missing = parse("{\"version\":1}");
        assert_eq!(missing.layout.theme, ThemeMode::Dark);
        assert_eq!(missing.issues, vec![]);
        for (text, mode) in [
            ("{\"version\":1,\"theme\":\"light\"}", ThemeMode::Light),
            ("{\"version\":1,\"theme\":\"dark\"}", ThemeMode::Dark),
        ] {
            let restored = parse(text);
            assert_eq!(restored.layout.theme, mode, "{text}");
            assert_eq!(restored.issues, vec![], "{text}");
        }
        // A name this version does not know, or not a name at all: dark,
        // and reported.
        for bad in ["\"sepia\"", "\"Light\"", "\"\"", "true", "1", "null", "{}"] {
            let restored = parse(&format!("{{\"version\":1,\"theme\":{bad}}}"));
            assert_eq!(restored.layout.theme, ThemeMode::Dark, "{bad}");
            assert_eq!(restored.issues, vec![Issue::BadPart("theme")], "{bad}");
        }
        // Written as the name.
        let mut layout = Layout::default();
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["theme"], "dark");
        layout.theme = ThemeMode::Light;
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["theme"], "light");
    }

    #[test]
    fn the_animations_setting_loads_back_and_follows_the_system_until_chosen() {
        // Missing: as the system says, quietly.
        let missing = parse("{\"version\":1}");
        assert_eq!(missing.layout.animations, Animations::FollowSystem);
        assert_eq!(missing.issues, vec![]);
        for choice in Animations::ALL {
            let restored = parse(&format!("{{\"version\":1,\"animations\":\"{}\"}}", choice.id()));
            assert_eq!(restored.layout.animations, choice);
            assert_eq!(restored.issues, vec![]);
        }
        // A name this version does not know, or not a name: as the system
        // says, and reported.
        for bad in ["\"fast\"", "\"Off\"", "\"\"", "false", "0", "null", "[]"] {
            let restored = parse(&format!("{{\"version\":1,\"animations\":{bad}}}"));
            assert_eq!(restored.layout.animations, Animations::FollowSystem, "{bad}");
            assert_eq!(restored.issues, vec![Issue::BadPart("animations")], "{bad}");
        }
        // Written as the name.
        let mut layout = Layout::default();
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["animations"], "system");
        layout.animations = Animations::On;
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["animations"], "on");
    }

    #[test]
    fn the_panes_per_section_load_back_in_range() {
        // Missing: the default, quietly.
        let missing = parse("{\"version\":1}");
        assert_eq!(missing.layout.panes_per_section, open_where::DEFAULT_PANE_LIMIT);
        assert_eq!(missing.issues, vec![]);
        for count in open_where::PANE_LIMITS {
            let restored = parse(&format!("{{\"version\":1,\"panes_per_section\":{count}}}"));
            assert_eq!(restored.layout.panes_per_section, count);
            assert_eq!(restored.issues, vec![]);
        }
        // Out of range: the nearest in range, quietly.
        assert_eq!(parse("{\"version\":1,\"panes_per_section\":2}").layout.panes_per_section, 4);
        assert_eq!(parse("{\"version\":1,\"panes_per_section\":30}").layout.panes_per_section, 8);
        // Not a count: the default, and reported.
        for bad in ["\"6\"", "-1", "5.5", "null", "true", "[]"] {
            let restored = parse(&format!("{{\"version\":1,\"panes_per_section\":{bad}}}"));
            assert_eq!(restored.layout.panes_per_section, open_where::DEFAULT_PANE_LIMIT, "{bad}");
            assert_eq!(restored.issues, vec![Issue::BadPart("panes_per_section")], "{bad}");
        }
        // Written as the number.
        let mut layout = Layout::default();
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["panes_per_section"], 6);
        layout.panes_per_section = 7;
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["panes_per_section"], 7);
    }

    #[test]
    fn the_guide_language_loads_back_and_follows_the_system_until_chosen() {
        // Missing or null: none chosen, quietly.
        for text in ["{\"version\":1}", "{\"version\":1,\"guide_language\":null}"] {
            let restored = parse(text);
            assert_eq!(restored.layout.guide_language, None, "{text}");
            assert_eq!(restored.issues, vec![], "{text}");
        }
        for lang in Lang::ALL {
            let restored = parse(&format!("{{\"version\":1,\"guide_language\":\"{}\"}}", lang.id()));
            assert_eq!(restored.layout.guide_language, Some(lang));
            assert_eq!(restored.issues, vec![]);
        }
        // A language this version has no pages in, or not a name: none,
        // and reported.
        for bad in ["\"fr\"", "\"JA\"", "\"\"", "true", "1", "[]"] {
            let restored = parse(&format!("{{\"version\":1,\"guide_language\":{bad}}}"));
            assert_eq!(restored.layout.guide_language, None, "{bad}");
            assert_eq!(restored.issues, vec![Issue::BadPart("guide_language")], "{bad}");
        }
        // Written as the name, or null.
        let mut layout = Layout::default();
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["guide_language"], Value::Null);
        layout.guide_language = Some(Lang::Ja);
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["guide_language"], "ja");
    }

    #[test]
    fn the_rail_views_and_the_section_fill_load_back_with_defaults() {
        // Missing: the rail lists the views and the chips keep the default,
        // quietly.
        let missing = parse("{\"version\":1}");
        assert!(missing.layout.rail_views);
        assert_eq!(missing.layout.sections_fill, ui::SECTION_TABS_FILL);
        assert_eq!(missing.issues, vec![]);
        for (rail_views, sections_fill) in [(false, true), (true, false), (false, false)] {
            let text = format!(
                "{{\"version\":1,\"rail_views\":{rail_views},\"sections_fill\":{sections_fill}}}"
            );
            let restored = parse(&text);
            assert_eq!(restored.issues, vec![], "{text}");
            assert_eq!(restored.layout.rail_views, rail_views, "{text}");
            assert_eq!(restored.layout.sections_fill, sections_fill, "{text}");
        }
        // Not a yes or no: the default, and reported.
        for bad in ["\"yes\"", "1", "null", "[]", "{}"] {
            let text = format!("{{\"version\":1,\"rail_views\":{bad},\"sections_fill\":{bad}}}");
            let restored = parse(&text);
            assert!(restored.layout.rail_views, "{bad}");
            assert_eq!(restored.layout.sections_fill, ui::SECTION_TABS_FILL, "{bad}");
            assert_eq!(
                restored.issues,
                vec![Issue::BadPart("rail_views"), Issue::BadPart("sections_fill")],
                "{bad}"
            );
        }
        // Written under their own names.
        let mut layout = Layout::default();
        layout.rail_views = false;
        layout.sections_fill = true;
        let value: Value = serde_json::from_str(&to_json(&layout.capture())).unwrap();
        assert_eq!(value["rail_views"], false);
        assert_eq!(value["sections_fill"], true);
    }

    #[test]
    fn posts_need_approval_loads_back_off_by_default() {
        // Missing: off, quietly.
        let missing = parse("{\"version\":1}");
        assert!(!missing.layout.posts_need_approval);
        assert_eq!(missing.issues, vec![]);
        // Written and read back.
        let mut layout = Layout::default();
        layout.posts_need_approval = true;
        let text = to_json(&layout.capture());
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["posts_need_approval"], true);
        let restored = parse(&text);
        assert!(restored.layout.posts_need_approval);
        assert_eq!(restored.issues, vec![]);
        // Not a yes or no: off, and reported.
        for bad in ["\"yes\"", "1", "null", "[]"] {
            let restored = parse(&format!("{{\"version\":1,\"posts_need_approval\":{bad}}}"));
            assert!(!restored.layout.posts_need_approval, "{bad}");
            assert_eq!(restored.issues, vec![Issue::BadPart("posts_need_approval")], "{bad}");
        }
    }

    #[test]
    fn extension_folders_load_back_and_a_file_without_them_is_as_before() {
        let folder = |name: &str| {
            if cfg!(windows) {
                format!("C:\\Users\\me\\{name}")
            } else {
                format!("/home/me/{name}")
            }
        };
        // A file from before the list (v0.3.50): nothing listed, nothing
        // repaired, and saving it again writes no new key.
        let before = parse("{\"version\":1,\"developer_mode\":true}");
        assert!(before.layout.extensions.is_empty());
        assert_eq!(before.issues, vec![]);
        let text = to_json(&before.layout.capture());
        let value: Value = serde_json::from_str(&text).unwrap();
        assert!(value.get("extensions").is_none(), "{text}");
        // Written and read back, in order, with their switches.
        let mut layout = Layout::default();
        layout.extensions = vec![
            SavedExtension { folder: folder("x-score"), on: true },
            SavedExtension { folder: folder("名前 (2)"), on: false },
        ];
        let (saved, restored) = round_trip(&layout);
        assert_eq!(restored.issues, vec![]);
        assert_eq!(restored.layout.extensions, layout.extensions);
        assert_eq!(saved.extensions, layout.extensions);
        let value: Value = serde_json::from_str(&to_json(&saved)).unwrap();
        assert_eq!(value["extensions"][0]["on"], true);
        // Entries of the wrong shape are skipped; a missing switch is off.
        let text = format!(
            "{{\"version\":1,\"extensions\":[7,{{\"folder\":\"relative/x\",\"on\":true}},{{\"on\":true}},\
             {{\"folder\":\"\"}},{{\"folder\":{}}}]}}",
            serde_json::to_string(&folder("kept")).unwrap()
        );
        let mixed = parse(&text);
        assert_eq!(mixed.issues, vec![]);
        assert_eq!(mixed.layout.extensions, vec![SavedExtension { folder: folder("kept"), on: false }]);
        // Not a list: none, and reported.
        let bad = parse("{\"version\":1,\"extensions\":{}}");
        assert!(bad.layout.extensions.is_empty());
        assert_eq!(bad.issues, vec![Issue::BadPart("extensions")]);
    }

    #[test]
    fn a_key_this_build_does_not_know_is_ignored() {
        // How an older build reads a file that has the extension list: a
        // part it does not know changes nothing else and repairs nothing.
        let mut value: Value = serde_json::from_str(&to_json(&changed_layout().capture())).unwrap();
        value["extensions_of_a_later_build"] = serde_json::json!([{ "folder": "C:/x", "on": true }]);
        let restored = parse(&value.to_string());
        assert_eq!(restored.issues, vec![]);
        assert_eq!(restored.layout.capture(), changed_layout().capture());
    }

    #[test]
    fn hiding_ads_and_scores_on_posts_load_back_on_by_default() {
        let missing = parse("{\"version\":1}");
        assert!(missing.layout.post_hide_ads && missing.layout.post_scores);
        assert_eq!(missing.issues, vec![]);
        assert!(Layout::default().post_hide_ads && Layout::default().post_scores);
        let mut layout = Layout::default();
        layout.post_hide_ads = false;
        layout.post_scores = false;
        let text = to_json(&layout.capture());
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!((value["post_hide_ads"].as_bool(), value["post_scores"].as_bool()), (Some(false), Some(false)));
        let restored = parse(&text);
        assert!(!restored.layout.post_hide_ads && !restored.layout.post_scores);
        assert!(restored.layout.post_clip_buttons);
        for key in ["post_hide_ads", "post_scores"] {
            let restored = parse(&format!("{{\"version\":1,\"{key}\":\"no\"}}"));
            assert!(restored.layout.post_hide_ads && restored.layout.post_scores, "{key}");
            assert_eq!(restored.issues, vec![Issue::BadPart(key)], "{key}");
        }
    }

    #[test]
    fn the_clip_buttons_on_posts_load_back_on_by_default() {
        // Missing (a file from before the setting): on, quietly.
        let missing = parse("{\"version\":1}");
        assert!(missing.layout.post_clip_buttons);
        assert_eq!(missing.issues, vec![]);
        assert!(Layout::default().post_clip_buttons);
        // Off is written and read back.
        let mut layout = Layout::default();
        layout.post_clip_buttons = false;
        let text = to_json(&layout.capture());
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["post_clip_buttons"], false);
        let restored = parse(&text);
        assert!(!restored.layout.post_clip_buttons);
        assert_eq!(restored.issues, vec![]);
        // Not a yes or no: on, and reported.
        for bad in ["\"no\"", "0", "null", "[]", "{}"] {
            let restored = parse(&format!("{{\"version\":1,\"post_clip_buttons\":{bad}}}"));
            assert!(restored.layout.post_clip_buttons, "{bad}");
            assert_eq!(restored.issues, vec![Issue::BadPart("post_clip_buttons")], "{bad}");
        }
    }

    #[test]
    fn the_file_is_readable_json_with_a_version() {
        let text = to_json(&Layout::default().capture());
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["version"], 1);
        assert_eq!(value["sections"][0]["name"], "Social");
        assert_eq!(value["sections"][0]["panes"]["split"], "horizontal");
        assert_eq!(value["sections"][0]["panes"]["first"]["view"], "social");
        assert_eq!(value["docks"]["right"]["panel"], "ai");
        assert_eq!(value["window"], Value::Null);
    }

    #[test]
    fn unreadable_text_gives_the_defaults() {
        for text in ["", "{", "not json", "[1, 2]", "42", "null", "\"text\""] {
            let restored = parse(text);
            assert_eq!(restored.issues, vec![Issue::Unreadable], "{text:?}");
            assert_eq!(restored.layout.capture(), Layout::default().capture());
        }
    }

    #[test]
    fn an_empty_object_gives_the_defaults() {
        let restored = parse("{}");
        assert_eq!(restored.issues, vec![Issue::BadPart("version")]);
        assert_eq!(restored.layout.capture(), Layout::default().capture());
    }

    #[test]
    fn a_newer_version_is_read_for_what_this_version_knows() {
        let mut value: Value = serde_json::from_str(&to_json(&changed_layout().capture())).unwrap();
        value["version"] = 99.into();
        value["a_future_part"] = serde_json::json!({ "anything": [1, 2, 3] });
        value["sections"][0]["future_field"] = true.into();
        let restored = parse(&value.to_string());
        assert_eq!(restored.issues, vec![Issue::NewerVersion(99)]);
        let mut expected = changed_layout().capture();
        expected.version = SCHEMA_VERSION;
        assert_eq!(restored.layout.capture(), expected);
    }

    #[test]
    fn unknown_views_are_dropped_and_their_sibling_takes_the_space() {
        let text = r#"{"version":1,"sections":[{"id":4,"name":"S","focused":3,
            "panes":{"split":"horizontal","id":2,"ratio":0.3,
                "first":{"pane":1,"view":"hologram"},
                "second":{"split":"vertical","id":5,"ratio":0.6,
                    "first":{"pane":3,"view":"notes"},
                    "second":{"pane":6,"view":"assets"}}}}]}"#;
        let restored = parse(text);
        assert_eq!(restored.issues, vec![Issue::UnknownView("hologram".into())]);
        let section = &restored.layout.sections.items()[0];
        assert_eq!(kinds(section), [PaneKind::Notes, PaneKind::Assets]);
        assert_eq!(section.panes.split_ids(), [5]);
        assert_eq!(section.panes.focused(), 3);
        assert_eq!(restored.layout.ratios.get(&(4, 5)), Some(&0.6));
        assert_eq!(restored.layout.ratios.get(&(4, 2)), None);
    }

    #[test]
    fn a_section_of_only_unknown_views_shows_an_empty_tab() {
        let text = r#"{"version":1,"sections":[{"id":1,"name":"S","focused":1,
            "panes":{"pane":1,"view":"hologram"}}]}"#;
        let restored = parse(text);
        let section = &restored.layout.sections.items()[0];
        assert_eq!(kinds(section), [PaneKind::Welcome]);
        // The new empty tab has an id the file did not use.
        assert!(section.panes.focused() > 1);
    }

    #[test]
    fn bad_ratios_load_even_and_saving_keeps_ratios_loadable() {
        for bad in ["0.0", "1.0", "-3", "7", "0.01", "\"half\"", "null"] {
            let text = format!(
                r#"{{"version":1,"sections":[{{"id":1,"name":"S","focused":1,
                "panes":{{"split":"vertical","id":3,"ratio":{bad},
                    "first":{{"pane":1,"view":"notes"}},"second":{{"pane":2,"view":"assets"}}}}}}]}}"#
            );
            let restored = parse(&text);
            assert_eq!(restored.issues, vec![Issue::BadRatio], "{bad}");
            assert_eq!(restored.layout.ratios.get(&(1, 3)), Some(&0.5));
        }
        // A missing ratio is even without complaint.
        let text = r#"{"version":1,"sections":[{"id":1,"name":"S","focused":1,
            "panes":{"split":"vertical","id":3,
                "first":{"pane":1,"view":"notes"},"second":{"pane":2,"view":"assets"}}}]}"#;
        assert_eq!(parse(text).issues, vec![]);

        // An extreme live ratio is saved inside the loadable range.
        let mut layout = Layout::default();
        let social = layout.sections.items()[0].id;
        let split = layout.sections.items()[0].panes.split_ids()[0];
        layout.ratios.insert((social, split), 0.001);
        let (_, restored) = round_trip(&layout);
        assert_eq!(restored.issues, vec![]);
        assert_eq!(
            restored.layout.ratios.get(&(social, split)),
            Some(&MIN_RATIO)
        );
    }

    #[test]
    fn out_of_range_indices_fall_back_to_the_first() {
        let mut value: Value =
            serde_json::from_str(&to_json(&Layout::default().capture())).unwrap();
        value["active_section"] = 17.into();
        // A focused pane that does not exist.
        value["sections"][1]["focused"] = 999.into();
        let restored = parse(&value.to_string());
        assert_eq!(restored.issues, vec![Issue::OutOfRange("active_section")]);
        assert_eq!(restored.layout.sections.active_index(), 0);
        let story = &restored.layout.sections.items()[1];
        assert_eq!(story.panes.focused(), story.panes.leaf_ids()[0]);
    }

    #[test]
    fn a_reordered_layout_loads_back_in_its_order() {
        let mut layout = Layout::default();
        layout.sections.switch_to(1); // Story
        // Research onto Social, then Story onto Contents.
        assert!(layout.sections.move_section(4, 1));
        assert!(layout.sections.move_section(2, 3));
        let ids = |sections: &Sections| -> Vec<u32> {
            sections.items().iter().map(|s| s.id).collect()
        };
        assert_eq!(ids(&layout.sections), [4, 1, 3, 2]);

        let (saved, restored) = round_trip(&layout);
        assert_eq!(restored.issues, vec![]);
        assert_eq!(restored.layout.capture(), saved);
        let back = &restored.layout.sections;
        assert_eq!(ids(back), [4, 1, 3, 2]);
        assert_eq!(back.active().name, "Story");
        assert_eq!(back.active_index(), 3);
    }

    #[test]
    fn broken_sections_are_dropped_and_an_empty_list_gives_the_defaults() {
        let text = r#"{"version":1,"active_section":1,"sections":[
            {"id":1,"name":"A","focused":1,"panes":{"pane":1,"view":"notes"}},
            "not a section",
            {"name":"no id","panes":{"pane":1,"view":"notes"}},
            {"id":1,"name":"repeated id","panes":{"pane":1,"view":"notes"}},
            {"id":2,"name":"  ","focused":1,"panes":{"pane":1,"view":"assets"}}
        ]}"#;
        let restored = parse(text);
        assert_eq!(
            restored.issues,
            vec![
                Issue::DroppedSection(1),
                Issue::DroppedSection(2),
                Issue::DroppedSection(3),
                Issue::BadPart("section name"),
            ]
        );
        let names: Vec<&str> = restored
            .layout
            .sections
            .items()
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, ["A", "Section 2"]);
        assert_eq!(restored.layout.sections.active().id, 2);

        for empty in [
            r#"{"version":1,"sections":[]}"#,
            r#"{"version":1,"sections":{}}"#,
        ] {
            let restored = parse(empty);
            assert_eq!(restored.issues, vec![Issue::BadPart("sections")]);
            assert_eq!(restored.layout.sections.len(), 4);
        }
    }

    #[test]
    fn more_than_the_maximum_sections_or_panes_are_dropped() {
        let pane = |n: u32| format!(r#"{{"pane":{n},"view":"notes"}}"#);
        // A chain of 10 panes, deeper on the second side.
        let mut node = pane(10);
        for n in (1..10).rev() {
            node = format!(
                r#"{{"split":"horizontal","id":{},"first":{},"second":{node}}}"#,
                100 + n,
                pane(n)
            );
        }
        let sections: Vec<String> = (1..=11)
            .map(|id| format!(r#"{{"id":{id},"name":"S{id}","focused":1,"panes":{node}}}"#))
            .collect();
        let text = format!(r#"{{"version":1,"sections":[{}]}}"#, sections.join(","));
        let restored = parse(&text);
        assert_eq!(restored.layout.sections.len(), MAX_SECTIONS);
        for section in restored.layout.sections.items() {
            assert_eq!(section.panes.leaf_count(), MAX_PANES);
        }
        assert_eq!(
            restored
                .issues
                .iter()
                .filter(|i| **i == Issue::DroppedPane)
                .count(),
            2 * MAX_SECTIONS
        );
        assert!(restored.issues.contains(&Issue::DroppedSection(9)));
        assert!(restored.issues.contains(&Issue::DroppedSection(10)));
    }

    #[test]
    fn repeated_or_missing_ids_get_fresh_ones() {
        let text = r#"{"version":1,"sections":[{"id":1,"name":"S","focused":2,
            "panes":{"split":"horizontal","id":2,
                "first":{"pane":2,"view":"notes"},
                "second":{"view":"assets"}}}]}"#;
        let restored = parse(text);
        assert_eq!(restored.issues, vec![Issue::NewId]);
        let tree = &restored.layout.sections.items()[0].panes;
        let mut ids = tree.leaf_ids();
        ids.extend(tree.split_ids());
        let unique: HashSet<u32> = ids.iter().copied().collect();
        assert_eq!(unique.len(), 3);
        assert_eq!(
            kinds(&restored.layout.sections.items()[0]),
            [PaneKind::Notes, PaneKind::Assets]
        );
    }

    #[test]
    fn only_the_first_empty_tab_of_a_section_is_kept() {
        // Two empty tabs: the second goes and its sibling takes its place.
        let text = r#"{"version":1,"sections":[{"id":1,"name":"S","focused":5,
            "panes":{"split":"horizontal","id":3,
                "first":{"split":"vertical","id":4,
                    "first":{"pane":1,"view":"welcome"},
                    "second":{"pane":2,"view":"notes"}},
                "second":{"split":"vertical","id":6,
                    "first":{"pane":5,"view":"welcome"},
                    "second":{"pane":7,"view":"assets"}}}}]}"#;
        let restored = parse(text);
        assert_eq!(restored.issues, vec![]);
        let section = &restored.layout.sections.items()[0];
        assert_eq!(
            kinds(section),
            [PaneKind::Welcome, PaneKind::Notes, PaneKind::Assets]
        );
        assert_eq!(section.panes.blank(), Some(1));
        assert_eq!(section.panes.split_ids(), [3, 4]);
        // The focused pane was the dropped one: the first pane takes it.
        assert_eq!(section.panes.focused(), 1);

        // One empty tab among other panes stays where it was.
        let text = r#"{"version":1,"sections":[{"id":1,"name":"S","focused":1,
            "panes":{"split":"horizontal","id":3,
                "first":{"pane":2,"view":"notes"},
                "second":{"pane":1,"view":"welcome"}}}]}"#;
        let restored = parse(text);
        let section = &restored.layout.sections.items()[0];
        assert_eq!(kinds(section), [PaneKind::Notes, PaneKind::Welcome]);
        assert_eq!(section.panes.focused(), 1);
    }

    #[test]
    fn an_empty_tab_among_other_panes_is_saved_and_loads_back() {
        let mut layout = Layout::default();
        let space = Space::even((1200., 800.));
        let blank = layout.sections.active_mut().panes.new_tab(&space).unwrap();
        let saved = layout.capture();
        let value: Value = serde_json::from_str(&to_json(&saved)).unwrap();
        let panes = value["sections"][0]["panes"].to_string();
        assert!(panes.contains("\"view\":\"welcome\""), "{panes}");
        assert!(panes.contains("\"view\":\"social\""), "{panes}");

        let restored = parse(&to_json(&saved));
        assert_eq!(restored.issues, vec![]);
        assert_eq!(restored.layout.capture(), saved);
        let back = &restored.layout.sections.items()[0].panes;
        assert_eq!(back.blank(), Some(blank));
        assert_eq!(back.focused(), blank);
        assert_eq!(back.leaf_count(), 3);
    }

    #[test]
    fn wrong_types_take_defaults_part_by_part() {
        let text = r#"{"version":1,"nav_expanded":"yes","rail_views":0,"sections_fill":"wide",
            "file_tree":{"visible":1,"width":"wide"},
            "docks":{"bottom":{"visible":true,"size":"big","panel":"radio"},"right":7},
            "window":{"mode":"windowed","x":10,"y":"top","width":800,"height":600},
            "workspace_folder":42}"#;
        let restored = parse(text);
        let layout = &restored.layout;
        assert!(!layout.nav_expanded);
        assert!(layout.rail_views);
        assert_eq!(layout.sections_fill, ui::SECTION_TABS_FILL);
        assert!(layout.file_tree_visible);
        assert_eq!(layout.file_tree_width, ui::SIDEBAR_WIDTH);
        let bottom = layout.docks.dock(DockSide::Bottom);
        // The parts that were fine are kept.
        assert!(bottom.is_visible());
        assert_eq!(bottom.size(), DockSide::Bottom.default_size());
        assert_eq!(bottom.active().map(|p| p.id), Some("terminal"));
        assert_eq!(
            layout.docks.dock(DockSide::Right),
            &crate::docks::Dock::new(DockSide::Right)
        );
        assert_eq!(layout.window, None);
        assert_eq!(layout.workspace_folder, None);
        assert_eq!(layout.sections.len(), 4);
        for issue in [
            Issue::BadPart("nav_expanded"),
            Issue::BadPart("rail_views"),
            Issue::BadPart("sections_fill"),
            Issue::BadPart("visible"),
            Issue::BadPart("width"),
            Issue::BadPart("size"),
            Issue::UnknownPanel("radio".into()),
            Issue::BadPart("right"),
            Issue::BadPart("window"),
            Issue::BadPart("workspace_folder"),
        ] {
            assert!(
                restored.issues.contains(&issue),
                "{issue:?} in {:?}",
                restored.issues
            );
        }
    }

    #[test]
    fn sizes_are_held_to_their_ranges() {
        let text = r#"{"version":1,"file_tree":{"visible":true,"width":5000},
            "docks":{"bottom":{"visible":false,"size":1},"right":{"visible":true,"size":99999}},
            "window":{"mode":"windowed","x":0,"y":0,"width":100,"height":100}}"#;
        let restored = parse(text);
        let layout = &restored.layout;
        assert_eq!(layout.file_tree_width, ui::SIDEBAR_MAX_WIDTH);
        assert_eq!(
            layout.docks.dock(DockSide::Bottom).size(),
            DockSide::Bottom.min_size()
        );
        assert_eq!(
            layout.docks.dock(DockSide::Right).size(),
            DockSide::Right.max_size()
        );
        let window = layout.window.unwrap();
        assert_eq!(
            (window.width, window.height),
            (ui::WINDOW_MIN_WIDTH, ui::WINDOW_MIN_HEIGHT)
        );

        let huge = r#"{"version":1,"window":{"x":0,"y":0,"width":1e9,"height":600}}"#;
        assert_eq!(parse(huge).layout.window, None);
    }
}
