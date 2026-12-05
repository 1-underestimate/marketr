//! The look of the shell in one place: sizes, radii, gaps, colours and the
//! theme install. Change a number here and rebuild to see it.
//!
//! Colours live in the theme config (see `DARK_ACCENT`, `LIGHT_ACCENT`,
//! `DARK_SURFACES` and `LIGHT_SURFACES`), so library components and the
//! shell's own chrome read the same values and a light/dark switch reloads
//! them. Both themes carry the orange into their surfaces: an orange black
//! and an orange white. The shell reads surfaces through `canvas`, `card`
//! and `strip` below.

use std::rc::Rc;

use app_core::boards::Color;
use gpui_kit::base::{ResizeHandleContext, ResizeHandleRenderer, ResizeHandleState};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeRegistry};
use gpui_kit::*;

// Window at startup.
pub const WINDOW_WIDTH: f32 = 1440.;
pub const WINDOW_HEIGHT: f32 = 900.;
/// The window cannot get smaller than this, so the menus, the window
/// buttons and the navigation rail always fit.
pub const WINDOW_MIN_WIDTH: f32 = 760.;
pub const WINDOW_MIN_HEIGHT: f32 = 500.;

// Theme radii: controls (buttons, inputs, menus rows) and large surfaces
// (dialogs, popovers). Rounded pills use the theme's "full" radius.
pub const THEME_RADIUS: usize = 10;
pub const THEME_RADIUS_LG: usize = 14;
/// Radius that turns any small control into a pill.
pub const PILL_RADIUS: f32 = 999.;
/// Thickness of divider lines in the navigation rail.
pub const HAIRLINE: f32 = 1.;

// Title bar (menus left, product name and Settings right) and status bar.
pub const TITLE_BAR_HEIGHT: f32 = 38.;
pub const TITLE_BAR_GAP: f32 = 8.;
/// Room on each side of the Settings button, between the product name and
/// the window buttons.
pub const TITLE_BAR_SETTINGS_GAP: f32 = 4.;
pub const STATUS_BAR_HEIGHT: f32 = 26.;
pub const STATUS_DOT: f32 = 6.;
/// Between the status dot and the section name.
pub const STATUS_GAP: f32 = 6.;
/// Padding left and right of a text mark in the status bar ("DEV").
pub const STATUS_MARK_PADDING_X: f32 = 6.;
/// Narrowest an SNS column gets: about a phone's width, so each site
/// keeps its phone layout. Columns that do not fit are a tab away.
pub const SOCIAL_COLUMN_MIN_WIDTH: f32 = 340.;
/// A pane opening: how long its neighbour takes to make room for it while
/// it fades in, and how far inside its place it starts before growing into
/// it. A pane closing: how long it takes to fade out while its neighbour
/// takes its room. After either, the layout waits `PANE_SETTLE_MS` more
/// before it goes back to plain panes, so the last frame is always drawn.
pub const PANE_ENTER_MS: u64 = 200;
pub const PANE_ENTER_INSET: f32 = 14.;
pub const PANE_EXIT_MS: u64 = 150;
pub const PANE_SETTLE_MS: u64 = 30;
/// A tab added to a strip opens from nothing to its width and fades in; a
/// closed one shrinks and fades. The width it opens to is a guess from its
/// title (`TAB_GLYPH_WIDTH` a letter, `TAB_WIDE_GLYPH_WIDTH` a wide one
/// such as kana), since the text is only measured when it is drawn.
pub const TAB_ENTER_MS: u64 = 180;
pub const TAB_EXIT_MS: u64 = 140;
// Motion (`motion.rs`, `shell/frame_motion.rs`): the one table of how long
// things take to move, with the pane and tab times above. A thing comes in
// from the edge it lives on and leaves the way it came, eased with
// `settle`; what it pushes aside moves in the same frames; nothing takes
// longer than `MOTION_MAX_MS` (`docs/map/design.md`, "動き").
/// The longest any motion may take.
pub const MOTION_MAX_MS: u64 = 200;
/// The file tree and the docks gliding in from their edge, and back out.
pub const EDGE_ENTER_MS: u64 = 200;
pub const EDGE_EXIT_MS: u64 = 150;
/// Panes gliding from where they were to where Columns, Rows, Grid, Turn
/// Split or Even Out put them.
pub const ARRANGE_GLIDE_MS: u64 = 200;
pub const TAB_GLYPH_WIDTH: f32 = 7.;
pub const TAB_WIDE_GLYPH_WIDTH: f32 = 13.;
/// What a tab holds beside its title: icon and close button.
pub const TAB_ICON_WIDTH: f32 = 16.;
pub const TAB_CLOSE_WIDTH: f32 = 22.;
/// The graph view. Margin around the graph as a share of the pane; a
/// note's dot (its radius, and how much links add at most); the lines; and
/// when notes are named without the pointer on them (all of them up to
/// this many notes, else those with at least this many links).
pub const GRAPH_MARGIN: f32 = 0.08;
pub const GRAPH_DOT_RADIUS: f32 = 3.5;
pub const GRAPH_DOT_GROWTH: f32 = 5.;
pub const GRAPH_LINE_WIDTH: f32 = 1.;
pub const GRAPH_LABEL_GAP: f32 = 5.;
pub const GRAPH_LABEL_HALF_HEIGHT: f32 = 8.;
/// From this far right (0 to 1), a note's name goes left of its dot.
pub const GRAPH_LABEL_FLIP_FROM: f32 = 0.72;
pub const GRAPH_NAME_ALL_UP_TO: usize = 60;
pub const GRAPH_NAME_FROM_LINKS: usize = 4;
/// The Log panel: space between entries, the width of the "how long ago"
/// column, and how far the level dot sits below the top of its line.
pub const LOG_ROW_GAP: f32 = 4.;
pub const LOG_AGE_WIDTH: f32 = 30.;
pub const LOG_DOT_TOP: f32 = 5.;
/// Widest a note's text gets: a readable line however wide the pane is.
pub const NOTE_MAX_WIDTH: f32 = 820.;
/// Space left and right of a note's text, and above and below its preview.
pub const NOTE_PADDING_X: f32 = 28.;
pub const NOTE_PADDING_Y: f32 = 18.;
/// The editor's own padding, taken off so source and preview line up.
pub const NOTE_EDITOR_INSET: f32 = 28.;
/// Size of a note's source text.
pub const NOTE_TEXT_SIZE: f32 = 15.;
/// Height of the line above a note with its path and whether it is saved.
pub const NOTE_HEADER_HEIGHT: f32 = 26.;
/// How faint the mark of a column that is not the selected one is.
pub const TAB_MARK_IDLE_OPACITY: f32 = 0.6;
/// Narrowest a page or column tab gets in a strip with several tabs, so
/// each stays big enough to click.
pub const PAGE_TAB_MIN_WIDTH: f32 = 64.;
/// Corner radius of an external tool's card in the Developer panel.
pub const TOOL_CARD_RADIUS: f32 = 12.;
/// Width of a box that asks before something risky.
pub const CONFIRM_WIDTH: f32 = 460.;

// Navigation rail (left). Collapsed: a column of icons with tooltips.
// Expanded: one row per entry with its icon and name. The icons keep their
// place between the two, so the toggle and every entry stay under the hand.
/// Width when collapsed: one entry plus an even inset on each side.
pub const NAV_WIDTH: f32 = 44.;
/// Width when expanded: room for the longest view name.
pub const NAV_EXPANDED_WIDTH: f32 = 184.;
pub const NAV_PADDING_Y: f32 = 8.;
/// Height of every entry; collapsed, its width too.
pub const NAV_ENTRY_SIZE: f32 = 32.;
pub const NAV_ICON_SIZE: f32 = 16.;
pub const NAV_ENTRY_GAP: f32 = 4.;
pub const NAV_ENTRY_RADIUS: f32 = 10.;
/// Between an entry's icon and its name.
pub const NAV_LABEL_GAP: f32 = 10.;
/// Divider ends held back from the entry edges (20px long when collapsed).
pub const NAV_DIVIDER_INSET: f32 = 6.;
/// Fill of the active view's entry on hover and press; at rest the button
/// library tints it at 20%.
pub const ACTIVE_ENTRY_HOVER_ALPHA: f32 = 0.28;
pub const ACTIVE_ENTRY_PRESS_ALPHA: f32 = 0.36;

// Floating cards (panes and the sidebar) and the gaps between them.
pub const GAP: f32 = 8.;
pub const CARD_RADIUS: f32 = 12.;
pub const CARD_BORDER: f32 = 1.;
/// Opacity of the orange border around the focused pane; below the lit tab,
/// so the tab leads and the border supports it.
pub const FOCUS_BORDER_ALPHA: f32 = 0.6;

// Sidebar.
pub const SIDEBAR_WIDTH: f32 = 240.;
pub const SIDEBAR_MIN_WIDTH: f32 = 160.;
pub const SIDEBAR_MAX_WIDTH: f32 = 480.;
pub const SIDEBAR_HEADER_HEIGHT: f32 = 32.;
pub const SIDEBAR_HEADER_PADDING_X: f32 = 14.;
/// Inset of the tree inside its card; keeps rows clear of the round corners.
pub const SIDEBAR_PADDING: f32 = 6.;
pub const TREE_INDENT: f32 = 14.;
pub const TREE_ROW_INSET: f32 = 10.;
/// Between a tree row's icon and its name.
pub const TREE_ICON_GAP: f32 = 8.;
pub const ROW_RADIUS: f32 = 8.;
/// Height of every file tree row; one height for all, so the list can be
/// virtualised (only the rows in view are built).
pub const TREE_ROW_HEIGHT: f32 = 26.;
/// File tree row text, a step under the 14px body text.
pub const TREE_TEXT_SIZE: f32 = 13.;
/// Kind icon at the start of a file tree row.
pub const TREE_ICON_SIZE: f32 = 14.;
/// Room right of a row's name, so it never touches the scrollbar.
pub const TREE_ROW_PADDING_RIGHT: f32 = 8.;
/// Opacity of an ignored or hidden entry's row.
pub const TREE_DIM_OPACITY: f32 = 0.5;
/// The file tree header's buttons (New File, New Folder, Refresh, Collapse
/// All): square, with a small icon, close together.
pub const TREE_HEADER_BUTTON_SIZE: f32 = 22.;
pub const TREE_HEADER_ICON_SIZE: f32 = 14.;
pub const TREE_HEADER_BUTTON_GAP: f32 = 2.;
/// Right inset of the header's buttons; smaller than the title's, as the
/// buttons carry their own padding.
pub const TREE_HEADER_PADDING_RIGHT: f32 = 6.;
/// Empty state (no folder open): icon size, the gap between icon, line and
/// button, and the padding around them.
pub const TREE_EMPTY_ICON_SIZE: f32 = 28.;
pub const TREE_EMPTY_GAP: f32 = 10.;
pub const TREE_EMPTY_PADDING: f32 = 16.;
/// Height of the name field in a row being renamed or created.
pub const TREE_EDIT_HEIGHT: f32 = 22.;
/// The bubble under a name field that says why the name cannot be used.
pub const TREE_EDIT_ERROR_MAX_WIDTH: f32 = 260.;
pub const TREE_EDIT_ERROR_PADDING_X: f32 = 8.;
pub const TREE_EDIT_ERROR_PADDING_Y: f32 = 4.;
/// Gap between the name field's row and the bubble under it.
pub const TREE_EDIT_ERROR_OFFSET: f32 = 2.;
/// Widest the opened file's path gets in the status bar before it is
/// shortened.
pub const STATUS_PATH_MAX_WIDTH: f32 = 480.;

// Docks: rounded cards like the file tree, the right one full height beside
// the panes, the bottom one under the panes (between the tree and the right
// dock). Sizes are the dock's slot, its half-gap padding included, as the
// file tree's width is.
/// Right dock width when first shown, and the range a drag can set.
pub const DOCK_RIGHT_WIDTH: f32 = 320.;
pub const DOCK_RIGHT_MIN_WIDTH: f32 = 200.;
pub const DOCK_RIGHT_MAX_WIDTH: f32 = 640.;
/// Bottom dock height when first shown, and the range a drag can set.
pub const DOCK_BOTTOM_HEIGHT: f32 = 240.;
pub const DOCK_BOTTOM_MIN_HEIGHT: f32 = 120.;
pub const DOCK_BOTTOM_MAX_HEIGHT: f32 = 560.;
/// What a dock always leaves the panes beside it (a pane's minimum width).
pub const DOCK_KEEP_PANE_WIDTH: f32 = 320.;
/// What the bottom dock always leaves the pane cards above it.
pub const DOCK_KEEP_PANE_HEIGHT: f32 = 160.;
/// Header with the panel tabs; as tall as the file tree's header.
pub const DOCK_HEADER_HEIGHT: f32 = SIDEBAR_HEADER_HEIGHT;
/// Inset of the first tab and the hide button from the card's sides.
pub const DOCK_HEADER_PADDING_X: f32 = 6.;
/// A panel tab: a compact pill with icon and title.
pub const DOCK_TAB_HEIGHT: f32 = 24.;
pub const DOCK_TAB_PADDING_X: f32 = 8.;
/// Between neighbouring panel tabs.
pub const DOCK_TAB_GAP: f32 = 2.;
/// Between a panel tab's icon and its title.
pub const DOCK_TAB_ICON_GAP: f32 = 6.;
pub const DOCK_TAB_TEXT_SIZE: f32 = 12.;
/// Side of the dock toggles at the right end of the status bar.
pub const STATUS_TOGGLE_SIZE: f32 = 20.;
pub const STATUS_TOGGLE_ICON_SIZE: f32 = 14.;
/// Between the two dock toggles.
pub const STATUS_TOGGLE_GAP: f32 = 2.;
// Command palette: a dialog near the top of the window, over the panes.
/// Width of the palette; a narrow window shrinks it.
pub const PALETTE_WIDTH: f32 = 560.;
/// Tallest the list grows before it scrolls (about ten rows).
pub const PALETTE_LIST_MAX_HEIGHT: f32 = 360.;
/// The About box.
pub const ABOUT_WIDTH: f32 = 360.;
/// Between the About box's lines.
pub const ABOUT_GAP: f32 = 6.;
/// The Settings dialog; a narrow window shrinks it.
pub const SETTINGS_WIDTH: f32 = 480.;
/// Between its groups (Appearance, Layout, Developer) and the last line.
pub const SETTINGS_GROUP_GAP: f32 = 18.;
/// Between a group's name and its rows, and between rows.
pub const SETTINGS_ROW_GAP: f32 = 2.;
/// Above and below a row's text.
pub const SETTINGS_ROW_PADDING_Y: f32 = 4.;
/// Between a setting's name and the line on what it does.
pub const SETTINGS_LABEL_GAP: f32 = 1.;
/// Between a setting's text and its control.
pub const SETTINGS_CONTROL_GAP: f32 = 16.;
/// Dock panel placeholders: an input line, a list row and an avatar.
pub const PLACEHOLDER_FIELD_HEIGHT: f32 = 28.;
pub const PLACEHOLDER_ROW_HEIGHT: f32 = 32.;
pub const PLACEHOLDER_AVATAR_SIZE: f32 = 24.;

// Section row: one filled chip per section, floating on the canvas above
// the pane cards. Solid, pill-shaped and detached, so they never read as the
// pane tabs below, which are attached to their cards and textured. The
// current section is filled orange; the others the theme's warm fill.
/// Height of the row; matches the sidebar header, so the chips sit level
/// with the workspace title.
pub const SECTION_ROW_HEIGHT: f32 = 32.;
/// From the window edge to the first section chip.
pub const SECTION_ROW_PADDING_X: f32 = 10.;
/// Height of a chip; the rest of the row is air above and below it.
pub const SECTION_TAB_HEIGHT: f32 = 26.;
pub const SECTION_TAB_PADDING_RIGHT: f32 = 12.;
pub const SECTION_TAB_GAP: f32 = 6.;
/// Between the number badge and the name.
pub const SECTION_TAB_LABEL_GAP: f32 = 7.;
/// Tabs shrink (the name ellipsizes) down to this when the row is full:
/// a circle around the number badge, so all nine fit at the minimum window
/// width.
pub const SECTION_TAB_MIN_WIDTH: f32 = SECTION_TAB_HEIGHT;
pub const SECTION_TAB_MAX_WIDTH: f32 = 200.;
/// Whether the section chips start out stretched to share the whole row.
/// When false they keep their natural width (up to the maximum) at the
/// left. The View menu switches between the two while the app runs.
pub const SECTION_TABS_FILL: bool = false;
/// The number badge: a circle concentric with the chip's round left end.
pub const SECTION_BADGE_SIZE: f32 = 18.;
/// Drop ring around a chip while a pane tab is dragged over it: its gap to
/// the chip and its width. Outside the chip, so it shows on the orange one.
pub const SECTION_DROP_RING_GAP: f32 = 1.;
pub const SECTION_DROP_RING_WIDTH: f32 = 2.;

// Pane tab strip: one compact browser-like tab per pane card.
pub const TAB_STRIP_HEIGHT: f32 = 34.;
/// Room left of the tab: the foot plus a short straight run of strip, so the
/// curve stays clear of the card's border.
pub const TAB_STRIP_PADDING_X: f32 = 12.;
pub const TAB_HEIGHT: f32 = 26.;
/// Label size of a pane tab: a step under the section tabs' 14px.
pub const TAB_TEXT_SIZE: f32 = 13.;
pub const TAB_RADIUS: f32 = 8.;
/// Radius of the curves where the focused tab flares into its card.
pub const TAB_FOOT: f32 = 6.;
pub const TAB_PADDING_LEFT: f32 = 10.;
pub const TAB_PADDING_RIGHT: f32 = 4.;
pub const TAB_GAP: f32 = 8.;
pub const TAB_MAX_WIDTH: f32 = 240.;
/// Orange at the top of the focused tab (fades out downward).
pub const TAB_GLOW_ALPHA: f32 = 0.20;
/// Opacity of the close button: on the focused tab at rest, on other tabs
/// at rest (0 hides it until the pointer is on the tab), and under the
/// pointer.
pub const CLOSE_FOCUSED_OPACITY: f32 = 0.55;
pub const CLOSE_IDLE_OPACITY: f32 = 0.;
pub const CLOSE_HOVER_OPACITY: f32 = 1.;

// Finish of the focused pane tab.
/// Where the glow has faded out, from the top (0) to the foot (1). Keeps
/// the colour in the top half, like light catching the edge.
pub const GLOW_END: f32 = 0.55;
/// Diagonal hatch texture: line width and gap in pixels, and its opacity
/// (orange on the focused pane tab). It fades out toward the foot, so the
/// tab melts into its body.
pub const HATCH_WIDTH: f32 = 1.;
pub const HATCH_INTERVAL: f32 = 5.;
pub const HATCH_ALPHA: f32 = 0.16;
/// Where the hatch starts fading and where it is gone, from the top (0).
pub const HATCH_FADE_START: f32 = 0.0;
pub const HATCH_FADE_END: f32 = 0.70;
/// Bright line along the top edge, fading out at both ends (orange on the
/// focused pane tab).
pub const HIGHLIGHT_HEIGHT: f32 = 1.;
pub const HIGHLIGHT_ALPHA: f32 = 0.5;

// A pane under a dragged tab: an orange glow from the top of the card.
/// Orange at the top, and where it has faded out (0 top, 1 bottom).
pub const PANE_DROP_GLOW_ALPHA: f32 = 0.14;
pub const PANE_DROP_GLOW_END: f32 = 0.4;

// Tab drag preview.
pub const PREVIEW_HEIGHT: f32 = 30.;
pub const PREVIEW_PADDING_X: f32 = 12.;
pub const PREVIEW_RADIUS: f32 = 10.;
pub const PREVIEW_OPACITY: f32 = 0.95;

// The empty tab's chooser: a column centred in the pane, a heading, then a
// tile per view that works in a grid, then a chip per view still a sketch.
/// Widest the chooser's column gets, however wide the pane.
pub const NEW_TAB_MAX_WIDTH: f32 = 640.;
/// Room between the pane's edges and the chooser.
pub const NEW_TAB_PADDING: f32 = 20.;
/// Between the heading and the tiles.
pub const NEW_TAB_HEADING_GAP: f32 = 16.;
/// Between the heading and the line under it.
pub const NEW_TAB_TITLE_GAP: f32 = 2.;
/// Narrowest a tile gets: below it the grid has a column less.
pub const NEW_TAB_TILE_MIN_WIDTH: f32 = 168.;
/// Most tile columns the grid has.
pub const NEW_TAB_MAX_COLUMNS: usize = 3;
/// Between tiles, across and down.
pub const NEW_TAB_TILE_GAP: f32 = 10.;
/// Inside a tile, around its content.
pub const NEW_TAB_TILE_PADDING: f32 = 12.;
/// Corner radius of a tile; under the pane card's, as it sits inside it.
pub const NEW_TAB_TILE_RADIUS: f32 = 10.;
/// Between a tile's lines: the icon row, the title and the summary.
pub const NEW_TAB_TILE_LINE_GAP: f32 = 2.;
/// A view's icon in its tile.
pub const NEW_TAB_ICON_SIZE: f32 = 18.;
/// Extra room under a tile's icon row, before the title.
pub const NEW_TAB_ICON_GAP: f32 = 6.;
/// Between the tiles and the group of sketches under them.
pub const NEW_TAB_GROUP_GAP: f32 = 24.;
/// Between the sketches' label, with the line under it, and their chips.
pub const NEW_TAB_CHIPS_GAP: f32 = 8.;
/// Between chips, across and down.
pub const NEW_TAB_CHIP_GAP: f32 = 6.;
/// Inside a chip: left and right of its content, and above and below it.
pub const NEW_TAB_CHIP_PADDING_X: f32 = 10.;
pub const NEW_TAB_CHIP_PADDING_Y: f32 = 4.;
/// A sketch's icon in its chip.
pub const NEW_TAB_CHIP_ICON_SIZE: f32 = 13.;
/// Between a chip's icon and its title.
pub const NEW_TAB_CHIP_ICON_GAP: f32 = 6.;

// The Storyboard pane: the board, and the text beside it (or under it).
/// What the board draws in, ink first (the theme's text colour). The others
/// are the same on both themes and read on both cards.
pub const BOARD_COLORS: [(&str, Color); 5] = [
    ("Ink", Color::Ink),
    ("Red", Color::Fixed(0xE5484D)),
    ("Green", Color::Fixed(0x2E9B57)),
    ("Blue", Color::Fixed(0x3B82F6)),
    ("Violet", Color::Fixed(0xA855F7)),
];
/// Lowest contrast a board colour has on a card.
#[cfg(test)]
pub const BOARD_MIN_CONTRAST: f32 = 3.;
/// The three widths of a stroke, and the text size each one stands for.
pub const BOARD_WIDTHS: [(&str, f32, f32); 3] =
    [("Small", 2., 16.), ("Medium", 4., 24.), ("Large", 8., 40.)];
/// Height of a line of board text, as a share of its size.
pub const BOARD_LINE_HEIGHT: f32 = 1.35;
/// Between the dots of the grid, in board units; how big a dot is on the
/// screen and how strong. Below the last (pixels between dots) they would
/// crowd, and are left out.
pub const BOARD_GRID_STEP: f32 = 24.;
pub const BOARD_GRID_DOT: f32 = 2.;
pub const BOARD_GRID_ALPHA: f32 = 0.18;
pub const BOARD_GRID_MIN_GAP: f32 = 14.;
/// Points of a stroke closer than this on the screen are not drawn.
pub const BOARD_LINE_STEP: f32 = 0.75;
/// Around a board that is fitted in its view.
pub const BOARD_FIT_MARGIN: f32 = 56.;
/// Between a selected item and its outline.
pub const BOARD_OUTLINE_GAP: f32 = 4.;
/// Fill of the rectangle that selects.
pub const BOARD_BAND_ALPHA: f32 = 0.10;
/// How far a wheel's line scrolls, and how much a scrolled pixel zooms.
pub const BOARD_SCROLL_LINE: f32 = 24.;
pub const BOARD_ZOOM_PER_PIXEL: f32 = 0.0016;
/// The text being typed: room right of it for the caret and the next
/// letters, and its least width.
pub const BOARD_EDIT_ROOM: f32 = 24.;
pub const BOARD_EDIT_MIN_WIDTH: f32 = 48.;
/// The text field's own padding left and right of its text.
pub const BOARD_EDIT_INSET: f32 = 4.;
/// The bars on the board (tools, zoom): from the board's edges, inside
/// them, between their buttons, and their corners.
pub const BOARD_BAR_MARGIN: f32 = 10.;
pub const BOARD_BAR_PADDING: f32 = 4.;
pub const BOARD_BAR_GAP: f32 = 2.;
pub const BOARD_BAR_RADIUS: f32 = 10.;
/// Height of the line between a bar's groups.
pub const BOARD_BAR_DIVIDER: f32 = 16.;
/// A button of a bar; a colour's dot in it, and the ring around the current
/// one.
pub const BOARD_BUTTON_SIZE: f32 = 26.;
pub const BOARD_SWATCH_SIZE: f32 = 14.;
pub const BOARD_SWATCH_RING: f32 = 2.;
/// The dots that stand for the three widths.
pub const BOARD_WIDTH_DOTS: [f32; 3] = [4., 7., 11.];
/// Width of the zoom's button, so it does not jump with the number.
pub const BOARD_ZOOM_WIDTH: f32 = 48.;
/// Narrowest a Storyboard pane has its text beside the board; below, the
/// text is under it.
pub const STORYBOARD_SIDE_MIN_WIDTH: f32 = 620.;
/// The board's share of the pane at first.
pub const STORYBOARD_BOARD_SHARE: f32 = 2. / 3.;
/// What a drag on the gap leaves the board and the text.
pub const STORYBOARD_PART_MIN: f32 = 120.;

// The board's shapes, handles, images, note cards and boards.
/// How strongly a filled rectangle or ellipse shows its colour inside.
pub const BOARD_FILL_ALPHA: f32 = 0.18;
/// A handle of the selection: its size on the screen, the corners of a
/// box's handles and the ring around each.
pub const BOARD_HANDLE_SIZE: f32 = 9.;
pub const BOARD_HANDLE_RADIUS: f32 = 2.;
pub const BOARD_HANDLE_BORDER: f32 = 1.5;
/// How strongly the box around several selected items shows.
pub const BOARD_GROUP_ALPHA: f32 = 0.5;
/// The tile where an image is loading or cannot be read: its corners, the
/// room inside it and the size of the path it says, on the screen.
pub const BOARD_TILE_RADIUS: f32 = 4.;
pub const BOARD_TILE_PADDING: f32 = 8.;
pub const BOARD_TILE_TEXT: f32 = 12.;
/// A note card, in board units (it grows with the zoom): its corners, the
/// room inside it, between its parts, and the sizes of its site, title and
/// lines. Below the last (pixels) its text is too small to read and is
/// left out.
pub const BOARD_CARD_RADIUS: f32 = 8.;
pub const BOARD_CARD_PADDING: f32 = 12.;
pub const BOARD_CARD_GAP: f32 = 4.;
pub const BOARD_CARD_SITE: f32 = 11.;
pub const BOARD_CARD_TITLE: f32 = 15.;
pub const BOARD_CARD_TEXT: f32 = 12.;
pub const BOARD_CARD_LEAST_TEXT: f32 = 4.;
/// How much of the board in view a placed image takes at most, and the
/// size one that cannot be read is placed at (board units).
pub const BOARD_IMAGE_ROOM: f32 = 0.6;
pub const BOARD_IMAGE_UNREAD: (f32, f32) = (320., 240.);
/// The most pixels an image on a board keeps on its longer side once read:
/// sharp at the zoom a board is worked at, and at most 16 MB each, which
/// stay while the app runs.
pub const BOARD_IMAGE_MAX_SIDE: u32 = 2048;
/// The list over the board to place an image or a note from: its width
/// and the most its rows take.
pub const BOARD_PANEL_WIDTH: f32 = 340.;
pub const BOARD_PANEL_LIST_HEIGHT: f32 = 280.;
/// The name field of a new board: the room inside it and between its parts.
pub const BOARD_NAME_PADDING: f32 = 10.;
pub const BOARD_NAME_GAP: f32 = 8.;
/// The board switcher in a Storyboard pane's strip: between the name and
/// its arrow, and the most the name takes before it is cut.
pub const BOARD_SWITCHER_GAP: f32 = 4.;
pub const BOARD_SWITCHER_MAX_WIDTH: f32 = 160.;

// The Asset Library: a bar with the search, the sort and the thumbnail
// sizes, a row of kind filters, a grid of square thumbnails with each
// file's name under it, and a line at the bottom for the selected file.
/// Narrowest a tile gets at each thumbnail size; tiles grow to fill a row.
pub const ASSET_TILE_SMALL: f32 = 96.;
pub const ASSET_TILE_MEDIUM: f32 = 140.;
pub const ASSET_TILE_LARGE: f32 = 208.;
/// Thumbnails are decoded this much bigger than the narrowest tile, so a
/// tile that grew to fill its row stays sharp.
pub const ASSET_THUMB_OVERSAMPLE: f32 = 1.4;
/// Between tiles, across and down.
pub const ASSET_TILE_GAP: f32 = 6.;
/// Inside a tile, around its thumbnail and name; the selection fills it.
pub const ASSET_TILE_PADDING: f32 = 5.;
pub const ASSET_TILE_RADIUS: f32 = 10.;
pub const ASSET_THUMB_RADIUS: f32 = 6.;
/// The quiet fill behind a thumbnail, over the theme's muted colour.
pub const ASSET_THUMB_FILL_ALPHA: f32 = 0.45;
/// Between a thumbnail and the name under it.
pub const ASSET_NAME_GAP: f32 = 4.;
/// The name's line under a thumbnail.
pub const ASSET_NAME_HEIGHT: f32 = 16.;
pub const ASSET_NAME_TEXT_SIZE: f32 = 12.;
/// The kind's icon on a tile without a picture, and the gap to the
/// extension under it.
pub const ASSET_KIND_ICON_SIZE: f32 = 26.;
pub const ASSET_KIND_GAP: f32 = 6.;
/// Around the bars and the grid.
pub const ASSET_PADDING: f32 = 12.;
/// Between the bar's controls, and between its two rows.
pub const ASSET_BAR_GAP: f32 = 8.;
/// Narrowest the search field gets before the bar wraps.
pub const ASSET_SEARCH_MIN_WIDTH: f32 = 160.;
/// The line at the bottom.
pub const ASSET_STATUS_HEIGHT: f32 = 30.;
/// The empty states: their icon, and the gap between their parts.
pub const ASSET_EMPTY_ICON_SIZE: f32 = 28.;
pub const ASSET_EMPTY_GAP: f32 = 10.;
/// Width of the grid until it is first measured.
pub const ASSET_GRID_FIRST_WIDTH: f32 = 600.;

// Post Draft and Content Calendar: the list of posts beside the editor, and
// the month grid with its chips.
/// Width of the list of posts beside the editor.
pub const POST_LIST_WIDTH: f32 = 248.;
/// Narrowest a Post Draft pane shows the list beside the editor; below, it
/// shows one of them with a way back.
pub const POST_DRAFT_SIDE_MIN_WIDTH: f32 = 600.;
/// Around the list and the editor, and between their parts.
pub const POST_PADDING: f32 = 12.;
pub const POST_GAP: f32 = 10.;
/// A row of the list.
pub const POST_ROW_HEIGHT: f32 = 30.;
pub const POST_ROW_PADDING_X: f32 = 8.;
/// The dot that shows a post's status, in the list and on a chip.
pub const POST_STATUS_DOT: f32 = 8.;
/// Widest the editor gets in a wide pane.
pub const POST_EDITOR_MAX_WIDTH: f32 = 760.;
/// The title field's text.
pub const POST_TITLE_TEXT_SIZE: f32 = 16.;
/// Width of the date field.
pub const POST_DATE_WIDTH: f32 = 150.;
/// Least height of a post's text.
pub const POST_TEXT_MIN_HEIGHT: f32 = 120.;
/// The text of a post, a little larger than the interface.
pub const POST_TEXT_SIZE: f32 = 14.;
/// A site's mark on a platform switch, a text tab or a chip.
pub const POST_MARK_SIZE: f32 = 12.;
/// Opacity of a platform's mark while it is switched off.
pub const POST_MARK_OFF_OPACITY: f32 = 0.45;
/// Height of a platform switch and of a text tab.
pub const POST_TOGGLE_HEIGHT: f32 = 24.;
/// The dot on a text tab whose text is over a limit.
pub const POST_OVER_DOT: f32 = 6.;
/// Fill of the band that says a post and its file disagree, from the
/// warning colour.
pub const POST_TROUBLE_ALPHA: f32 = 0.18;
/// Widest the line of an empty Post Draft pane gets.
pub const POST_EMPTY_MAX_WIDTH: f32 = 372.;
/// Fill behind a chip, from its status colour.
pub const POST_CHIP_FILL_ALPHA: f32 = 0.16;
/// Narrowest a Content Calendar pane keeps the undated posts beside the
/// grid; below, they go under it.
pub const CALENDAR_SIDE_MIN_WIDTH: f32 = 620.;
/// Width of the undated posts beside the grid, and their height under it.
pub const CALENDAR_NO_DATE_WIDTH: f32 = 160.;
pub const CALENDAR_NO_DATE_HEIGHT: f32 = 92.;
/// Between the days of the grid, and their corners.
pub const CALENDAR_CELL_GAP: f32 = 4.;
pub const CALENDAR_CELL_RADIUS: f32 = 8.;
pub const CALENDAR_CELL_PADDING: f32 = 4.;
/// The day's number, and the disc that marks today.
pub const CALENDAR_DAY_NUMBER_HEIGHT: f32 = 20.;
pub const CALENDAR_TODAY_SIZE: f32 = 20.;
/// The least height of a week: a day keeps its number and a row of dots.
/// A lower pane scrolls.
pub const CALENDAR_WEEK_MIN_HEIGHT: f32 = 40.;
/// Opacity of the days of the months around the shown one.
pub const CALENDAR_OTHER_MONTH_OPACITY: f32 = 0.45;
/// A chip: its height, its row with the gap under it, its corners and its
/// side padding.
pub const CALENDAR_CHIP_HEIGHT: f32 = 20.;
pub const CALENDAR_CHIP_ROW: f32 = 22.;
pub const CALENDAR_CHIP_RADIUS: f32 = 5.;
pub const CALENDAR_CHIP_PADDING_X: f32 = 5.;
/// A day with less room than this shows dots instead of chips.
pub const CALENDAR_CHIP_MIN_WIDTH: f32 = 48.;
/// A chip narrower than this leaves out the marks of its platforms, so its
/// title has the room.
pub const CALENDAR_CHIP_MARKS_MIN_WIDTH: f32 = 110.;
/// Most dots a day shows; the rest is a count. The size of a dot.
pub const CALENDAR_MAX_DOTS: usize = 3;
pub const CALENDAR_DOT: f32 = 10.;

// Post flow: a post's way out in the Post Draft view (campaign, files,
// replies, links, findings, the rows that take it out by hand, review) and
// the campaign filters of the list and the calendar.
/// Width of the campaign field.
pub const POST_CAMPAIGN_WIDTH: f32 = 200.;
/// Widest the campaign filter's label gets before it is cut.
pub const POST_FILTER_MAX_WIDTH: f32 = 140.;
/// A file of a post: its square, the gap between files, its corners.
pub const POST_ASSET_TILE: f32 = 64.;
pub const POST_ASSET_GAP: f32 = 8.;
pub const POST_ASSET_RADIUS: f32 = 8.;
/// The kind's icon on a file that is not a picture.
pub const POST_ASSET_ICON: f32 = 20.;
/// Height of the name under a file's square.
pub const POST_ASSET_NAME_HEIGHT: f32 = 16.;
/// The Add picker: its list's height and the most files it lists at once
/// (a search narrows them).
pub const POST_PICKER_HEIGHT: f32 = 220.;
pub const POST_PICKER_MAX_ROWS: usize = 200;
/// Height of a reply's text field.
pub const POST_REPLY_HEIGHT: f32 = 72.;
/// Fill of the findings, the link lines and the UTM preview, from the
/// warning colour (findings, links) or the quiet fill.
pub const POST_FINDINGS_ALPHA: f32 = 0.10;
/// Inside the boxes of the findings, the UTM preview and the review notes.
pub const POST_BOX_PADDING: f32 = 8.;
/// Tallest the review notes get before they scroll.
pub const POST_REVIEW_MAX_HEIGHT: f32 = 160.;
/// Between a box's lines, and between the rows of buttons.
pub const POST_ROW_GAP: f32 = 6.;

// Results: the row a posted post shows, the Add results row, and Analytics.
/// A number field of the Add results row.
pub const RESULT_FIELD_WIDTH: f32 = 64.;
/// Between the lines of a posted post's Results row.
pub const RESULT_ROW_GAP: f32 = 4.;
/// Analytics: the view's four sides.
pub const ANALYTICS_PADDING: f32 = 16.;
/// Analytics: between the filter row, the totals, the chart and the list.
pub const ANALYTICS_GAP: f32 = 12.;
/// Analytics: the chart's tallest (the bars and the line over them).
pub const ANALYTICS_CHART_HEIGHT: f32 = 120.;
/// Analytics: a pane shorter than this shows no chart (the list needs
/// the room).
pub const ANALYTICS_CHART_MIN_PANE_HEIGHT: f32 = 320.;
/// Analytics: the height of the bars' area inside the chart (the rest is
/// the line over it and the days under it).
pub const ANALYTICS_BARS_HEIGHT: f32 = 80.;
/// Analytics: a row of the list, and the row of its column names.
pub const ANALYTICS_ROW_HEIGHT: f32 = 28.;
/// Analytics: the column of the day a post went out.
pub const ANALYTICS_DATE_WIDTH: f32 = 88.;
/// Analytics: the column of a post's platform marks (five marks fit).
pub const ANALYTICS_PLATFORMS_WIDTH: f32 = 88.;
/// Analytics: a column of numbers.
pub const ANALYTICS_NUMBER_WIDTH: f32 = 72.;
/// Analytics: the least room a post's first line keeps before columns go.
pub const ANALYTICS_TITLE_MIN_WIDTH: f32 = 96.;
/// Analytics: between the columns of a row.
pub const ANALYTICS_COLUMN_GAP: f32 = 8.;
/// Analytics: inside a row, left and right.
pub const ANALYTICS_ROW_PADDING_X: f32 = 8.;
/// Analytics: between the bars of the chart.
pub const ANALYTICS_BAR_GAP: f32 = 2.;
/// Analytics: the narrowest bar; fewer weeks show when they would be
/// narrower.
pub const ANALYTICS_BAR_MIN_WIDTH: f32 = 4.;
/// Analytics: the widest bar, so a few weeks do not make slabs.
pub const ANALYTICS_BAR_MAX_WIDTH: f32 = 28.;
/// Analytics: the corners of a bar's top.
pub const ANALYTICS_BAR_RADIUS: f32 = 2.;
/// Analytics: the widest a filter's label gets before it is cut.
pub const ANALYTICS_FILTER_MAX_WIDTH: f32 = 140.;
/// Icon of Export CSV and of Add Results in the palette.
pub const ANALYTICS_EXPORT_ICON: &str = "icons/download.svg";
pub const ADD_RESULTS_ICON: &str = "icons/chart-column.svg";
/// A status bar note that can be clicked (an export: shows the file in the
/// tree): inside it, left and right, for its hover fill.
pub const STATUS_NOTE_PADDING_X: f32 = 6.;

// Posting through Postiz: the row of a Post Draft, the Posting group of
// Settings, the schedule form and the clock on a scheduled post's chip.
/// Between the parts of the row and its channels.
pub const PUBLISH_GAP: f32 = 6.;
/// Inside the row's frame.
pub const PUBLISH_PADDING: f32 = 8.;
/// The clock on the chip of a scheduled post.
pub const PUBLISH_CLOCK_SIZE: f32 = 11.;
/// The address and key fields in Settings.
pub const PUBLISH_FIELD_WIDTH: f32 = 250.;
/// Tallest the list of channels found in Settings gets; more scrolls.
pub const PUBLISH_FOUND_MAX_HEIGHT: f32 = 132.;
/// The schedule form, and its time field.
pub const PUBLISH_FORM_WIDTH: f32 = 360.;
pub const PUBLISH_TIME_WIDTH: f32 = 88.;
/// Tallest the confirmation's list of channels gets; more scrolls. Room
/// for three channels, what "Before it goes out" finds and what is not
/// included, without hiding the last lines.
pub const PUBLISH_CONFIRM_MAX_HEIGHT: f32 = 420.;

// Convert / Compress: the pane's files, its preset chips and Custom's
// fields, and the job rows it shares with the Convert Queue panel.
/// Widest the pane's column grows; wider, its rows would be hard to read.
pub const CONVERT_MAX_WIDTH: f32 = 720.;
/// Around the pane's column.
pub const CONVERT_PADDING: f32 = 16.;
/// Between the pane's groups: files, where they go, the queue.
pub const CONVERT_GROUP_GAP: f32 = 18.;
/// Between a group's heading and its content, and between the lines of a
/// group.
pub const CONVERT_LINE_GAP: f32 = 8.;
/// Inside a file or job row.
pub const CONVERT_ROW_PADDING: f32 = 10.;
/// Between rows.
pub const CONVERT_ROW_GAP: f32 = 6.;
/// Corners of a row and of the drop area.
pub const CONVERT_ROW_RADIUS: f32 = 10.;
/// Between a row's icon, its text and its buttons.
pub const CONVERT_ROW_INNER_GAP: f32 = 10.;
/// Between the lines of text in a row.
pub const CONVERT_TEXT_GAP: f32 = 2.;
/// The kind icon at the start of a row.
pub const CONVERT_ICON_SIZE: f32 = 16.;
/// Between the preset chips, and between the buttons of a row.
pub const CONVERT_CHIP_GAP: f32 = 6.;
/// Custom's size and longest-side fields.
pub const CONVERT_FIELD_WIDTH: f32 = 88.;
/// Height of the drop area while no file is chosen.
pub const CONVERT_DROP_HEIGHT: f32 = 112.;
/// The accent over the pane while files are dragged onto it.
pub const CONVERT_DROP_ALPHA: f32 = 0.08;
/// Lines of ffmpeg's messages a failed job shows.
pub const CONVERT_FAILED_LINES: usize = 3;

// The mark on a view that is still a sketch: a pill right of its title.
/// Between the title and the mark.
pub const SKETCH_MARK_GAP: f32 = 8.;
/// Inside the mark: left and right of its text, and above and below it.
pub const SKETCH_MARK_PADDING_X: f32 = 7.;
pub const SKETCH_MARK_PADDING_Y: f32 = 1.;

// Search Everything: a box like the command palette, wider, with a row of
// chips under its field that narrows the search to one kind, then the
// results in groups.
/// Width of the box; the smallest window still holds it.
pub const SEARCH_WIDTH: f32 = 680.;
/// Left and right of the field and of the chips.
pub const SEARCH_PADDING_X: f32 = 12.;
/// Above and below the row of chips.
pub const SEARCH_CHIPS_PADDING_Y: f32 = 8.;
/// Between the chips.
pub const SEARCH_CHIP_GAP: f32 = 6.;
/// Inside a chip: left and right of its name, and above and below it.
pub const SEARCH_CHIP_PADDING_X: f32 = 8.;
pub const SEARCH_CHIP_PADDING_Y: f32 = 2.;
/// Between a row's icon and its text, and its name and the line under it.
pub const SEARCH_ROW_GAP: f32 = 8.;
pub const SEARCH_ROW_LINE_GAP: f32 = 2.;
/// Room the field and the chips take above the list, and what is left
/// under the box, for fitting the list into the window.
pub const SEARCH_HEADER_HEIGHT: f32 = 72.;
pub const SEARCH_BOTTOM_ROOM: f32 = 24.;
/// The list's height: tallest in a tall window, never less than this.
pub const SEARCH_LIST_MAX_HEIGHT: f32 = 520.;
pub const SEARCH_LIST_MIN_HEIGHT: f32 = 160.;

/// The Search Everything list's height in a window `height` tall: what
/// is left under the field and the chips, between the two limits.
pub fn search_list_height(height: f32) -> f32 {
    (height - palette_top() - SEARCH_HEADER_HEIGHT - SEARCH_BOTTOM_ROOM)
        .clamp(SEARCH_LIST_MIN_HEIGHT, SEARCH_LIST_MAX_HEIGHT)
}

// Resize handle in the gaps: a pill that shows while the pointer is on it.
pub const HANDLE_THICKNESS: f32 = 4.;
/// Length and opacity of the pill when hovered, pressed and dragged.
pub const HANDLE_HOVERED: (f32, f32) = (24., 0.5);
pub const HANDLE_PRESSED: (f32, f32) = (32., 0.8);
pub const HANDLE_DRAGGING: (f32, f32) = (48., 1.0);

// Arrange: where a new pane goes (side by side first) and the Arrange
// commands (Columns, Rows, Grid, Turn Split, Even Out) with the menu that
// opens from the status bar's pane count.
/// Narrowest a view that needs breadth (Storyboard, Content Calendar,
/// Analytics, Asset Library, Convert / Compress) is left by a split the app
/// picks itself, and narrowest such a view arrives in beside another. Views
/// read top to bottom keep `panes::MIN_PANE_WIDTH` instead.
pub const WIDE_VIEW_MIN_WIDTH: f32 = 520.;
/// Smallest card a pane gets when the user arranges the panes by hand: a
/// choice by hand may go below the sizes the app keeps by itself, down to
/// this and no further.
pub const ARRANGE_MIN_WIDTH: f32 = 240.;
pub const ARRANGE_MIN_HEIGHT: f32 = 160.;
/// The icon of each Arrange command, in the palette.
pub const ARRANGE_COLUMNS_ICON: &str = "icons/columns-4.svg";
pub const ARRANGE_ROWS_ICON: &str = "icons/rows-4.svg";
pub const ARRANGE_GRID_ICON: &str = "icons/grid-2x2.svg";
pub const TURN_SPLIT_ICON: &str = "icons/rotate-cw-square.svg";
pub const EVEN_OUT_ICON: &str = "icons/equal.svg";

// Clipping: the status bar's short notes, the Clip button of an SNS column
// and the Clips view.
/// How long a note in the status bar ("Saved the clip to ...") stays.
pub const STATUS_NOTE_MS: u64 = 5000;
/// Widest a status bar note gets before it is shortened; the Log panel
/// keeps the whole text.
pub const STATUS_NOTE_MAX_WIDTH: f32 = 560.;
/// The icon of clipping a page: the Clip button of a column, the command.
pub const CLIP_ICON: &str = "icons/bookmark-plus.svg";
/// Around the Clips view's search field and its list.
pub const CLIPS_PADDING: f32 = 12.;
/// Between the search field and the count of clips beside it.
pub const CLIPS_HEADER_GAP: f32 = 8.;
/// Height of every row of the Clips view; one height for all, so only the
/// rows in view are built. Room for the title, the site and day, and two
/// lines of the quote.
pub const CLIPS_ROW_HEIGHT: f32 = 102.;
/// Inside a row: left and right, and above and below.
pub const CLIPS_ROW_PADDING_X: f32 = 10.;
pub const CLIPS_ROW_PADDING_Y: f32 = 8.;
/// Between a row's lines.
pub const CLIPS_ROW_LINE_GAP: f32 = 3.;
/// Between a row's buttons.
pub const CLIPS_BUTTON_GAP: f32 = 2.;
/// The rule left of a row's quote, and the space after it.
pub const CLIPS_QUOTE_RULE: f32 = 2.;
pub const CLIPS_QUOTE_INSET: f32 = 8.;
/// The empty states: between the icon, the lines and the button.
pub const CLIPS_EMPTY_GAP: f32 = 8.;
pub const CLIPS_EMPTY_ICON_SIZE: f32 = 28.;
/// Widest an empty state's text gets, so it wraps into a short block.
pub const CLIPS_EMPTY_MAX_WIDTH: f32 = 320.;

// Extract: reading the page in a Browser pane into a clip note. The button
// and its menu are the browser toolbar's own (web-pane); these are the
// icons of the commands in the palette.
/// Extract Text: the article as Markdown.
pub const EXTRACT_TEXT_ICON: &str = "icons/scan-text.svg";
/// Extract Links: every link on the page.
pub const EXTRACT_LINKS_ICON: &str = "icons/link.svg";
/// Extract Table: the page's tables.
pub const EXTRACT_TABLE_ICON: &str = "icons/table.svg";
/// Pick Similar Items: the items of a list the user points at.
pub const EXTRACT_LIST_ICON: &str = "icons/square-dashed-mouse-pointer.svg";

// SNS deck: the one row on top of an SNS Columns pane, where each column's
// header is its tab (`shell/social_deck.rs`). It stands where the tab
// strip stands and is as tall (`TAB_STRIP_HEIGHT`); a cell is as wide as
// its column, directly above it.
/// Inside a cell, left and right.
pub const DECK_CELL_PADDING_X: f32 = 8.;
/// Between the parts of a cell: the chips, the mark, the name, the buttons.
pub const DECK_GAP: f32 = 4.;
/// The site's mark at the start of a cell.
pub const DECK_MARK_SIZE: f32 = 16.;
/// A button of the row (Back, Reload, Home, More, Close, Add Column,
/// Close Tab): square, and its icon.
pub const DECK_BUTTON_SIZE: f32 = 22.;
pub const DECK_BUTTON_ICON_SIZE: f32 = 14.;
/// Between neighbouring buttons, and between neighbouring chips.
pub const DECK_BUTTON_GAP: f32 = 2.;
/// A chip, a column that does not fit beside the others: square around
/// its mark at rest. Under the pointer its name grows beside the mark, up
/// to the width here, after the gap here.
pub const DECK_CHIP_SIZE: f32 = 24.;
pub const DECK_CHIP_NAME_MAX_WIDTH: f32 = 96.;
pub const DECK_CHIP_NAME_GAP: f32 = 4.;
/// The hairline between the chips and a cell's own parts: its height, and
/// the room it adds on each side.
pub const DECK_DIVIDER_HEIGHT: f32 = 16.;
pub const DECK_DIVIDER_MARGIN: f32 = 2.;
/// The selected column's "here now" line along the top of its cell, in
/// the focused pane.
pub const DECK_HERE_LINE: f32 = 2.;
/// Under this width a cell folds Back, Reload and Home into its More menu.
pub const DECK_NARROW_WIDTH: f32 = 260.;
/// The least room a site's name shows in; with less, only its mark.
pub const DECK_NAME_MIN_WIDTH: f32 = 40.;
/// The More menu: its width, its inside padding, a row's height and the
/// room left and right in it, the room between the menu and its button,
/// and its corners (a popover's).
pub const DECK_MENU_WIDTH: f32 = 220.;
pub const DECK_MENU_PADDING: f32 = 4.;
pub const DECK_MENU_ROW_HEIGHT: f32 = 28.;
pub const DECK_MENU_ROW_PADDING_X: f32 = 8.;
pub const DECK_MENU_OFFSET: f32 = 4.;
pub const DECK_MENU_RADIUS: f32 = 14.;
/// Between a menu row's icon and its name, and above and below a
/// separator line.
pub const DECK_MENU_ROW_GAP: f32 = 8.;
pub const DECK_MENU_SEPARATOR_MARGIN: f32 = 4.;
/// No columns: the icon, the room around and between icon, line and
/// button, and how wide the line gets.
pub const DECK_EMPTY_ICON_SIZE: f32 = 28.;
pub const DECK_EMPTY_GAP: f32 = 12.;
pub const DECK_EMPTY_PADDING: f32 = 16.;
pub const DECK_EMPTY_MAX_WIDTH: f32 = 360.;

// The Guide view: the list of pages beside the page (a chooser above it in a
// narrow pane), the bar over the page with Back and the language switch,
// and the page itself, no wider than a note. Its entry sits at the bottom
// of the navigation rail.
/// Below this width the list of pages becomes a chooser over the page.
pub const GUIDE_SIDE_MIN_WIDTH: f32 = 620.;
/// Width of the list of pages.
pub const GUIDE_LIST_WIDTH: f32 = 200.;
/// Around the list.
pub const GUIDE_LIST_PADDING: f32 = 12.;
/// Under the list's heading, before its rows.
pub const GUIDE_LIST_HEADING_GAP: f32 = 8.;
/// A row of the list: its height and its inside left and right.
pub const GUIDE_ROW_HEIGHT: f32 = 28.;
pub const GUIDE_ROW_PADDING_X: f32 = 8.;
/// Between the rows.
pub const GUIDE_ROW_GAP: f32 = 2.;
/// The bar over the page: its left and right, above and below, and between
/// its parts.
pub const GUIDE_BAR_PADDING_X: f32 = 16.;
pub const GUIDE_BAR_PADDING_Y: f32 = 8.;
pub const GUIDE_BAR_GAP: f32 = 8.;
/// Left and right of the page's text, in a wide pane and a narrow one, and
/// below it.
pub const GUIDE_PAGE_PADDING_X: f32 = 24.;
pub const GUIDE_PAGE_PADDING_X_NARROW: f32 = 16.;
pub const GUIDE_PAGE_PADDING_BOTTOM: f32 = 24.;
/// Between the line that says a page is in the other language and the page.
pub const GUIDE_NOTE_GAP: f32 = 12.;
/// Room left above a heading a link scrolled to.
pub const GUIDE_REVEAL_MARGIN: f32 = 16.;

// Extensions (Developer mode): the user's own unpacked extensions, listed in
// a group of the Settings dialog, and the small window an extension's popup
// or options page opens in.
/// Characters of a folder's path a row shows; a longer one is cut in the
/// middle (the drive and the folder's own name stay).
pub const EXTENSION_PATH_CHARS: usize = 56;
/// Padding inside a row of the list.
pub const EXTENSION_ROW_PADDING: f32 = 10.;
/// Space between the lines of a row and between the parts of a line.
pub const EXTENSION_ROW_GAP: f32 = 4.;
/// Space between the row buttons (Open, Options, Remove).
pub const EXTENSION_BUTTON_GAP: f32 = 2.;
/// Space between the buttons under the list.
pub const EXTENSION_LIST_GAP: f32 = 8.;
/// Corner radius of a row.
pub const EXTENSION_ROW_RADIUS: f32 = 8.;
/// What the Settings dialog takes above and below its content (title,
/// padding, the space under it), so the content scrolls inside the window
/// once the Extensions list makes it tall.
pub const SETTINGS_CHROME_HEIGHT: f32 = 100.;
/// The window of an extension's page: about a browser's popup, with room
/// for an options page.
pub const EXTENSION_PAGE_WIDTH: f32 = 440.;
pub const EXTENSION_PAGE_HEIGHT: f32 = 640.;

/// How panes and tabs move as they open and close: quick at first, then
/// settling into place (a cubic ease-out). `t` and the result run 0 to 1.
pub fn settle(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// About how wide a tab with `title` is, for the animation of a tab that
/// opens or closes.
pub fn tab_width_guess(title: &str) -> f32 {
    let text: f32 = title
        .chars()
        .map(|c| if c.is_ascii() { TAB_GLYPH_WIDTH } else { TAB_WIDE_GLYPH_WIDTH })
        .sum();
    let around = TAB_PADDING_LEFT + TAB_ICON_WIDTH + 2. * TAB_GAP + TAB_CLOSE_WIDTH + TAB_PADDING_RIGHT;
    (around + text).clamp(PAGE_TAB_MIN_WIDTH, TAB_MAX_WIDTH)
}

/// How many tile columns the empty tab's chooser has when its `tiles` get
/// `width` across. As many fit as keep `NEW_TAB_TILE_MIN_WIDTH`, one at
/// least and `NEW_TAB_MAX_COLUMNS` at most; of those, only as many as the
/// tiles need to take no more rows, so the rows come out even (four tiles
/// where three fit are two and two, not three and one).
pub fn new_tab_columns(width: f32, tiles: usize) -> usize {
    let fit = ((width + NEW_TAB_TILE_GAP) / (NEW_TAB_TILE_MIN_WIDTH + NEW_TAB_TILE_GAP)).floor();
    // `max` also turns NaN into one column.
    let fit = (fit.max(1.) as usize).min(NEW_TAB_MAX_COLUMNS);
    let rows = tiles.div_ceil(fit).max(1);
    tiles.div_ceil(rows).max(1)
}

/// Padding on each side of a card; two of them make one gap.
pub fn half_gap() -> Pixels {
    px(GAP / 2.)
}

/// Pane area of the startup window with the file tree open and no docks.
/// Used until the first frame measures the real one. Above the cards sits
/// half a gap; the section row is a band of its own under the title bar.
pub fn initial_pane_area(nav_expanded: bool) -> (f32, f32) {
    let (width, height) = workspace_area((WINDOW_WIDTH, WINDOW_HEIGHT), nav_expanded);
    (width - SIDEBAR_WIDTH, height - pane_column_top())
}

/// The area the file tree, the panes and the docks share in a window whose
/// content is `viewport` big: inside the rail, the bars and the window's gap.
pub fn workspace_area(viewport: (f32, f32), nav_expanded: bool) -> (f32, f32) {
    (
        viewport.0 - nav_width(nav_expanded) - GAP,
        viewport.1 - TITLE_BAR_HEIGHT - SECTION_ROW_HEIGHT - STATUS_BAR_HEIGHT - GAP,
    )
}

/// Above the pane cards' slots: half a gap. The pane column has no other
/// padding, so cards, the file tree and the docks keep one gap between them.
pub fn pane_column_top() -> f32 {
    GAP / 2.
}

/// From the window's top edge to the palette: level with the top of the
/// pane cards, so it sits over the panes it acts on and leaves the section
/// row in view.
pub fn palette_top() -> f32 {
    TITLE_BAR_HEIGHT + SECTION_ROW_HEIGHT + GAP / 2. + pane_column_top() + GAP / 2.
}

/// What the bottom dock leaves above it: a short pane.
pub fn bottom_dock_keep() -> f32 {
    pane_column_top() + DOCK_KEEP_PANE_HEIGHT
}

/// Width of the navigation rail.
pub fn nav_width(expanded: bool) -> f32 {
    if expanded {
        NAV_EXPANDED_WIDTH
    } else {
        NAV_WIDTH
    }
}

/// Inset of the rail's entries from its sides; centres a collapsed entry.
pub fn nav_padding_x() -> Pixels {
    px((NAV_WIDTH - NAV_ENTRY_SIZE) / 2.)
}

/// Room left of an entry's icon: centres it in a collapsed (square) entry,
/// so the icons stay put when the rail expands.
pub fn nav_icon_inset() -> Pixels {
    px((NAV_ENTRY_SIZE - NAV_ICON_SIZE) / 2.)
}

/// Room left of a section chip's badge: centres it in the round end.
pub fn section_tab_padding_left() -> Pixels {
    px((SECTION_TAB_HEIGHT - SECTION_BADGE_SIZE) / 2.)
}

/// How far the drop ring reaches outside a section chip; the row keeps
/// this much room so the ring is never clipped.
pub fn section_drop_ring_reach() -> Pixels {
    px(SECTION_DROP_RING_GAP + SECTION_DROP_RING_WIDTH)
}

/// Left and right of the section row. The row is a band from one window
/// edge to the other; the chips start a little in from the left edge.
pub fn section_row_padding() -> Pixels {
    px(SECTION_ROW_PADDING_X) - section_drop_ring_reach()
}

/// Radius for anything painted flush inside a card's border.
pub fn card_inner_radius() -> Pixels {
    px(CARD_RADIUS - CARD_BORDER)
}

/// Behind everything: title bar, navigation rail, the gaps, the status bar.
pub fn canvas(cx: &App) -> Hsla {
    cx.theme().title_bar
}

/// Body of a card (panes, sidebar) and of the focused tab.
pub fn card(cx: &App) -> Hsla {
    cx.theme().background
}

/// The tab strip on top of each pane.
pub fn strip(cx: &App) -> Hsla {
    cx.theme().tab_bar
}

/// Accent colours for one mode, written as theme colour strings
/// (`#RRGGBB` or `#RRGGBBAA`).
pub struct Accent {
    pub primary: &'static str,
    pub primary_hover: &'static str,
    pub primary_active: &'static str,
    /// Text and icons on top of `primary`.
    pub primary_foreground: &'static str,
    /// Focus ring and focused input border.
    pub ring: &'static str,
    pub caret: &'static str,
    /// Text selection; the library caps its alpha at 0.3.
    pub selection: &'static str,
    pub link: &'static str,
    pub link_hover: &'static str,
    pub link_active: &'static str,
    /// Selected list/tree row; the library caps its alpha at 0.2.
    pub list_active: &'static str,
    pub list_active_border: &'static str,
    /// Search-match text in lists.
    pub highlight: &'static str,
    /// Fill of a drop zone while a tab is dragged over it.
    pub drop_target: &'static str,
    pub charts: [&'static str; 5],
}

/// Orange on dark. Dark text on orange reads at about 6.9:1; white would be
/// only 2.8:1, so fills use `primary_foreground`.
pub const DARK_ACCENT: Accent = Accent {
    primary: "#F97316",
    primary_hover: "#FB923C",
    primary_active: "#EA580C",
    primary_foreground: "#1C0A00",
    ring: "#F97316",
    caret: "#FB923C",
    selection: "#F973164D",
    link: "#FB923C",
    link_hover: "#FDBA74",
    link_active: "#F97316",
    list_active: "#F9731629",
    list_active_border: "#F97316",
    highlight: "#FB923C",
    drop_target: "#F973161F",
    charts: ["#FDBA74", "#FB923C", "#F97316", "#EA580C", "#C2410C"],
};

/// Orange on light, for when light mode is turned on. White on orange-600
/// reads at about 3.6:1: fine for buttons, not for body text.
pub const LIGHT_ACCENT: Accent = Accent {
    primary: "#EA580C",
    primary_hover: "#C2410C",
    primary_active: "#9A3412",
    primary_foreground: "#FFFFFF",
    ring: "#F97316",
    caret: "#EA580C",
    selection: "#F973164D",
    link: "#C2410C",
    link_hover: "#9A3412",
    link_active: "#EA580C",
    list_active: "#F9731626",
    list_active_border: "#F97316",
    highlight: "#C2410C",
    drop_target: "#F973161F",
    charts: ["#FDBA74", "#FB923C", "#F97316", "#EA580C", "#C2410C"],
};

/// Surfaces for one mode, tinted with the orange: the canvas behind
/// everything and the cards on it. Dark, a brown-black canvas with lighter
/// cards; light, a peach cream canvas with warm white cards.
pub struct Surfaces {
    /// Title bar, navigation rail, gaps, status bar and section row.
    pub canvas: &'static str,
    /// Card bodies, popovers, menus and the focused tab.
    pub card: &'static str,
    /// The tab strip on top of each pane.
    pub strip: &'static str,
    /// Card borders and dividers.
    pub line: &'static str,
    /// Quiet fills: muted boxes, secondary buttons, menu hover, the
    /// section chips that are not current.
    pub fill: &'static str,
    pub fill_hover: &'static str,
    pub fill_active: &'static str,
    /// Hovered list and tree rows.
    pub row_hover: &'static str,
    pub text: &'static str,
    pub text_muted: &'static str,
}

/// "Orange black": brown-blacks with the orange in them, and cream text.
pub const DARK_SURFACES: Surfaces = Surfaces {
    canvas: "#110803",
    card: "#21130A",
    strip: "#180C05",
    line: "#3D2412",
    fill: "#3A2213",
    fill_hover: "#4A2C18",
    fill_active: "#5A361D",
    row_hover: "#2C1A0E",
    text: "#FFF3E6",
    text_muted: "#C9A283",
};

/// "Orange white": a peach cream canvas, warm white cards and dark brown
/// text.
pub const LIGHT_SURFACES: Surfaces = Surfaces {
    canvas: "#F9EBDD",
    card: "#FFFAF5",
    strip: "#FBEFE4",
    line: "#E8CDB6",
    fill: "#F1DAC5",
    fill_hover: "#ECCDB3",
    fill_active: "#E6C0A1",
    row_hover: "#FCF1E8",
    text: "#2B1608",
    text_muted: "#7A5A43",
};

/// The mode a saved layout or `--theme` names: `dark` or `light`.
pub fn theme_mode_named(name: &str) -> Option<ThemeMode> {
    match name {
        "dark" => Some(ThemeMode::Dark),
        "light" => Some(ThemeMode::Light),
        _ => None,
    }
}

/// The other mode, for the light/dark switch.
pub fn other_mode(mode: ThemeMode) -> ThemeMode {
    if mode.is_dark() {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

/// Lowest contrast a site's mark keeps its own colour at (the WCAG level
/// for icons); below it, a white or pale mark on the light theme, it takes
/// the text colour instead.
pub const MARK_MIN_CONTRAST: f32 = 3.;

/// The colour a site's mark (0xRRGGBB) is drawn in on `behind`: its own,
/// unless that would not show there.
pub fn mark_colour(accent: u32, behind: Hsla, fallback: Hsla) -> Hsla {
    let own = Hsla::from(rgb(accent));
    if contrast(own, behind) >= MARK_MIN_CONTRAST {
        own
    } else {
        fallback
    }
}

/// The WCAG contrast ratio of two opaque colours, from 1 (the same
/// lightness) to 21 (black on white).
pub fn contrast(a: Hsla, b: Hsla) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (light, dark) = if la > lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

/// Relative luminance (WCAG 2): the sRGB channels made linear and weighted.
fn luminance(colour: Hsla) -> f32 {
    let c = Rgba::from(colour);
    let linear = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

/// What a board colour is drawn in on the current theme.
pub fn board_colour(color: Color, cx: &App) -> Hsla {
    match color {
        Color::Ink => cx.theme().foreground,
        Color::Fixed(colour) => Hsla::from(rgb(colour)),
    }
}

/// `base` with the accent and radii swapped in. Every other key keeps the
/// base value; the library derives button, hover, slider and progress
/// colours from `primary`.
pub fn accent_config(base: &ThemeConfig, accent: &Accent) -> ThemeConfig {
    let mut config = base.clone();
    // A name of its own: the registry reloads configs it knows by name.
    config.name = if base.mode.is_dark() {
        "Orange Dark".into()
    } else {
        "Orange Light".into()
    };
    config.is_default = false;
    config.radius = Some(THEME_RADIUS);
    config.radius_lg = Some(THEME_RADIUS_LG);

    let c = &mut config.colors;
    let set = |s: &'static str| Some(SharedString::new_static(s));
    c.primary = set(accent.primary);
    c.primary_hover = set(accent.primary_hover);
    c.primary_active = set(accent.primary_active);
    c.primary_foreground = set(accent.primary_foreground);
    c.ring = set(accent.ring);
    c.caret = set(accent.caret);
    c.selection = set(accent.selection);
    c.link = set(accent.link);
    c.link_hover = set(accent.link_hover);
    c.link_active = set(accent.link_active);
    c.list_active = set(accent.list_active);
    c.list_active_border = set(accent.list_active_border);
    c.list_highlight_foreground = set(accent.highlight);
    c.drag_border = set(accent.primary);
    c.drop_target = set(accent.drop_target);
    c.sidebar_primary = set(accent.primary);
    c.sidebar_primary_foreground = set(accent.primary_foreground);
    c.slider_bar = set(accent.primary);
    c.progress_bar = set(accent.primary);
    c.chart_1 = set(accent.charts[0]);
    c.chart_2 = set(accent.charts[1]);
    c.chart_3 = set(accent.charts[2]);
    c.chart_4 = set(accent.charts[3]);
    c.chart_5 = set(accent.charts[4]);
    config
}

/// Writes the surface colours into `config`.
pub fn apply_surfaces(config: &mut ThemeConfig, s: &Surfaces) {
    let c = &mut config.colors;
    let set = |s: &'static str| Some(SharedString::new_static(s));
    for key in [
        &mut c.title_bar,
        &mut c.title_bar_border,
        &mut c.status_bar,
        &mut c.status_bar_border,
    ] {
        *key = set(s.canvas);
    }
    for key in [
        &mut c.background,
        &mut c.popover,
        &mut c.tab_active,
        &mut c.list,
        &mut c.table,
        &mut c.sidebar,
        &mut c.accordion,
        &mut c.group_box,
    ] {
        *key = set(s.card);
    }
    for key in [&mut c.tab_bar, &mut c.tab_bar_segmented] {
        *key = set(s.strip);
    }
    for key in [
        &mut c.border,
        &mut c.window_border,
        &mut c.sidebar_border,
        &mut c.input,
    ] {
        *key = set(s.line);
    }
    for key in [
        &mut c.muted,
        &mut c.secondary,
        &mut c.accent,
        &mut c.sidebar_accent,
        &mut c.skeleton,
    ] {
        *key = set(s.fill);
    }
    c.secondary_hover = set(s.fill_hover);
    c.secondary_active = set(s.fill_active);
    c.list_hover = set(s.row_hover);
    c.table_hover = set(s.row_hover);
    for key in [
        &mut c.foreground,
        &mut c.popover_foreground,
        &mut c.tab_active_foreground,
        &mut c.sidebar_foreground,
        &mut c.secondary_foreground,
        &mut c.accent_foreground,
        &mut c.sidebar_accent_foreground,
    ] {
        *key = set(s.text);
    }
    for key in [&mut c.muted_foreground, &mut c.tab_foreground] {
        *key = set(s.text_muted);
    }
}

/// Installs the orange light and dark themes and switches to `mode`. Call
/// once, right after `gpui_kit::init`. `Theme::change` reloads these
/// configs on every mode switch, so nothing has to be re-applied by hand.
pub fn apply_theme(mode: ThemeMode, cx: &mut App) {
    let registry = ThemeRegistry::global(cx);
    let mut light = accent_config(registry.default_light_theme(), &LIGHT_ACCENT);
    apply_surfaces(&mut light, &LIGHT_SURFACES);
    let mut dark = accent_config(registry.default_dark_theme(), &DARK_ACCENT);
    apply_surfaces(&mut dark, &DARK_SURFACES);
    let (light, dark) = (Rc::new(light), Rc::new(dark));
    Theme::update(cx, |theme| {
        theme.light_theme = light;
        theme.dark_theme = dark;
    });
    Theme::change(mode, None, cx);
}

/// Resize handle for the gaps between cards: no resting line (the gap is the
/// divider), and an orange pill while the pointer is on it.
pub fn gap_handle() -> ResizeHandleRenderer {
    Rc::new(|handle: &ResizeHandleContext, _: &mut Window, cx: &mut App| {
        let pill = match handle.state() {
            ResizeHandleState::Idle => None,
            ResizeHandleState::Hovered => Some(HANDLE_HOVERED),
            ResizeHandleState::Pressed => Some(HANDLE_PRESSED),
            ResizeHandleState::Dragging => Some(HANDLE_DRAGGING),
        };
        let horizontal = matches!(handle.axis(), Axis::Horizontal);
        // The line keeps the handle's 1px layout; the pill overhangs it evenly.
        let line = if horizontal {
            div().flex_none().flex().w(px(1.)).h_full().items_center()
        } else {
            div()
                .flex_none()
                .flex()
                .h(px(1.))
                .w_full()
                .items_start()
                .justify_center()
        };
        let overhang = px((HANDLE_THICKNESS - 1.) * -0.5);
        let element = match pill {
            None => line,
            Some((length, alpha)) => {
                let pill = div()
                    .flex_none()
                    .rounded_full()
                    .bg(cx.theme().primary.opacity(alpha));
                line.child(if horizontal {
                    pill.w(px(HANDLE_THICKNESS)).h(px(length)).ml(overhang)
                } else {
                    pill.h(px(HANDLE_THICKNESS)).w(px(length)).mt(overhang)
                })
            }
        };
        // Some(..) even at rest: None would bring back the library's line.
        Some(element.into_any_element())
    })
}

/// The finish of a current tab: the colours of its glow, hatch and top
/// highlight. A fully transparent colour leaves that layer out.
#[derive(Clone, Copy)]
pub struct TabFinish {
    pub glow: Hsla,
    pub hatch: Hsla,
    pub highlight: Hsla,
}

impl TabFinish {
    /// The focused pane's tab: lit orange, since orange means focus.
    pub fn focused(cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            glow: theme.primary.opacity(TAB_GLOW_ALPHA),
            hatch: theme.primary.opacity(HATCH_ALPHA),
            highlight: theme.primary_hover.opacity(HIGHLIGHT_ALPHA),
        }
    }

    /// An unfocused pane's tab: only the feet that join it to its card.
    pub fn plain() -> Self {
        Self {
            glow: transparent_black(),
            hatch: transparent_black(),
            highlight: transparent_black(),
        }
    }
}

/// Layers that finish a current tab, bottom to top: the feet that flare
/// into `base`, the hatch, a fade that hides the hatch toward the foot, the
/// glow and the highlight along the top edge. Add them before the tab's
/// content. The tab itself is filled with `base`, rounded on top by
/// `radius`, and must not clip: the feet hang outside it. `scale` is the
/// window's scale factor (the hatch is drawn in device pixels).
pub fn current_tab_layers(
    base: Hsla,
    radius: f32,
    foot: f32,
    finish: TabFinish,
    scale: f32,
) -> Vec<AnyElement> {
    let layer = || div().absolute().inset_0().rounded_t(px(radius));
    let mut layers = vec![tab_feet(base, foot).into_any_element()];
    if finish.hatch.a > 0. {
        let hatch = pattern_slash(finish.hatch, HATCH_WIDTH * scale, HATCH_INTERVAL * scale);
        // Same colour at both stops, so only the alpha moves and the blend
        // stays even all the way down.
        let fade = linear_gradient(
            180.,
            linear_color_stop(base.opacity(0.), HATCH_FADE_START),
            linear_color_stop(base, HATCH_FADE_END),
        );
        layers.push(layer().bg(hatch).into_any_element());
        layers.push(layer().bg(fade).into_any_element());
    }
    if finish.glow.a > 0. {
        let glow = linear_gradient(
            180.,
            linear_color_stop(finish.glow, 0.),
            linear_color_stop(finish.glow.opacity(0.), GLOW_END),
        );
        layers.push(layer().bg(glow).into_any_element());
    }
    if finish.highlight.a > 0. {
        layers.push(top_highlight(finish.highlight, radius).into_any_element());
    }
    layers
}

/// Fill for a pane under a dragged tab: an orange glow from the top that
/// fades out well before the content, instead of a wash over all of it.
pub fn pane_drop_glow(cx: &App) -> Background {
    let accent = cx.theme().primary;
    linear_gradient(
        180.,
        linear_color_stop(accent.opacity(PANE_DROP_GLOW_ALPHA), 0.),
        linear_color_stop(accent.opacity(0.), PANE_DROP_GLOW_END),
    )
}

/// A thin line along a tab's top edge that fades out at both ends. Kept
/// inside the round corners, where the edge is straight.
fn top_highlight(color: Hsla, inset: f32) -> impl IntoElement {
    let half = |from: Hsla, to: Hsla| {
        div().flex_1().h_full().bg(linear_gradient(
            90.,
            linear_color_stop(from, 0.),
            linear_color_stop(to, 1.),
        ))
    };
    div()
        .absolute()
        .top_0()
        .left(px(inset))
        .right(px(inset))
        .h(px(HIGHLIGHT_HEIGHT))
        .flex()
        .child(half(color.opacity(0.), color))
        .child(half(color, color.opacity(0.)))
}

/// Control-point distance that makes a cubic Bezier a quarter circle.
const KAPPA: f32 = 0.552_284_8;

/// Concave curves at a tab's bottom corners, filled with the colour of the
/// surface below, so the tab flares into it like a browser tab. Spans the
/// tab's bottom edge plus `radius` on each side.
fn tab_feet(color: Hsla, radius: f32) -> impl IntoElement {
    // GPUI's canvas element; `canvas` here is the backdrop colour.
    gpui_kit::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let r = px(radius);
            let k = r * KAPPA;
            let bottom = bounds.bottom();
            let (left, right) = (bounds.left() + r, bounds.right() - r);
            let mut path = PathBuilder::fill();
            // Left foot: the square left of the tab, minus a quarter circle
            // centred on its top-left corner.
            path.move_to(point(left, bottom - r));
            path.line_to(point(left, bottom));
            path.line_to(point(left - r, bottom));
            path.cubic_bezier_to(
                point(left, bottom - r),
                point(left - r + k, bottom),
                point(left, bottom - r + k),
            );
            path.close();
            // Right foot, mirrored.
            path.move_to(point(right, bottom - r));
            path.line_to(point(right, bottom));
            path.line_to(point(right + r, bottom));
            path.cubic_bezier_to(
                point(right, bottom - r),
                point(right + r - k, bottom),
                point(right, bottom - r + k),
            );
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .left(px(-radius))
    .right(px(-radius))
    .bottom_0()
    .h(px(radius))
}

// --- Post insight: labels, the row menu and the sort in Clips -----------

/// Gap between a Clips row's label chips, and between the chips of the
/// filter row above the list.
pub const CLIPS_CHIP_GAP: f32 = 4.;
/// A label chip: the padding at its sides, and its corners.
pub const CLIPS_CHIP_PADDING_X: f32 = 6.;
pub const CLIPS_CHIP_RADIUS: f32 = 4.;
/// Most chips a row shows; the others are counted (`+2`).
pub const CLIPS_ROW_MAX_CHIPS: usize = 3;
/// The Labels dialog: its width, the height of its list before it
/// scrolls, the height of a label's row, and the size of its box.
pub const CLIPS_LABELS_WIDTH: f32 = 340.;
pub const CLIPS_LABELS_LIST_HEIGHT: f32 = 240.;
pub const CLIPS_LABELS_ROW_HEIGHT: f32 = 28.;
pub const CLIPS_LABELS_CHECK_SIZE: f32 = 16.;
/// The box of a label in the Labels dialog: on every selected clip, on
/// some, on none.
pub const CLIPS_CHECK_ALL: &str = "icons/square-check.svg";
pub const CLIPS_CHECK_SOME: &str = "icons/square-minus.svg";
pub const CLIPS_CHECK_NONE: &str = "icons/square.svg";
/// Room between the cards Put on Board places side by side.
pub const BOARD_PLACED_CARD_GAP: f32 = 16.;

// --- Open where: the rail goes to what is open, says where a view goes ---
// (the menu on Alt+click or a right click, a drag onto a pane's side or
// middle) and marks the views open in the section (`shell/open_where.rs`).

/// Share of a pane's body, from each side, where a dragged view or tab
/// lands on that side (a new pane there); the rest is the middle.
pub const DROP_EDGE_SHARE: f32 = 0.25;
/// The outline of where a drop lands, inside the card: its inset from the
/// card's edge, its corners and its border.
pub const DROP_AREA_INSET: f32 = 6.;
pub const DROP_AREA_RADIUS: f32 = 10.;
pub const DROP_AREA_BORDER: f32 = 2.;
/// The words on a drop area that is closed (why), in a chip: its padding.
pub const DROP_AREA_NOTE_PADDING_X: f32 = 8.;
pub const DROP_AREA_NOTE_PADDING_Y: f32 = 4.;
/// The dot under a rail button's icon while its view is open in the
/// section: its size and its distance from the button's bottom edge.
pub const RAIL_OPEN_DOT: f32 = 4.;
pub const RAIL_OPEN_DOT_BOTTOM: f32 = 3.;
/// The narrowest the rail's menu (Open Here, to the Right, ...) gets, and
/// the room it keeps from the window's edges.
pub const RAIL_MENU_MIN_WIDTH: f32 = 220.;
pub const RAIL_MENU_MARGIN: f32 = 8.;
/// Room left of a Browser pane's page count in its strip.
pub const TAB_COUNT_GAP: f32 = 6.;

/// Room left of the open dot in a rail button: under the icon's middle.
pub fn rail_open_dot_left() -> Pixels {
    nav_icon_inset() + px((NAV_ICON_SIZE - RAIL_OPEN_DOT) / 2.)
}

#[cfg(test)]
mod tests {
    #[test]
    fn settling_runs_from_nothing_to_all_and_never_back() {
        assert_eq!(super::settle(0.), 0.);
        assert_eq!(super::settle(1.), 1.);
        let steps: Vec<f32> = (0..=20).map(|i| super::settle(i as f32 / 20.)).collect();
        assert!(steps.windows(2).all(|pair| pair[0] < pair[1]));
        // Past half way at a third of the time.
        assert!(super::settle(1. / 3.) > 0.5);
    }

    #[test]
    fn a_tab_width_guess_stays_within_what_a_tab_can_be() {
        assert_eq!(super::tab_width_guess(""), super::PAGE_TAB_MIN_WIDTH.max(68.));
        assert!(super::tab_width_guess("Notes") < super::tab_width_guess("A longer title"));
        // Wide letters take more room than narrow ones.
        assert!(super::tab_width_guess("メモ") > super::tab_width_guess("ab"));
        assert_eq!(super::tab_width_guess(&"x".repeat(200)), super::TAB_MAX_WIDTH);
    }

    use super::*;
    use gpui_kit::component::try_parse_color;
    // `gpui_kit::*` also exports GPUI's `test` attribute; keep the built-in one.
    use core::prelude::v1::test;

    fn accent_strings(accent: &Accent) -> Vec<&'static str> {
        let mut all = vec![
            accent.primary,
            accent.primary_hover,
            accent.primary_active,
            accent.primary_foreground,
            accent.ring,
            accent.caret,
            accent.selection,
            accent.link,
            accent.link_hover,
            accent.link_active,
            accent.list_active,
            accent.list_active_border,
            accent.highlight,
            accent.drop_target,
        ];
        all.extend(accent.charts);
        all
    }

    fn surface_strings(s: &Surfaces) -> Vec<&'static str> {
        vec![
            s.canvas,
            s.card,
            s.strip,
            s.line,
            s.fill,
            s.fill_hover,
            s.fill_active,
            s.row_hover,
            s.text,
            s.text_muted,
        ]
    }

    fn resolved(config: ThemeConfig) -> Theme {
        let mut theme = Theme::default();
        theme.apply_config(&Rc::new(config));
        theme
    }

    fn dark_base() -> ThemeConfig {
        let mut base = ThemeConfig::default();
        base.mode = ThemeMode::Dark;
        base
    }

    /// Whether `c` is the colour written as `expected`, within rounding.
    fn is(c: Hsla, expected: &str) -> bool {
        let (a, b) = (Rgba::from(c), Rgba::from(try_parse_color(expected).unwrap()));
        [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)]
            .into_iter()
            .all(|(x, y)| (x - y).abs() < 0.003)
    }

    #[test]
    fn every_colour_string_parses() {
        // A typo would silently fall back to the library default.
        for s in accent_strings(&DARK_ACCENT)
            .into_iter()
            .chain(accent_strings(&LIGHT_ACCENT))
            .chain(surface_strings(&DARK_SURFACES))
            .chain(surface_strings(&LIGHT_SURFACES))
        {
            assert!(try_parse_color(s).is_ok(), "bad colour {s}");
        }
    }

    fn colour(s: &str) -> Hsla {
        try_parse_color(s).unwrap()
    }

    fn surfaces(mode: ThemeMode) -> &'static Surfaces {
        if mode.is_dark() {
            &DARK_SURFACES
        } else {
            &LIGHT_SURFACES
        }
    }

    #[test]
    fn text_reads_well_on_both_themes() {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let s = surfaces(mode);
            for (behind, name) in [(s.card, "card"), (s.canvas, "canvas")] {
                let text = contrast(colour(s.text), colour(behind));
                assert!(text >= 7., "{mode:?}: text on {name} is {text:.2}:1");
                let muted = contrast(colour(s.text_muted), colour(behind));
                assert!(muted >= 4.5, "{mode:?}: muted text on {name} is {muted:.2}:1");
            }
            // The section chips that are not current stand off the canvas.
            let chip = contrast(colour(s.fill), colour(s.canvas));
            assert!(chip >= 1.1, "{mode:?}: chip on canvas is {chip:.2}:1");
        }
    }

    #[test]
    fn contrast_is_the_wcag_ratio() {
        let (black, white) = (colour("#000000"), colour("#FFFFFF"));
        assert!((contrast(black, white) - 21.).abs() < 0.01);
        assert!((contrast(white, black) - 21.).abs() < 0.01);
        assert!((contrast(white, white) - 1.).abs() < 0.001);
        // The documented ratio of the dark accent's text on orange.
        let on_orange = contrast(colour(DARK_ACCENT.primary_foreground), colour(DARK_ACCENT.primary));
        assert!((6.5..7.5).contains(&on_orange), "{on_orange}");
    }

    #[test]
    fn site_marks_keep_their_colour_where_it_shows() {
        let text = colour(LIGHT_SURFACES.text);
        // White marks take the text colour on the light strip, and keep
        // white on the dark one.
        let light_strip = colour(LIGHT_SURFACES.strip);
        assert!(is(mark_colour(0xFFFFFF, light_strip, text), LIGHT_SURFACES.text));
        let dark_strip = colour(DARK_SURFACES.strip);
        assert!(is(mark_colour(0xFFFFFF, dark_strip, text), "#FFFFFF"));
        // A strong red shows on both.
        assert!(is(mark_colour(0xFF0033, light_strip, text), "#FF0033"));
        assert!(is(mark_colour(0xFF0033, dark_strip, text), "#FF0033"));
    }

    #[test]
    fn board_colours_read_on_both_cards() {
        assert_eq!(BOARD_COLORS[0].1, Color::Ink);
        for (name, color) in BOARD_COLORS {
            for mode in [ThemeMode::Dark, ThemeMode::Light] {
                let drawn = match color {
                    Color::Ink => colour(surfaces(mode).text),
                    Color::Fixed(fixed) => Hsla::from(rgb(fixed)),
                };
                let ratio = contrast(drawn, colour(surfaces(mode).card));
                assert!(ratio >= BOARD_MIN_CONTRAST, "{mode:?}: {name} is {ratio:.2}:1");
            }
        }
    }

    #[test]
    fn the_board_bars_hold_their_parts() {
        // Widths, their text sizes and their dots all grow together.
        for pair in BOARD_WIDTHS.windows(2) {
            assert!(pair[0].1 < pair[1].1 && pair[0].2 < pair[1].2);
        }
        assert!(BOARD_WIDTH_DOTS.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(BOARD_WIDTH_DOTS.iter().all(|dot| *dot < BOARD_BUTTON_SIZE));
        assert!(BOARD_SWATCH_SIZE + 4. * BOARD_SWATCH_RING <= BOARD_BUTTON_SIZE);
        assert!(BOARD_BAR_RADIUS <= CARD_RADIUS);
        // Both parts fit beside each other, and the board is the bigger one.
        assert!(2. * STORYBOARD_PART_MIN < STORYBOARD_SIDE_MIN_WIDTH);
        assert!((0.5..1.).contains(&STORYBOARD_BOARD_SHARE));
        // The grid shows at 100 %.
        assert!(BOARD_GRID_MIN_GAP < BOARD_GRID_STEP);
    }

    #[test]
    fn theme_modes_are_named_dark_and_light() {
        assert_eq!(theme_mode_named("dark"), Some(ThemeMode::Dark));
        assert_eq!(theme_mode_named("light"), Some(ThemeMode::Light));
        for bad in ["", "Dark", "LIGHT", "auto", "system"] {
            assert_eq!(theme_mode_named(bad), None, "{bad}");
        }
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            assert_eq!(theme_mode_named(mode.name()), Some(mode));
            assert_ne!(other_mode(mode), mode);
            assert_eq!(other_mode(other_mode(mode)), mode);
        }
    }

    #[test]
    fn dark_config_is_orange_with_warm_surfaces() {
        let mut config = accent_config(&dark_base(), &DARK_ACCENT);
        apply_surfaces(&mut config, &DARK_SURFACES);
        let theme = resolved(config);

        assert!(theme.is_dark());
        assert!(is(theme.primary, "#F97316"));
        // Derived by the library from primary.
        assert!(is(theme.button_primary, "#F97316"));
        assert!(is(theme.button_primary_foreground, "#1C0A00"));
        assert!(is(theme.ring, "#F97316"));
        assert!(is(theme.drag_border, "#F97316"));

        assert!(is(theme.title_bar, DARK_SURFACES.canvas));
        assert!(is(theme.background, DARK_SURFACES.card));
        assert!(is(theme.tab_bar, DARK_SURFACES.strip));
        assert!(is(theme.border, DARK_SURFACES.line));
        assert_eq!(theme.radius, px(THEME_RADIUS as f32));
        assert_eq!(theme.radius_lg, px(THEME_RADIUS_LG as f32));
    }

    #[test]
    fn light_config_is_orange_with_warm_surfaces() {
        let mut base = ThemeConfig::default();
        base.mode = ThemeMode::Light;
        let mut config = accent_config(&base, &LIGHT_ACCENT);
        apply_surfaces(&mut config, &LIGHT_SURFACES);
        let theme = resolved(config);
        assert!(!theme.is_dark());
        assert!(is(theme.primary, "#EA580C"));
        assert!(is(theme.button_primary, "#EA580C"));

        assert!(is(theme.title_bar, LIGHT_SURFACES.canvas));
        assert!(is(theme.background, LIGHT_SURFACES.card));
        assert!(is(theme.tab_bar, LIGHT_SURFACES.strip));
        assert!(is(theme.border, LIGHT_SURFACES.line));
        assert!(is(theme.secondary, LIGHT_SURFACES.fill));
        assert!(is(theme.foreground, LIGHT_SURFACES.text));
        assert!(is(theme.muted_foreground, LIGHT_SURFACES.text_muted));
    }

    #[test]
    fn tab_finish_strengths_are_valid_alphas_and_stops() {
        for alpha in [
            FOCUS_BORDER_ALPHA,
            ACTIVE_ENTRY_HOVER_ALPHA,
            ACTIVE_ENTRY_PRESS_ALPHA,
            TAB_GLOW_ALPHA,
            CLOSE_FOCUSED_OPACITY,
            CLOSE_IDLE_OPACITY,
            CLOSE_HOVER_OPACITY,
            HATCH_ALPHA,
            HIGHLIGHT_ALPHA,
            GLOW_END,
            HATCH_FADE_START,
            HATCH_FADE_END,
            PANE_DROP_GLOW_ALPHA,
            PANE_DROP_GLOW_END,
        ] {
            assert!((0.0..=1.0).contains(&alpha), "{alpha} is outside 0..1");
        }
        assert!(HATCH_FADE_START < HATCH_FADE_END);
        assert!(GLOW_END > 0. && PANE_DROP_GLOW_END > 0.);
        assert!(HATCH_WIDTH > 0. && HATCH_INTERVAL > 0.);
        // The pointer only ever brightens the close button.
        assert!(CLOSE_HOVER_OPACITY >= CLOSE_FOCUSED_OPACITY);
        assert!(CLOSE_HOVER_OPACITY >= CLOSE_IDLE_OPACITY);
    }

    #[test]
    fn section_chips_float_in_their_row_and_shrink_to_a_circle() {
        // Air above and below each chip, with room for the drop ring.
        assert!(SECTION_TAB_HEIGHT < SECTION_ROW_HEIGHT);
        assert!(px((SECTION_ROW_HEIGHT - SECTION_TAB_HEIGHT) / 2.) >= section_drop_ring_reach());
        assert!(SECTION_BADGE_SIZE < SECTION_TAB_HEIGHT);
        // The smallest chip is the badge in a circle.
        assert_eq!(
            section_tab_padding_left() * 2. + px(SECTION_BADGE_SIZE),
            px(SECTION_TAB_MIN_WIDTH)
        );
        assert!(SECTION_TAB_MIN_WIDTH < SECTION_TAB_MAX_WIDTH);
        // Neighbouring rings may touch but never cover the next chip.
        assert!(px(SECTION_TAB_GAP) >= section_drop_ring_reach());
        // The first chip can line up with the cards, ring room included.
        assert!(section_row_padding() >= px(0.));
    }

    #[test]
    fn the_rail_keeps_its_icons_in_place_when_it_expands() {
        // Collapsed, an entry is a square centred in the rail.
        assert_eq!(nav_padding_x() * 2. + px(NAV_ENTRY_SIZE), px(NAV_WIDTH));
        // Its icon is centred too, at the same inset it keeps expanded.
        assert_eq!(
            nav_icon_inset() * 2. + px(NAV_ICON_SIZE),
            px(NAV_ENTRY_SIZE)
        );
        assert!(nav_width(true) > nav_width(false));
        assert_eq!(nav_width(false), NAV_WIDTH);
        // The divider shows in both states.
        assert!(NAV_DIVIDER_INSET * 2. < NAV_ENTRY_SIZE);
    }

    #[test]
    fn a_plain_finish_leaves_only_the_feet() {
        let finish = TabFinish::plain();
        assert_eq!(finish.glow.a, 0.);
        assert_eq!(finish.hatch.a, 0.);
        assert_eq!(finish.highlight.a, 0.);
    }

    #[test]
    fn feet_stay_clear_of_the_strip_ends_and_fit_their_tab() {
        // A foot never runs off the strip, and fits in the tab's height.
        assert!(TAB_STRIP_PADDING_X >= TAB_FOOT);
        assert!(TAB_FOOT <= TAB_HEIGHT / 2.);
    }

    #[test]
    fn the_startup_pane_area_matches_the_painted_one() {
        // Measured on 1440x900 captures, collapsed and expanded: the cards
        // start under the section row. A token change that moves them shows
        // up here as a deliberate update.
        assert_eq!(initial_pane_area(false), (1148.0, 792.0));
        assert_eq!(initial_pane_area(true), (1008.0, 792.0));
    }

    #[test]
    fn dock_sizes_leave_room_and_fit_the_smallest_window() {
        assert!(DOCK_RIGHT_MIN_WIDTH < DOCK_RIGHT_WIDTH && DOCK_RIGHT_WIDTH < DOCK_RIGHT_MAX_WIDTH);
        assert!(
            DOCK_BOTTOM_MIN_HEIGHT < DOCK_BOTTOM_HEIGHT
                && DOCK_BOTTOM_HEIGHT < DOCK_BOTTOM_MAX_HEIGHT
        );
        // At the startup size both docks open at their default size.
        let (width, height) = workspace_area((WINDOW_WIDTH, WINDOW_HEIGHT), false);
        assert!(width - SIDEBAR_WIDTH - DOCK_RIGHT_WIDTH >= DOCK_KEEP_PANE_WIDTH);
        assert!(height - DOCK_BOTTOM_HEIGHT >= bottom_dock_keep());
        // The smallest window still fits the bottom dock's minimum.
        let (_, min_height) = workspace_area((WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT), false);
        assert!(min_height - DOCK_BOTTOM_MIN_HEIGHT >= pane_column_top());
        // A tab fits its header, and the toggles fit the status bar.
        assert!(DOCK_TAB_HEIGHT < DOCK_HEADER_HEIGHT);
        assert!(STATUS_TOGGLE_SIZE < STATUS_BAR_HEIGHT);
        assert!(STATUS_TOGGLE_ICON_SIZE < STATUS_TOGGLE_SIZE);
    }

    #[test]
    fn the_palette_starts_level_with_the_pane_cards() {
        // Measured on a 1440x900 capture: the pane cards' top border.
        assert_eq!(palette_top(), 82.);
        assert!(PALETTE_WIDTH < WINDOW_MIN_WIDTH);
        assert!(palette_top() + PALETTE_LIST_MAX_HEIGHT < WINDOW_MIN_HEIGHT);
    }

    #[test]
    fn file_tree_rows_hold_their_parts() {
        // The name field and the icon fit inside a row; the header's
        // buttons fit inside the header.
        assert!(TREE_EDIT_HEIGHT < TREE_ROW_HEIGHT);
        assert!(TREE_ICON_SIZE < TREE_ROW_HEIGHT);
        assert!(TREE_TEXT_SIZE < TREE_ROW_HEIGHT);
        assert!(TREE_HEADER_BUTTON_SIZE < SIDEBAR_HEADER_HEIGHT);
        assert!(TREE_HEADER_ICON_SIZE < TREE_HEADER_BUTTON_SIZE);
        assert!((0.0..1.0).contains(&TREE_DIM_OPACITY));
        // Four header buttons and a short name fit the narrowest tree.
        let buttons = 4. * TREE_HEADER_BUTTON_SIZE + 3. * TREE_HEADER_BUTTON_GAP;
        assert!(SIDEBAR_HEADER_PADDING_X + buttons + TREE_HEADER_PADDING_RIGHT < SIDEBAR_MIN_WIDTH);
        assert!(TREE_EDIT_ERROR_MAX_WIDTH <= SIDEBAR_MAX_WIDTH);
    }

    #[test]
    fn the_chooser_fits_its_columns_to_the_pane() {
        // Every column at the widest, one in the smallest pane, never none.
        let many = crate::panes::PaneKind::OPENABLE.len();
        assert_eq!(new_tab_columns(NEW_TAB_MAX_WIDTH, many), NEW_TAB_MAX_COLUMNS);
        let smallest = crate::panes::MIN_PANE_WIDTH - GAP - 2. * CARD_BORDER - 2. * NEW_TAB_PADDING;
        assert_eq!(new_tab_columns(smallest, many), 1);
        assert_eq!(new_tab_columns(0., many), 1);
        assert_eq!(new_tab_columns(f32::NAN, many), 1);
        assert_eq!(new_tab_columns(10_000., many), NEW_TAB_MAX_COLUMNS);
        for tiles in 0..=many {
            for step in 0..=200 {
                let width = step as f32 * 5.;
                let fit = new_tab_columns(width, many);
                let columns = new_tab_columns(width, tiles);
                assert!((1..=fit).contains(&columns), "{width}: {columns} of {fit}");
                // With more than one column, every tile keeps its minimum
                // width.
                if columns > 1 {
                    let tile = (width - (columns - 1) as f32 * NEW_TAB_TILE_GAP) / columns as f32;
                    assert!(tile >= NEW_TAB_TILE_MIN_WIDTH, "{width}: {columns} of {tile}");
                }
                // Balancing never costs a row.
                assert_eq!(tiles.div_ceil(columns), tiles.div_ceil(fit), "{width}: {tiles}");
            }
        }
        // A tile's icon row fits inside its padding, and its corners inside
        // the pane card's.
        assert!(NEW_TAB_ICON_SIZE + 2. * NEW_TAB_TILE_PADDING < NEW_TAB_TILE_MIN_WIDTH);
        assert!(NEW_TAB_TILE_RADIUS <= CARD_RADIUS);
        // A sketch's chip is quieter than a tile.
        assert!(NEW_TAB_CHIP_ICON_SIZE < NEW_TAB_ICON_SIZE);
        assert!(NEW_TAB_CHIP_PADDING_X < NEW_TAB_TILE_PADDING);
        assert!(NEW_TAB_GROUP_GAP > NEW_TAB_HEADING_GAP);
    }

    #[test]
    fn the_chooser_balances_its_rows() {
        // Three tiles side by side, four as two rows of two, where three fit.
        let wide = NEW_TAB_MAX_WIDTH;
        for (tiles, columns) in [(1, 1), (2, 2), (3, 3), (4, 2), (5, 3), (6, 3), (7, 3), (9, 3)] {
            assert_eq!(new_tab_columns(wide, tiles), columns, "{tiles} tiles");
        }
        // Where two fit.
        let two = 2. * NEW_TAB_TILE_MIN_WIDTH + NEW_TAB_TILE_GAP;
        for (tiles, columns) in [(1, 1), (2, 2), (3, 2), (4, 2), (9, 2)] {
            assert_eq!(new_tab_columns(two, tiles), columns, "{tiles} tiles");
        }
        // No tiles at all is still a grid of one column.
        assert_eq!(new_tab_columns(wide, 0), 1);
    }

    #[test]
    fn the_inner_radius_fits_inside_the_card_border() {
        assert!(card_inner_radius() < px(CARD_RADIUS));
        assert!(card_inner_radius() > px(0.));
        assert!(half_gap() * 2. == px(GAP));
    }

    #[test]
    fn nothing_moves_longer_than_the_table_allows() {
        for ms in [
            PANE_ENTER_MS,
            PANE_EXIT_MS,
            TAB_ENTER_MS,
            TAB_EXIT_MS,
            EDGE_ENTER_MS,
            EDGE_EXIT_MS,
            ARRANGE_GLIDE_MS,
        ] {
            assert!(ms > 0 && ms <= MOTION_MAX_MS, "{ms}");
        }
        // Leaving is quicker than coming, as for panes and tabs.
        assert!(EDGE_EXIT_MS < EDGE_ENTER_MS);
        assert_eq!((EDGE_ENTER_MS, EDGE_EXIT_MS), (PANE_ENTER_MS, PANE_EXIT_MS));
    }

    #[test]
    fn a_clips_row_holds_its_lines() {
        // Line heights as drawn: the 14px title, the 12px site line, and two
        // 12px lines of the quote (measured on screen).
        const TITLE_LINE: f32 = 20.;
        const SMALL_LINE: f32 = 18.;
        let lines = TITLE_LINE + SMALL_LINE + 2. * SMALL_LINE + 2. * CLIPS_ROW_LINE_GAP;
        assert!(2. * CLIPS_ROW_PADDING_Y + lines <= CLIPS_ROW_HEIGHT);
        assert!(CLIPS_QUOTE_RULE < CLIPS_QUOTE_INSET);
        assert!(CLIPS_ROW_PADDING_X < CLIPS_PADDING);
        // Long enough to read a saved clip's path, short enough not to
        // linger over the next thing the user does.
        assert!((3_000..=8_000).contains(&STATUS_NOTE_MS));
        assert!(STATUS_NOTE_MAX_WIDTH <= STATUS_PATH_MAX_WIDTH * 2.);
    }
}
