//! The command registry: every command the app has, listed once. The menus,
//! the key bindings and the command palette are all built from it, so a
//! command added here shows up in each place that lists it.
//!
//! Each command has a stable id (for key maps and usage counts later), a
//! title, an optional key (with the key context it applies in, if not
//! everywhere) and the icon its palette row shows. The shell dispatches one
//! GPUI action carrying the command. Pure data, tested without a window.

use crate::branding::APP_NAME;
use crate::docks::{self, DockSide};
use crate::open_where::Placement;
use crate::panes::{Arrangement, PaneKind};
use crate::sections::MAX_SECTIONS;
use crate::social;

/// Key context of the file tree: its keys (F2, Delete) only act there.
pub const FILE_TREE_CONTEXT: &str = "FileTree";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    /// Goes to the view where it is open (this section's pane used last,
    /// else another section's); opens one only when none is (see
    /// `open_where::on_click`). The rail's buttons do the same.
    Open(PaneKind),
    /// Puts a view where the user says, around the focused pane: in its
    /// place, right of it, under it, or where a new tab would go (the
    /// rail's Alt+click and right-click menu).
    OpenAt(PaneKind, Placement),
    /// An empty tab, focused, where the user picks the view it becomes
    /// (see `PaneTree::new_tab`).
    NewTab,
    /// Closes the focused pane; in a Browser pane with several tabs, the
    /// showing tab first, as in a browser.
    ClosePane,
    /// A new page in the focused Browser pane; elsewhere, a Browser pane.
    /// No key: Ctrl+T is New Tab.
    NewBrowserTab,
    /// Clips the page of the focused pane: the showing tab of a Browser
    /// pane, or the column of an SNS Columns pane. Its key works while a
    /// page has the keyboard.
    ClipPage,
    /// Reads the page of the focused Browser pane into a clip note: its
    /// text, its links, its tables, or the list the user points at.
    Extract(app_core::ExtractKind),
    /// The tab right of the showing one in the focused pane (a page, a
    /// note or an SNS column), going round at the end.
    NextTab,
    PreviousTab,
    /// Lays every pane of the active section out again (see
    /// `PaneTree::arrange`).
    Arrange(Arrangement),
    /// Turns the split that holds the focused pane (see
    /// `PaneTree::turn_split`).
    TurnSplit,
    /// Every split of the active section back to equal shares.
    EvenOut,
    /// Adds a column for the site with this id to the SNS columns.
    AddColumn(&'static str),
    /// Selects the SNS column right (or left) of the selected one, going
    /// round at the ends; the panes bring it into view. Ctrl+PageDown and
    /// PageUp do the same in a focused SNS Columns pane.
    NextColumn,
    PreviousColumn,
    /// Moves the selected SNS column one place in the order.
    MoveColumnLeft,
    MoveColumnRight,
    /// Closes the selected SNS column and its pages.
    CloseColumn,
    ToggleFileTree,
    ToggleNavigation,
    /// Swaps Notes panes between the editor and the graph.
    ToggleNotesGraph,
    /// A new, empty note, open and ready to write in.
    NewNote,
    /// The focused note between its Markdown source and its preview.
    ToggleNoteMode,
    /// Writes the focused note now (it is also saved by itself).
    SaveNote,
    /// Opens a note picked by its name (the quick switcher).
    GoToNote,
    /// Finds notes by their text.
    SearchNotes,
    /// One box that finds anything in the folder and the app: notes,
    /// clips, posts, boards, files, commands, guide pages, what is open.
    SearchEverything,
    /// Opens the row that writes down a posted post's numbers.
    AddResults,
    /// Switches the section chips between stretched and compact.
    ToggleSectionFill,
    /// Switches between the orange light and dark themes; saved.
    ToggleTheme,
    ToggleDock(DockSide),
    /// Shows a dock panel by id, opening its dock.
    ShowPanel(&'static str),
    NextSection,
    PreviousSection,
    NewSection,
    CloseSection,
    /// Shows the section at this position (from 0).
    SwitchToSection(usize),
    /// Picks a folder with the system dialog and shows it in the file tree.
    OpenFolder,
    // The file tree's commands act on its selected entry (the right-clicked
    // one, from its context menu).
    NewFile,
    NewFolder,
    Rename,
    Duplicate,
    /// To the system's trash; there is no permanent delete.
    Trash,
    CopyRelativePath,
    RevealInFileManager,
    RefreshFileTree,
    CollapseAllFolders,
    /// One of the Clips view's actions, on its selected clips (the right
    /// clicked one, from its row menu).
    Clip(crate::clip_actions::ClipAction),
    CommandPalette,
    /// The Settings dialog: theme, layout and Developer mode in one place.
    Settings,
    /// Turns Developer mode off, or asks to turn it on.
    ToggleDeveloperMode,
    /// The guide to the app, in a pane (the one there is, or a new one).
    Guide,
    About,
    Quit,
}

/// What some titles depend on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Labels<'a> {
    /// The rail's toggle names what it will do.
    pub nav_expanded: bool,
    /// Section names in order, for "Switch to ...".
    pub section_names: &'a [String],
}

/// One entry in a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    Command(Command),
    Separator,
    /// A heading with its own entries beside it, as Window > Arrange.
    Submenu(&'static str, &'static [MenuEntry]),
}

/// The heading of the Arrange commands: a submenu of Window, and the top
/// line of the menu on the status bar's pane count.
pub const ARRANGE_HEADING: &str = "Arrange";

/// The Arrange commands, in menu order: the three layouts of every pane,
/// then the two that change one split or the shares.
pub const ARRANGE_MENU: [MenuEntry; 6] = [
    MenuEntry::Command(Command::Arrange(Arrangement::Columns)),
    MenuEntry::Command(Command::Arrange(Arrangement::Rows)),
    MenuEntry::Command(Command::Arrange(Arrangement::Grid)),
    MenuEntry::Separator,
    MenuEntry::Command(Command::TurnSplit),
    MenuEntry::Command(Command::EvenOut),
];

/// A menu in the menu bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuSpec {
    pub name: &'static str,
    pub entries: Vec<MenuEntry>,
}

impl Command {
    /// Every command, each section switch included, in palette order: views,
    /// panes, the file tree and rail, docks and their panels, sections, app.
    pub fn all() -> Vec<Command> {
        let mut all: Vec<Command> = PaneKind::OPENABLE.into_iter().map(Command::Open).collect();
        all.extend(
            PaneKind::OPENABLE
                .into_iter()
                .flat_map(|kind| Placement::ALL.map(|placement| Command::OpenAt(kind, placement))),
        );
        all.extend([
            Command::NewTab,
            Command::ClosePane,
            Command::NextTab,
            Command::PreviousTab,
            Command::NewBrowserTab,
            Command::ClipPage,
        ]);
        all.extend(app_core::ExtractKind::ALL.map(Command::Extract));
        all.extend(Arrangement::ALL.map(Command::Arrange));
        all.extend([Command::TurnSplit, Command::EvenOut]);
        all.extend([
            Command::ToggleFileTree,
            Command::ToggleNavigation,
            Command::ToggleNotesGraph,
            Command::NewNote,
            Command::ToggleNoteMode,
            Command::SaveNote,
            Command::GoToNote,
            Command::SearchNotes,
            Command::SearchEverything,
            Command::AddResults,
            Command::ToggleSectionFill,
            Command::ToggleTheme,
        ]);
        all.extend(DockSide::ALL.map(Command::ToggleDock));
        all.extend(
            docks::PANELS
                .iter()
                .map(|panel| Command::ShowPanel(panel.id)),
        );
        all.extend([
            Command::NextSection,
            Command::PreviousSection,
            Command::NewSection,
            Command::CloseSection,
        ]);
        all.extend((0..MAX_SECTIONS).map(Command::SwitchToSection));
        all.extend(social::SITES.iter().map(|site| Command::AddColumn(site.id)));
        all.extend(COLUMN_COMMANDS);
        all.extend(FILE_COMMANDS);
        all.extend(crate::clip_actions::ClipAction::ALL.map(Command::Clip));
        all.extend([
            Command::CommandPalette,
            Command::Settings,
            Command::ToggleDeveloperMode,
            Command::Guide,
            Command::About,
            Command::Quit,
        ]);
        all
    }

    /// What the palette lists with `sections` sections open: everything but
    /// the palette itself, and a switch for each section that exists.
    pub fn palette(sections: usize) -> Vec<Command> {
        Self::all()
            .into_iter()
            .filter(|command| match command {
                Command::CommandPalette => false,
                Command::SwitchToSection(index) => *index < sections,
                _ => true,
            })
            .collect()
    }

    /// The command with this stable id.
    pub fn from_id(id: &str) -> Option<Command> {
        Self::all().into_iter().find(|command| command.id() == id)
    }

    /// Stable id: `area.action[.object]`, lower case. Never change one.
    pub fn id(self) -> String {
        match self {
            Command::Open(kind) => format!("view.open.{}", kind.id()),
            Command::OpenAt(kind, placement) => format!("view.open-{}.{}", placement.id(), kind.id()),
            Command::NewTab => "pane.new-tab".into(),
            Command::ClosePane => "pane.close".into(),
            Command::NewBrowserTab => "browser.new-tab".into(),
            Command::ClipPage => "browser.clip-page".into(),
            Command::Extract(kind) => format!("browser.extract.{}", kind.id()),
            Command::NextTab => "pane.next-tab".into(),
            Command::PreviousTab => "pane.previous-tab".into(),
            Command::Arrange(arrangement) => format!("pane.arrange.{}", arrangement.id()),
            Command::TurnSplit => "pane.turn-split".into(),
            Command::EvenOut => "pane.even-out".into(),
            Command::AddColumn(site) => format!("social.add-column.{site}"),
            Command::NextColumn => "social.next-column".into(),
            Command::PreviousColumn => "social.previous-column".into(),
            Command::MoveColumnLeft => "social.move-column-left".into(),
            Command::MoveColumnRight => "social.move-column-right".into(),
            Command::CloseColumn => "social.close-column".into(),
            Command::ToggleFileTree => "view.toggle-file-tree".into(),
            Command::ToggleNavigation => "view.toggle-navigation".into(),
            Command::ToggleNotesGraph => "notes.toggle-graph".into(),
            Command::NewNote => "notes.new".into(),
            Command::ToggleNoteMode => "notes.toggle-preview".into(),
            Command::SaveNote => "notes.save".into(),
            Command::GoToNote => "notes.go-to".into(),
            Command::SearchNotes => "notes.search".into(),
            Command::SearchEverything => "search.everything".into(),
            Command::AddResults => "post.add-results".into(),
            Command::ToggleSectionFill => "view.toggle-section-fill".into(),
            Command::ToggleTheme => "view.toggle-theme".into(),
            Command::ToggleDock(side) => format!("dock.toggle.{}", side.id()),
            Command::ShowPanel(panel) => format!("dock.show.{panel}"),
            Command::NextSection => "section.next".into(),
            Command::PreviousSection => "section.previous".into(),
            Command::NewSection => "section.new".into(),
            Command::CloseSection => "section.close".into(),
            Command::SwitchToSection(index) => format!("section.switch.{}", index + 1),
            Command::OpenFolder => "file.open-folder".into(),
            Command::NewFile => "file.new-file".into(),
            Command::NewFolder => "file.new-folder".into(),
            Command::Rename => "file.rename".into(),
            Command::Duplicate => "file.duplicate".into(),
            Command::Trash => "file.trash".into(),
            Command::CopyRelativePath => "file.copy-relative-path".into(),
            Command::RevealInFileManager => "file.reveal".into(),
            Command::RefreshFileTree => "file.refresh".into(),
            Command::CollapseAllFolders => "file.collapse-all".into(),
            Command::Clip(action) => action.id().into(),
            Command::CommandPalette => "palette.open".into(),
            Command::Settings => "app.settings".into(),
            Command::ToggleDeveloperMode => "app.toggle-developer-mode".into(),
            Command::Guide => "help.guide".into(),
            Command::About => "app.about".into(),
            Command::Quit => "app.quit".into(),
        }
    }

    /// The group a palette row names before the title.
    pub fn category(self) -> &'static str {
        match self {
            Command::Open(_)
            | Command::OpenAt(..)
            | Command::ToggleFileTree
            | Command::ToggleNavigation
            | Command::ToggleNotesGraph
            | Command::ToggleSectionFill
            | Command::ToggleTheme => "View",
            Command::CommandPalette => "View",
            Command::NewNote
            | Command::ToggleNoteMode
            | Command::SaveNote
            | Command::GoToNote
            | Command::SearchNotes => "Notes",
            Command::AddResults => "Post",
            Command::NewTab | Command::ClosePane | Command::NextTab | Command::PreviousTab => "Pane",
            Command::Arrange(_) | Command::TurnSplit | Command::EvenOut => ARRANGE_HEADING,
            Command::NewBrowserTab => "Browser",
            Command::ClipPage => "Browser",
            Command::Extract(_) => "Browser",
            Command::AddColumn(_) => "Social",
            Command::NextColumn
            | Command::PreviousColumn
            | Command::MoveColumnLeft
            | Command::MoveColumnRight
            | Command::CloseColumn => "Social",
            Command::ToggleDock(_) | Command::ShowPanel(_) => "Dock",
            Command::NextSection
            | Command::PreviousSection
            | Command::NewSection
            | Command::CloseSection
            | Command::SwitchToSection(_) => "Section",
            Command::OpenFolder
            | Command::NewFile
            | Command::NewFolder
            | Command::Rename
            | Command::Duplicate
            | Command::Trash
            | Command::CopyRelativePath
            | Command::RevealInFileManager
            | Command::RefreshFileTree
            | Command::CollapseAllFolders => "File",
            Command::Settings
            | Command::ToggleDeveloperMode
            | Command::About
            | Command::Quit => "App",
            Command::Guide => "Help",
            Command::SearchEverything => "App",
            Command::Clip(_) => "Clips",
        }
    }

    /// The title menus show; the palette puts the category before it.
    pub fn title(self, labels: Labels) -> String {
        match self {
            Command::Open(kind) => format!("Open {}", kind.title()),
            Command::OpenAt(kind, placement) => placement.command_title(kind.title()),
            Command::NewTab => "New Tab".into(),
            Command::ClosePane => "Close Pane".into(),
            // Not "New Tab": that is the empty tab, listed beside it.
            Command::NewBrowserTab => "New Browser Tab".into(),
            Command::ClipPage => "Clip Page".into(),
            Command::Extract(kind) => match kind {
                app_core::ExtractKind::Text => "Extract Text".into(),
                app_core::ExtractKind::Links => "Extract Links".into(),
                app_core::ExtractKind::Table => "Extract Table".into(),
                app_core::ExtractKind::List => "Pick Similar Items".into(),
            },
            Command::NextTab => "Next Tab".into(),
            Command::PreviousTab => "Previous Tab".into(),
            // Under the Arrange heading; the palette puts it before them.
            Command::Arrange(arrangement) => arrangement.title().into(),
            Command::TurnSplit => "Turn Split".into(),
            Command::EvenOut => "Even Out".into(),
            Command::AddColumn(id) => match social::site(id) {
                Some(site) => format!("Add {} Column", site.name),
                None => format!("Add {id} Column"),
            },
            Command::NextColumn => "Next Column".into(),
            Command::PreviousColumn => "Previous Column".into(),
            Command::MoveColumnLeft => "Move Column Left".into(),
            Command::MoveColumnRight => "Move Column Right".into(),
            Command::CloseColumn => "Close Column".into(),
            Command::ToggleFileTree => "Toggle File Tree".into(),
            Command::ToggleNavigation if labels.nav_expanded => "Collapse Navigation".into(),
            Command::ToggleNavigation => "Expand Navigation".into(),
            Command::ToggleNotesGraph => "Toggle Graph View".into(),
            Command::NewNote => "New Note".into(),
            Command::ToggleNoteMode => "Toggle Edit or Preview".into(),
            Command::SaveNote => "Save Note".into(),
            Command::GoToNote => "Go to Note...".into(),
            Command::SearchNotes => "Search in Notes...".into(),
            Command::SearchEverything => "Search Everything...".into(),
            Command::AddResults => "Add Results".into(),
            Command::ToggleSectionFill => "Stretch or Compact Sections".into(),
            Command::ToggleTheme => "Toggle Light or Dark Theme".into(),
            Command::ToggleDock(side) => format!("Toggle {}", side.title()),
            Command::ShowPanel(id) => match docks::panel(id) {
                Some(panel) => format!("Show {}", panel.title),
                None => format!("Show {id}"),
            },
            Command::NextSection => "Next Section".into(),
            Command::PreviousSection => "Previous Section".into(),
            Command::NewSection => "New Section".into(),
            Command::CloseSection => "Close Section".into(),
            Command::SwitchToSection(index) => match labels.section_names.get(index) {
                Some(name) => format!("Switch to {name}"),
                None => format!("Switch to Section {}", index + 1),
            },
            Command::OpenFolder => "Open Folder...".into(),
            Command::NewFile => "New File".into(),
            Command::NewFolder => "New Folder".into(),
            Command::Rename => "Rename".into(),
            Command::Duplicate => "Duplicate".into(),
            Command::Trash => "Move to Trash".into(),
            Command::CopyRelativePath => "Copy Relative Path".into(),
            Command::RevealInFileManager => reveal_title().into(),
            Command::RefreshFileTree => "Refresh File Tree".into(),
            Command::CollapseAllFolders => "Collapse All Folders".into(),
            Command::Clip(action) => action.title().into(),
            Command::CommandPalette => "Command Palette".into(),
            Command::Settings => "Settings...".into(),
            Command::ToggleDeveloperMode => "Toggle Developer Mode".into(),
            Command::Guide => "Guide".into(),
            Command::About => format!("About {APP_NAME}"),
            Command::Quit => "Quit".into(),
        }
    }

    /// A palette row: the category, then the title.
    pub fn palette_label(self, labels: Labels) -> String {
        format!("{}: {}", self.category(), self.title(labels))
    }

    /// The key that runs it, in GPUI's notation (`ctrl-shift-p`).
    pub fn key(self) -> Option<&'static str> {
        const OPEN_KEYS: [&str; 9] = [
            "ctrl-1", "ctrl-2", "ctrl-3", "ctrl-4", "ctrl-5", "ctrl-6", "ctrl-7", "ctrl-8",
            "ctrl-9",
        ];
        const SECTION_KEYS: [&str; MAX_SECTIONS] = [
            "alt-1", "alt-2", "alt-3", "alt-4", "alt-5", "alt-6", "alt-7", "alt-8", "alt-9",
        ];
        match self {
            Command::Open(kind) => PaneKind::OPENABLE
                .iter()
                .position(|openable| *openable == kind)
                .and_then(|index| OPEN_KEYS.get(index).copied()),
            Command::NewTab => Some("ctrl-t"),
            Command::ClosePane => Some("ctrl-w"),
            // Free in the registry, the note editor and the board.
            Command::ClipPage => Some("ctrl-d"),
            Command::NextTab => Some("ctrl-pagedown"),
            Command::PreviousTab => Some("ctrl-pageup"),
            // "Rotate": free in the registry, the note editor, the board,
            // the tree and the browser's own keys, beside Ctrl+Alt+B. The
            // three layouts have none: they are a menu away.
            Command::TurnSplit => Some("ctrl-alt-r"),
            Command::Arrange(_) | Command::EvenOut => None,
            Command::ToggleFileTree => Some("ctrl-b"),
            Command::ToggleNotesGraph => Some("ctrl-g"),
            Command::NewNote => Some("ctrl-n"),
            Command::ToggleNoteMode => Some("ctrl-e"),
            Command::SaveNote => Some("ctrl-s"),
            Command::GoToNote => Some("ctrl-p"),
            Command::SearchNotes => Some("ctrl-shift-f"),
            // Free in the registry, the note editor, the board and the tree.
            Command::SearchEverything => Some("ctrl-k"),
            Command::ToggleDock(DockSide::Bottom) => Some("ctrl-j"),
            Command::ToggleDock(DockSide::Right) => Some("ctrl-alt-b"),
            Command::NextSection => Some("ctrl-tab"),
            Command::PreviousSection => Some("ctrl-shift-tab"),
            Command::SwitchToSection(index) => SECTION_KEYS.get(index).copied(),
            Command::CommandPalette => Some("ctrl-shift-p"),
            Command::Settings => Some("ctrl-,"),
            Command::OpenFolder => Some("ctrl-o"),
            Command::Rename => Some("f2"),
            Command::Trash => Some("delete"),
            // Help, as in most desktop apps; no view or registry key uses it.
            Command::Guide => Some("f1"),
            Command::NewFile
            | Command::NewFolder
            | Command::Duplicate
            | Command::CopyRelativePath
            | Command::RevealInFileManager
            | Command::RefreshFileTree
            | Command::CollapseAllFolders => None,
            Command::NewBrowserTab
            // A menu away on the rail, or the palette.
            | Command::OpenAt(..)
            | Command::Extract(_)
            | Command::ToggleNavigation
            | Command::ToggleSectionFill
            | Command::ToggleTheme
            | Command::AddColumn(_)
            // Free to carry one later; none taken from a view now.
            | Command::NextColumn
            | Command::PreviousColumn
            | Command::MoveColumnLeft
            | Command::MoveColumnRight
            | Command::CloseColumn
            | Command::ShowPanel(_)
            | Command::AddResults
            | Command::NewSection
            | Command::CloseSection
            | Command::ToggleDeveloperMode
            | Command::About
            | Command::Quit => None,
            // The Clips list takes its own keys (Enter, F2, Delete) while
            // it has the keyboard: F2 and Delete are the file tree's here.
            Command::Clip(_) => None,
        }
    }

    /// A second key for the same command, bound where `key` is. Alt+Space
    /// for Search Everything, as the owner asked: Windows opens the
    /// window's system menu with it only when no binding takes it first,
    /// and a launcher that holds it system-wide keeps it from the app.
    pub fn second_key(self) -> Option<&'static str> {
        match self {
            Command::SearchEverything => Some("alt-space"),
            _ => None,
        }
    }

    /// Where its key applies: `None` everywhere, else only while focus is
    /// inside that key context. Delete and F2 must not touch files while
    /// the user types elsewhere.
    pub fn key_context(self) -> Option<&'static str> {
        match self {
            Command::Rename | Command::Trash => Some(FILE_TREE_CONTEXT),
            _ => None,
        }
    }

    /// Path of the icon its palette row shows, in the bundled Lucide set.
    pub fn icon_path(self) -> &'static str {
        match self {
            Command::Open(kind) | Command::OpenAt(kind, _) => kind.icon_path(),
            Command::NewTab => "icons/square-plus.svg",
            Command::ClosePane => "icons/square-x.svg",
            Command::NewBrowserTab => "icons/plus.svg",
            Command::ClipPage => crate::ui::CLIP_ICON,
            Command::Extract(kind) => match kind {
                app_core::ExtractKind::Text => crate::ui::EXTRACT_TEXT_ICON,
                app_core::ExtractKind::Links => crate::ui::EXTRACT_LINKS_ICON,
                app_core::ExtractKind::Table => crate::ui::EXTRACT_TABLE_ICON,
                app_core::ExtractKind::List => crate::ui::EXTRACT_LIST_ICON,
            },
            Command::NextTab => "icons/chevron-right.svg",
            Command::PreviousTab => "icons/chevron-left.svg",
            Command::Arrange(Arrangement::Columns) => crate::ui::ARRANGE_COLUMNS_ICON,
            Command::Arrange(Arrangement::Rows) => crate::ui::ARRANGE_ROWS_ICON,
            Command::Arrange(Arrangement::Grid) => crate::ui::ARRANGE_GRID_ICON,
            Command::TurnSplit => crate::ui::TURN_SPLIT_ICON,
            Command::EvenOut => crate::ui::EVEN_OUT_ICON,
            // The site's own mark, so the Add Column menu reads at a glance.
            Command::AddColumn(id) => social::site(id).map_or("icons/columns-3.svg", |site| site.icon),
            Command::NextColumn => "icons/chevron-right.svg",
            Command::PreviousColumn => "icons/chevron-left.svg",
            Command::MoveColumnLeft => "icons/move-left.svg",
            Command::MoveColumnRight => "icons/move-right.svg",
            Command::CloseColumn => "icons/x.svg",
            Command::ToggleFileTree => "icons/folder-tree.svg",
            Command::ToggleNavigation => "icons/panel-left-open.svg",
            Command::ToggleNotesGraph => "icons/waypoints.svg",
            Command::NewNote => "icons/file-pen.svg",
            Command::ToggleNoteMode => "icons/book-open.svg",
            Command::SaveNote => "icons/save.svg",
            Command::GoToNote => "icons/file-search.svg",
            Command::SearchNotes => "icons/search.svg",
            Command::SearchEverything => "icons/text-search.svg",
            Command::AddResults => crate::ui::ADD_RESULTS_ICON,
            Command::ToggleSectionFill => "icons/stretch-horizontal.svg",
            Command::ToggleTheme => "icons/sun-moon.svg",
            Command::ToggleDock(side) => side.icon_path(),
            Command::ShowPanel(id) => docks::panel(id).map_or("icons/layers.svg", |p| p.icon),
            Command::NextSection => "icons/arrow-right.svg",
            Command::PreviousSection => "icons/arrow-left.svg",
            Command::NewSection => "icons/plus.svg",
            Command::CloseSection => "icons/circle-x.svg",
            Command::SwitchToSection(_) => "icons/layers.svg",
            Command::OpenFolder => "icons/folder-open.svg",
            Command::NewFile => "icons/file-plus.svg",
            Command::NewFolder => "icons/folder-plus.svg",
            Command::Rename => "icons/pencil.svg",
            Command::Duplicate => "icons/copy.svg",
            Command::Trash => "icons/trash.svg",
            Command::CopyRelativePath => "icons/clipboard-copy.svg",
            Command::RevealInFileManager => "icons/folder-search.svg",
            Command::RefreshFileTree => "icons/refresh-cw.svg",
            Command::CollapseAllFolders => "icons/list-collapse.svg",
            Command::Clip(action) => action.icon(),
            Command::CommandPalette => "icons/command.svg",
            Command::Settings => "icons/settings.svg",
            Command::ToggleDeveloperMode => "icons/flask-conical.svg",
            Command::Guide => PaneKind::Guide.icon_path(),
            Command::About => "icons/info.svg",
            Command::Quit => "icons/log-out.svg",
        }
    }
}

/// What can be done to the selected SNS column, in palette order. Adding
/// one is `AddColumn`, per site.
pub const COLUMN_COMMANDS: [Command; 5] = [
    Command::NextColumn,
    Command::PreviousColumn,
    Command::MoveColumnLeft,
    Command::MoveColumnRight,
    Command::CloseColumn,
];

/// The file tree's commands, in palette order.
pub const FILE_COMMANDS: [Command; 10] = [
    Command::OpenFolder,
    Command::NewFile,
    Command::NewFolder,
    Command::Rename,
    Command::Duplicate,
    Command::Trash,
    Command::CopyRelativePath,
    Command::RevealInFileManager,
    Command::RefreshFileTree,
    Command::CollapseAllFolders,
];

/// "Reveal in ..." names the platform's file manager.
fn reveal_title() -> &'static str {
    if cfg!(target_os = "macos") {
        "Reveal in Finder"
    } else if cfg!(windows) {
        "Reveal in File Explorer"
    } else {
        "Reveal in File Manager"
    }
}

/// The context menu of a file tree row, top to bottom.
pub fn file_tree_menu() -> Vec<MenuEntry> {
    use Command::*;
    let c = MenuEntry::Command;
    vec![
        c(NewFile),
        c(NewFolder),
        MenuEntry::Separator,
        c(Rename),
        c(Duplicate),
        c(Trash),
        MenuEntry::Separator,
        c(CopyRelativePath),
        c(RevealInFileManager),
    ]
}

/// The menu bar, left to right.
pub fn menus() -> Vec<MenuSpec> {
    use Command::*;
    use MenuEntry::Separator;
    let menu = |name: &'static str, entries: Vec<MenuEntry>| MenuSpec { name, entries };
    let c = MenuEntry::Command;
    let mut view = vec![
        c(ToggleFileTree),
        c(ToggleNavigation),
        c(ToggleNotesGraph),
        c(ToggleNoteMode),
        c(ToggleSectionFill),
        c(ToggleTheme),
        c(ToggleDock(DockSide::Bottom)),
        c(ToggleDock(DockSide::Right)),
        Separator,
    ];
    view.extend(docks::PANELS.iter().map(|panel| c(ShowPanel(panel.id))));
    view.extend([
        Separator,
        c(Open(PaneKind::Notes)),
        c(Open(PaneKind::Assets)),
        c(Open(PaneKind::Calendar)),
        Separator,
        c(CommandPalette),
    ]);
    let mut browser = vec![
        c(Open(PaneKind::Browser)),
        c(NewBrowserTab),
        c(ClipPage),
    ];
    browser.extend(app_core::ExtractKind::ALL.map(|kind| c(Extract(kind))));
    browser.extend([
        c(Open(PaneKind::Clips)),
        Separator,
        c(Open(PaneKind::Social)),
    ]);
    browser.extend(social::SITES.iter().map(|site| c(AddColumn(site.id))));
    browser.extend([Separator, c(Open(PaneKind::Analytics))]);
    vec![
        menu(
            "File",
            vec![
                c(OpenFolder),
                Separator,
                c(NewNote),
                c(SaveNote),
                c(GoToNote),
                c(SearchNotes),
                c(SearchEverything),
                Separator,
                c(NewFile),
                c(NewFolder),
                Separator,
                c(Open(PaneKind::Notes)),
                c(Open(PaneKind::Converter)),
                Separator,
                c(Settings),
                Separator,
                c(Quit),
            ],
        ),
        menu("View", view),
        menu(
            "Post",
            vec![c(Open(PaneKind::PostEditor)), c(Open(PaneKind::Calendar)), Separator, c(AddResults)],
        ),
        menu("Board", vec![c(Open(PaneKind::Storyboard))]),
        menu("Browser", browser),
        menu(
            "Window",
            vec![
                c(NewTab),
                c(ClosePane),
                c(NextTab),
                c(PreviousTab),
                Separator,
                MenuEntry::Submenu(ARRANGE_HEADING, &ARRANGE_MENU),
                Separator,
                c(NextSection),
                c(PreviousSection),
                Separator,
                c(NewSection),
                c(CloseSection),
            ],
        ),
        menu(
            "Help",
            vec![c(Guide), Separator, c(ToggleDeveloperMode), Separator, c(About)],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn ids_are_unique_and_stable_looking() {
        let all = Command::all();
        let ids: HashSet<String> = all.iter().map(|command| command.id()).collect();
        assert_eq!(ids.len(), all.len());
        for id in &ids {
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'),
                "{id}"
            );
            assert!(id.contains('.'), "{id}");
        }
        assert_eq!(
            Command::Open(PaneKind::PostEditor).id(),
            "view.open.post-editor"
        );
        assert_eq!(Command::SwitchToSection(0).id(), "section.switch.1");
        assert_eq!(Command::ShowPanel("ai").id(), "dock.show.ai");
        assert_eq!(Command::AddColumn("x").id(), "social.add-column.x");
        assert_eq!(Command::NewBrowserTab.id(), "browser.new-tab");
        assert_eq!(Command::NewNote.id(), "notes.new");
        assert_eq!(Command::GoToNote.key(), Some("ctrl-p"));
        assert_eq!(Command::SearchNotes.key(), Some("ctrl-shift-f"));
        assert_eq!(Command::ToggleNoteMode.key(), Some("ctrl-e"));
        assert_eq!(Command::SaveNote.key(), Some("ctrl-s"));
        for command in Command::all() {
            assert_eq!(Command::from_id(&command.id()), Some(command));
        }
        assert_eq!(Command::from_id("app.About"), None);
        assert_eq!(Command::from_id("section.switch.10"), None);
    }

    #[test]
    fn no_two_commands_share_a_key() {
        let mut seen = HashSet::new();
        for command in Command::all() {
            if let Some(key) = command.key() {
                assert!(seen.insert(key), "{key} is bound twice");
            }
        }
        // The keys the design names.
        assert_eq!(Command::CommandPalette.key(), Some("ctrl-shift-p"));
        assert_eq!(Command::ToggleDock(DockSide::Bottom).key(), Some("ctrl-j"));
        assert_eq!(
            Command::ToggleDock(DockSide::Right).key(),
            Some("ctrl-alt-b")
        );
        assert_eq!(Command::ToggleFileTree.key(), Some("ctrl-b"));
        assert_eq!(Command::Open(PaneKind::Notes).key(), Some("ctrl-1"));
        assert_eq!(Command::Open(PaneKind::Converter).key(), Some("ctrl-9"));
        assert_eq!(Command::SwitchToSection(8).key(), Some("alt-9"));
    }

    #[test]
    fn every_view_panel_and_section_has_a_command() {
        let all = Command::all();
        for kind in PaneKind::OPENABLE {
            assert!(all.contains(&Command::Open(kind)));
        }
        assert!(!all.contains(&Command::Open(PaneKind::Welcome)));
        for panel in docks::PANELS {
            assert!(all.contains(&Command::ShowPanel(panel.id)));
        }
        for side in DockSide::ALL {
            assert!(all.contains(&Command::ToggleDock(side)));
        }
        for index in 0..MAX_SECTIONS {
            assert!(all.contains(&Command::SwitchToSection(index)));
        }
    }

    #[test]
    fn file_tree_commands_are_registered_with_scoped_keys() {
        let all = Command::all();
        for command in FILE_COMMANDS {
            assert!(all.contains(&command));
            assert!(command.id().starts_with("file."), "{command:?}");
            assert_eq!(command.category(), "File");
        }
        assert_eq!(Command::OpenFolder.key(), Some("ctrl-o"));
        assert_eq!(Command::OpenFolder.key_context(), None);
        // Keys that would destroy or edit work only act in the tree.
        assert_eq!(Command::Trash.key(), Some("delete"));
        assert_eq!(Command::Trash.key_context(), Some(FILE_TREE_CONTEXT));
        assert_eq!(Command::Rename.key(), Some("f2"));
        assert_eq!(Command::Rename.key_context(), Some(FILE_TREE_CONTEXT));
        for command in all {
            if command.key_context().is_some() {
                assert!(FILE_COMMANDS.contains(&command), "{command:?}");
            }
        }
        assert_eq!(Command::from_id("file.trash"), Some(Command::Trash));
        assert_eq!(Command::Trash.title(Labels::default()), "Move to Trash");
        assert!(
            Command::RevealInFileManager
                .title(Labels::default())
                .starts_with("Reveal in ")
        );
    }

    #[test]
    fn the_tree_menu_and_the_file_menu_come_from_the_registry() {
        let menu = file_tree_menu();
        let commands: Vec<Command> = menu
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Command(command) => Some(*command),
                MenuEntry::Separator | MenuEntry::Submenu(..) => None,
            })
            .collect();
        assert_eq!(
            commands,
            [
                Command::NewFile,
                Command::NewFolder,
                Command::Rename,
                Command::Duplicate,
                Command::Trash,
                Command::CopyRelativePath,
                Command::RevealInFileManager
            ]
        );
        assert_ne!(menu.first(), Some(&MenuEntry::Separator));
        assert_ne!(menu.last(), Some(&MenuEntry::Separator));
        let file = &menus()[0];
        assert_eq!(file.name, "File");
        assert_eq!(file.entries[0], MenuEntry::Command(Command::OpenFolder));
        assert!(file.entries.contains(&MenuEntry::Command(Command::NewFile)));
        // Every file command is in the palette.
        let palette = Command::palette(4);
        for command in FILE_COMMANDS {
            assert!(palette.contains(&command));
        }
    }

    #[test]
    fn the_palette_lists_existing_sections_and_not_itself() {
        let palette = Command::palette(3);
        assert!(!palette.contains(&Command::CommandPalette));
        assert!(palette.contains(&Command::SwitchToSection(2)));
        assert!(!palette.contains(&Command::SwitchToSection(3)));
        for command in [Command::Quit, Command::About, Command::ShowPanel("log")] {
            assert!(palette.contains(&command));
        }
        assert_eq!(palette.len(), Command::all().len() - 1 - (MAX_SECTIONS - 3));
    }

    #[test]
    fn titles_follow_state_and_name_sections() {
        let names = vec!["Social".to_string(), "Story".to_string()];
        let labels = Labels {
            nav_expanded: false,
            section_names: &names,
        };
        assert_eq!(Command::ToggleNavigation.title(labels), "Expand Navigation");
        let expanded = Labels {
            nav_expanded: true,
            ..labels
        };
        assert_eq!(
            Command::ToggleNavigation.title(expanded),
            "Collapse Navigation"
        );
        assert_eq!(
            Command::SwitchToSection(1).title(labels),
            "Switch to Story"
        );
        assert_eq!(
            Command::SwitchToSection(5).title(labels),
            "Switch to Section 6"
        );
        assert_eq!(
            Command::SwitchToSection(0).palette_label(labels),
            "Section: Switch to Social"
        );
        assert_eq!(
            Command::ShowPanel("convert-queue").title(labels),
            "Show Convert Queue"
        );
        assert_eq!(Command::About.title(labels), format!("About {APP_NAME}"));
        assert_eq!(Command::AddColumn("tiktok").title(labels), "Add TikTok Column");
        // Ctrl+T is New Tab now; a page in a Browser pane has no key.
        assert_eq!(Command::NewBrowserTab.key(), None);
        assert_eq!(Command::NewTab.title(labels), "New Tab");
        assert_ne!(Command::NewBrowserTab.title(labels), Command::NewTab.title(labels));
        for site in social::SITES {
            assert!(Command::all().contains(&Command::AddColumn(site.id)));
        }
        assert_eq!(
            Command::ToggleDock(DockSide::Bottom).palette_label(labels),
            "Dock: Toggle Bottom Dock"
        );
        for command in Command::all() {
            assert!(!command.title(labels).is_empty());
            let path = command.icon_path();
            assert!(path.starts_with("icons/") || path.starts_with(crate::assets::BRANDS), "{path}");
        }
    }

    #[test]
    fn the_theme_switch_is_in_the_view_menu_and_the_palette() {
        let toggle = Command::ToggleTheme;
        assert_eq!(toggle.id(), "view.toggle-theme");
        assert_eq!(Command::from_id("view.toggle-theme"), Some(toggle));
        assert_eq!(toggle.title(Labels::default()), "Toggle Light or Dark Theme");
        assert_eq!(toggle.category(), "View");
        assert_eq!(toggle.key(), None);
        assert!(Command::palette(4).contains(&toggle));
        assert!(menus()[1].entries.contains(&MenuEntry::Command(toggle)));
    }

    #[test]
    fn new_tab_has_ctrl_t_and_leads_the_window_menu() {
        let new_tab = Command::NewTab;
        assert_eq!(new_tab.id(), "pane.new-tab");
        assert_eq!(Command::from_id("pane.new-tab"), Some(new_tab));
        assert_eq!(new_tab.title(Labels::default()), "New Tab");
        assert_eq!(new_tab.category(), "Pane");
        assert_eq!(new_tab.palette_label(Labels::default()), "Pane: New Tab");
        assert_eq!(new_tab.key(), Some("ctrl-t"));
        assert_eq!(new_tab.key_context(), None);
        assert_eq!(new_tab.icon_path(), "icons/square-plus.svg");
        assert!(Command::palette(4).contains(&new_tab));
        let window = &menus()[5];
        assert_eq!(window.name, "Window");
        assert_eq!(window.entries[0], MenuEntry::Command(new_tab));

        // A page in a Browser pane keeps its place, without the key.
        let browser = &menus()[4];
        assert_eq!(browser.name, "Browser");
        assert!(browser.entries.contains(&MenuEntry::Command(Command::NewBrowserTab)));
        assert!(Command::palette(4).contains(&Command::NewBrowserTab));
        assert_eq!(Command::from_id("browser.new-tab"), Some(Command::NewBrowserTab));
    }

    #[test]
    fn clip_page_has_ctrl_d_everywhere_and_sits_in_the_browser_menu() {
        let clip = Command::ClipPage;
        assert_eq!(clip.id(), "browser.clip-page");
        assert_eq!(Command::from_id("browser.clip-page"), Some(clip));
        assert_eq!(clip.title(Labels::default()), "Clip Page");
        assert_eq!(clip.palette_label(Labels::default()), "Browser: Clip Page");
        assert_eq!(clip.key(), Some("ctrl-d"));
        // Everywhere, so a page that has the keyboard keeps it reserved.
        assert_eq!(clip.key_context(), None);
        assert!(Command::palette(4).contains(&clip));
        let browser = &menus()[4];
        assert_eq!(browser.name, "Browser");
        let at = browser.entries.iter().position(|entry| *entry == MenuEntry::Command(clip));
        let new_tab = browser
            .entries
            .iter()
            .position(|entry| *entry == MenuEntry::Command(Command::NewBrowserTab));
        assert_eq!(at, new_tab.map(|index| index + 1));
        // The Clips view sits under it, without a key of its own; the
        // nine views before it keep theirs.
        let clips = Command::Open(PaneKind::Clips);
        assert!(browser.entries.contains(&MenuEntry::Command(clips)));
        assert_eq!(clips.id(), "view.open.clips");
        assert_eq!(clips.title(Labels::default()), "Open Clips");
        assert_eq!(clips.key(), None);
        for (index, kind) in PaneKind::OPENABLE[..9].iter().enumerate() {
            let key = Command::Open(*kind).key().map(str::to_string);
            assert_eq!(key, Some(format!("ctrl-{}", index + 1)), "{kind:?}");
        }
    }

    #[test]
    fn extract_commands_sit_under_clip_page_without_keys() {
        use app_core::ExtractKind;
        let ids: Vec<String> = ExtractKind::ALL.map(|kind| Command::Extract(kind).id()).to_vec();
        assert_eq!(
            ids,
            ["browser.extract.text", "browser.extract.links", "browser.extract.table", "browser.extract.list"]
        );
        let titles = ExtractKind::ALL.map(|kind| Command::Extract(kind).title(Labels::default()));
        assert_eq!(titles, ["Extract Text", "Extract Links", "Extract Table", "Pick Similar Items"]);
        let browser = &menus()[4];
        let clip = browser
            .entries
            .iter()
            .position(|entry| *entry == MenuEntry::Command(Command::ClipPage))
            .unwrap();
        for (offset, kind) in ExtractKind::ALL.into_iter().enumerate() {
            let command = Command::Extract(kind);
            assert_eq!(Command::from_id(&command.id()), Some(command));
            assert_eq!(command.category(), "Browser");
            assert_eq!(command.key(), None);
            assert!(Command::palette(4).contains(&command));
            assert_eq!(browser.entries[clip + 1 + offset], MenuEntry::Command(command));
        }
    }

    #[test]
    fn arrange_sits_under_window_with_a_key_for_turn_split_only() {
        let arrange: Vec<Command> = ARRANGE_MENU
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Command(command) => Some(*command),
                _ => None,
            })
            .collect();
        assert_eq!(
            arrange,
            [
                Command::Arrange(Arrangement::Columns),
                Command::Arrange(Arrangement::Rows),
                Command::Arrange(Arrangement::Grid),
                Command::TurnSplit,
                Command::EvenOut,
            ]
        );
        let ids: Vec<String> = arrange.iter().map(|command| command.id()).collect();
        assert_eq!(
            ids,
            ["pane.arrange.columns", "pane.arrange.rows", "pane.arrange.grid", "pane.turn-split", "pane.even-out"]
        );
        let titles: Vec<String> = arrange.iter().map(|command| command.title(Labels::default())).collect();
        assert_eq!(titles, ["Columns", "Rows", "Grid", "Turn Split", "Even Out"]);
        assert_eq!(
            Command::Arrange(Arrangement::Grid).palette_label(Labels::default()),
            "Arrange: Grid"
        );
        for command in &arrange {
            assert_eq!(Command::from_id(&command.id()), Some(*command));
            assert_eq!(command.category(), ARRANGE_HEADING);
            assert_eq!(command.key_context(), None);
            assert!(Command::palette(4).contains(command));
        }
        // Only Turn Split has a key; the layouts are a menu away.
        assert_eq!(Command::TurnSplit.key(), Some("ctrl-alt-r"));
        for command in &arrange[..3] {
            assert_eq!(command.key(), None);
        }
        assert_eq!(Command::EvenOut.key(), None);
        // Window > Arrange, after the tab commands.
        let window = &menus()[5];
        assert_eq!(window.name, "Window");
        let at = window
            .entries
            .iter()
            .position(|entry| *entry == MenuEntry::Submenu(ARRANGE_HEADING, &ARRANGE_MENU))
            .unwrap();
        assert_eq!(window.entries[at - 2], MenuEntry::Command(Command::PreviousTab));
    }

    #[test]
    fn settings_has_ctrl_comma_and_sits_above_quit() {
        let settings = Command::Settings;
        assert_eq!(settings.id(), "app.settings");
        assert_eq!(Command::from_id("app.settings"), Some(settings));
        assert_eq!(settings.title(Labels::default()), "Settings...");
        assert_eq!(settings.category(), "App");
        assert_eq!(settings.palette_label(Labels::default()), "App: Settings...");
        assert_eq!(settings.key(), Some("ctrl-,"));
        assert_eq!(settings.key_context(), None);
        assert_eq!(settings.icon_path(), "icons/settings.svg");
        assert!(Command::palette(4).contains(&settings));
        let file = &menus()[0];
        assert_eq!(file.name, "File");
        let entries = &file.entries;
        assert_eq!(
            entries[entries.len() - 4..],
            [
                MenuEntry::Separator,
                MenuEntry::Command(settings),
                MenuEntry::Separator,
                MenuEntry::Command(Command::Quit)
            ]
        );
    }

    #[test]
    fn every_action_of_an_sns_column_has_a_command_in_the_palette() {
        let ids: Vec<String> = COLUMN_COMMANDS.iter().map(|command| command.id()).collect();
        assert_eq!(
            ids,
            [
                "social.next-column",
                "social.previous-column",
                "social.move-column-left",
                "social.move-column-right",
                "social.close-column"
            ]
        );
        let palette = Command::palette(4);
        for command in COLUMN_COMMANDS {
            assert_eq!(Command::from_id(&command.id()), Some(command));
            assert_eq!(command.category(), "Social");
            assert!(palette.contains(&command), "{command:?}");
            // No key taken from a view; the palette and the row reach them.
            assert_eq!(command.key(), None);
        }
        assert_eq!(Command::CloseColumn.palette_label(Labels::default()), "Social: Close Column");
        // Adding and clipping were there already.
        assert!(palette.contains(&Command::AddColumn("x")));
        assert_eq!(Command::ClipPage.key(), Some("ctrl-d"));
        // Ctrl+PageDown and PageUp still step the columns of a focused pane.
        assert_eq!(Command::NextTab.key(), Some("ctrl-pagedown"));
    }

    #[test]
    fn the_guide_has_f1_and_leads_the_help_menu() {
        let guide = Command::Guide;
        assert_eq!(guide.id(), "help.guide");
        assert_eq!(Command::from_id("help.guide"), Some(guide));
        assert_eq!(guide.title(Labels::default()), "Guide");
        assert_eq!(guide.category(), "Help");
        assert_eq!(guide.palette_label(Labels::default()), "Help: Guide");
        assert_eq!(guide.key(), Some("f1"));
        assert_eq!(guide.key_context(), None);
        assert_eq!(guide.icon_path(), PaneKind::Guide.icon_path());
        assert!(Command::palette(4).contains(&guide));
        let help = &menus()[6];
        assert_eq!(help.name, "Help");
        assert_eq!(help.entries[0], MenuEntry::Command(guide));
        // The guide is not one of the views a key or the rail's list opens.
        assert!(!PaneKind::OPENABLE.contains(&PaneKind::Guide));
        assert!(!Command::all().contains(&Command::Open(PaneKind::Guide)));
    }

    #[test]
    fn search_everything_has_ctrl_k_alt_space_and_sits_by_go_to_note() {
        let search = Command::SearchEverything;
        assert_eq!(search.id(), "search.everything");
        assert_eq!(Command::from_id("search.everything"), Some(search));
        assert_eq!(search.title(Labels::default()), "Search Everything...");
        assert_eq!(search.palette_label(Labels::default()), "App: Search Everything...");
        assert_eq!(search.key(), Some("ctrl-k"));
        assert_eq!(search.second_key(), Some("alt-space"));
        assert_eq!(search.key_context(), None);
        assert!(Command::palette(4).contains(&search));
        // In the File menu, right under Go to Note and Search in Notes.
        let file = &menus()[0].entries;
        let go_to = file.iter().position(|entry| *entry == MenuEntry::Command(Command::GoToNote)).unwrap();
        assert_eq!(
            file[go_to..go_to + 3],
            [
                MenuEntry::Command(Command::GoToNote),
                MenuEntry::Command(Command::SearchNotes),
                MenuEntry::Command(search)
            ]
        );
        // The pickers keep their keys.
        assert_eq!(Command::GoToNote.key(), Some("ctrl-p"));
        assert_eq!(Command::SearchNotes.key(), Some("ctrl-shift-f"));
        assert_eq!(Command::CommandPalette.key(), Some("ctrl-shift-p"));
    }

    #[test]
    fn second_keys_are_taken_by_nothing_else() {
        let mut keys: HashSet<&str> = Command::all().into_iter().filter_map(Command::key).collect();
        for command in Command::all() {
            if let Some(key) = command.second_key() {
                assert!(command.key().is_some(), "{command:?} has a second key and no first");
                assert!(keys.insert(key), "{key} is bound twice");
            }
        }
    }

    #[test]
    fn every_view_can_be_put_where_the_user_says_from_the_palette() {
        let palette = Command::palette(4);
        for kind in PaneKind::OPENABLE {
            for placement in Placement::ALL {
                let command = Command::OpenAt(kind, placement);
                assert!(palette.contains(&command), "{command:?}");
                assert_eq!(Command::from_id(&command.id()), Some(command));
                assert_eq!(command.key(), None);
                assert_eq!(command.category(), "View");
                assert_eq!(command.icon_path(), kind.icon_path());
            }
        }
        assert_eq!(
            Command::OpenAt(PaneKind::Calendar, Placement::Right).id(),
            "view.open-right.calendar"
        );
        assert_eq!(
            Command::OpenAt(PaneKind::Notes, Placement::NewTab).title(Labels::default()),
            "Open Notes in New Tab"
        );
        assert!(!Command::all().contains(&Command::OpenAt(PaneKind::Welcome, Placement::Here)));
    }

    #[test]
    fn every_command_icon_is_in_the_bundled_set() {
        use gpui_kit::AssetSource as _;
        for command in Command::all() {
            let path = command.icon_path();
            let found = crate::assets::Assets.load(path).ok().flatten();
            assert!(found.is_some(), "{command:?}: no icon at {path}");
        }
    }

    #[test]
    fn menus_hold_commands_once_each_and_no_stray_separators() {
        let menus = menus();
        let names: Vec<&str> = menus.iter().map(|menu| menu.name).collect();
        assert_eq!(
            names,
            ["File", "View", "Post", "Board", "Browser", "Window", "Help"]
        );
        for menu in &menus {
            let mut seen = HashSet::new();
            // A submenu's entries follow the same rules, and count as the
            // menu's own.
            let mut lists = vec![menu.entries.as_slice()];
            while let Some(entries) = lists.pop() {
                assert!(!entries.is_empty());
                assert_ne!(entries.first(), Some(&MenuEntry::Separator));
                assert_ne!(entries.last(), Some(&MenuEntry::Separator));
                for pair in entries.windows(2) {
                    assert!(pair != [MenuEntry::Separator, MenuEntry::Separator]);
                }
                for entry in entries {
                    match entry {
                        MenuEntry::Command(command) => {
                            assert!(seen.insert(*command), "{command:?} twice in {}", menu.name);
                            assert!(Command::all().contains(command));
                        }
                        MenuEntry::Submenu(_, inner) => lists.push(*inner),
                        MenuEntry::Separator => {}
                    }
                }
            }
        }
        // The docks and every panel are reachable from View.
        let view = &menus[1].entries;
        assert!(view.contains(&MenuEntry::Command(Command::ToggleDock(DockSide::Right))));
        assert!(view.contains(&MenuEntry::Command(Command::ShowPanel("terminal"))));
        assert!(view.contains(&MenuEntry::Command(Command::CommandPalette)));
        assert!(
            menus[6]
                .entries
                .contains(&MenuEntry::Command(Command::About))
        );
    }
}
