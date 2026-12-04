//! Docks: the bottom and right areas beside the panes, like Zed's docks.
//!
//! Each dock is shown or hidden, has a size the user drags (height for the
//! bottom dock, width for the right one), lists the panels registered for
//! its side and shows one of them. Docks are global: switching sections
//! leaves them as they are. Pure data, tested without a window; sizes live
//! in `ui`.

use crate::ui;

/// Where a dock sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DockSide {
    Bottom,
    Right,
}

impl DockSide {
    pub const ALL: [DockSide; 2] = [DockSide::Bottom, DockSide::Right];

    /// Stable name, for command ids and the saved layout.
    pub fn id(self) -> &'static str {
        match self {
            DockSide::Bottom => "bottom",
            DockSide::Right => "right",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            DockSide::Bottom => "Bottom Dock",
            DockSide::Right => "Right Dock",
        }
    }

    /// Icon of its toggle in the status bar.
    pub fn icon_path(self) -> &'static str {
        match self {
            DockSide::Bottom => "icons/panel-bottom.svg",
            DockSide::Right => "icons/panel-right.svg",
        }
    }

    /// Size when first shown, and the range a drag can set.
    fn sizes(self) -> (f32, f32, f32) {
        match self {
            DockSide::Bottom => (
                ui::DOCK_BOTTOM_HEIGHT,
                ui::DOCK_BOTTOM_MIN_HEIGHT,
                ui::DOCK_BOTTOM_MAX_HEIGHT,
            ),
            DockSide::Right => (
                ui::DOCK_RIGHT_WIDTH,
                ui::DOCK_RIGHT_MIN_WIDTH,
                ui::DOCK_RIGHT_MAX_WIDTH,
            ),
        }
    }

    pub fn default_size(self) -> f32 {
        self.sizes().0
    }

    pub fn min_size(self) -> f32 {
        self.sizes().1
    }

    pub fn max_size(self) -> f32 {
        self.sizes().2
    }
}

/// The placeholder layout a panel's body sketches until it is built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelSketch {
    /// Messages above an input line.
    Chat,
    /// A list of people.
    People,
    /// Lines of output above a prompt.
    Console,
    /// None: the shell draws the real panel.
    Built,
    /// Lines of text, newest first.
    Lines,
    /// Cards, one per external tool.
    Tools,
}

/// A panel a dock can show.
#[derive(Debug, PartialEq)]
pub struct PanelSpec {
    /// Stable and unique: command ids and the saved layout use it.
    pub id: &'static str,
    pub title: &'static str,
    /// Path of the icon inside the bundled Lucide set.
    pub icon: &'static str,
    /// One line under the title saying what it will do.
    pub hint: &'static str,
    pub side: DockSide,
    pub sketch: PanelSketch,
}

/// Every dock panel, in tab order per side. A new panel is one more line.
#[rustfmt::skip]
pub const PANELS: &[PanelSpec] = &[
    PanelSpec { id: "ai", title: "AI", icon: "icons/bot.svg", hint: "An assistant beside the work, through the local Claude Code", side: DockSide::Right, sketch: PanelSketch::Chat },
    PanelSpec { id: "collab", title: "Collab", icon: "icons/users.svg", hint: "Who sees what is shared (not decided yet)", side: DockSide::Right, sketch: PanelSketch::People },
    PanelSpec { id: crate::developer::PANEL_ID, title: "Developer", icon: "icons/flask-conical.svg", hint: "Tools that work outside official APIs, at your own risk", side: DockSide::Right, sketch: PanelSketch::Tools },
    PanelSpec { id: "terminal", title: "Terminal", icon: "icons/square-terminal.svg", hint: "A shell in the workspace folder", side: DockSide::Bottom, sketch: PanelSketch::Console },
    PanelSpec { id: crate::convert::PANEL_ID, title: "Convert Queue", icon: "icons/list-video.svg", hint: "Conversions waiting, running and done, one at a time", side: DockSide::Bottom, sketch: PanelSketch::Built },
    PanelSpec { id: "log", title: "Log", icon: "icons/scroll-text.svg", hint: "What the app did, newest first", side: DockSide::Bottom, sketch: PanelSketch::Lines },
];

/// The registered panel with this id.
pub fn panel(id: &str) -> Option<&'static PanelSpec> {
    PANELS.iter().find(|panel| panel.id == id)
}

/// The panels of one side, in tab order.
pub fn panels(side: DockSide) -> impl Iterator<Item = &'static PanelSpec> {
    PANELS.iter().filter(move |panel| panel.side == side)
}

/// How big a dock is drawn: its size, but never so big that the panes keep
/// less than `keep` of `available`, and never under the dock's minimum
/// (on a very small window the panes give way first), nor over `available`.
pub fn fit(size: f32, available: f32, keep: f32, min: f32) -> f32 {
    let room = (available - keep).max(min);
    size.min(room).min(available.max(0.)).max(0.)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dock {
    side: DockSide,
    visible: bool,
    size: f32,
    active: &'static str,
}

impl Dock {
    /// Hidden, at its default size, showing its first panel.
    pub fn new(side: DockSide) -> Self {
        Self {
            side,
            visible: false,
            size: side.default_size(),
            active: panels(side).next().map_or("", |panel| panel.id),
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub fn size(&self) -> f32 {
        self.size
    }

    /// The panel it shows.
    pub fn active(&self) -> Option<&'static PanelSpec> {
        panel(self.active)
    }

    pub fn toggle(&mut self) {
        self.visible = !self.visible;
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    /// Shows panel `id`, showing the dock too. False, changing nothing, for
    /// an unknown id or a panel of the other side.
    pub fn activate(&mut self, id: &str) -> bool {
        let known = self.select(id);
        if known {
            self.visible = true;
        }
        known
    }

    /// Makes panel `id` the one shown, without showing the dock. False,
    /// changing nothing, for an unknown id or a panel of the other side.
    pub fn select(&mut self, id: &str) -> bool {
        match panel(id) {
            Some(panel) if panel.side == self.side => {
                self.active = panel.id;
                true
            }
            _ => false,
        }
    }

    /// Sets the size, held to the side's range. A value that is not a
    /// number is ignored. Returns whether the size changed.
    pub fn set_size(&mut self, size: f32) -> bool {
        if !size.is_finite() {
            return false;
        }
        let size = size.clamp(self.side.min_size(), self.side.max_size());
        let changed = size != self.size;
        self.size = size;
        changed
    }
}

/// Both docks.
#[derive(Clone, Debug, PartialEq)]
pub struct Docks {
    bottom: Dock,
    right: Dock,
}

impl Default for Docks {
    fn default() -> Self {
        Self::new()
    }
}

impl Docks {
    /// Both hidden.
    pub fn new() -> Self {
        Self {
            bottom: Dock::new(DockSide::Bottom),
            right: Dock::new(DockSide::Right),
        }
    }

    pub fn dock(&self, side: DockSide) -> &Dock {
        match side {
            DockSide::Bottom => &self.bottom,
            DockSide::Right => &self.right,
        }
    }

    pub fn dock_mut(&mut self, side: DockSide) -> &mut Dock {
        match side {
            DockSide::Bottom => &mut self.bottom,
            DockSide::Right => &mut self.right,
        }
    }

    /// Shows panel `id` in its dock, showing the dock. False, changing
    /// nothing, for an unknown id.
    pub fn show_panel(&mut self, id: &str) -> bool {
        match panel(id) {
            Some(panel) => self.dock_mut(panel.side).activate(panel.id),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_panel_has_a_unique_id_and_each_side_has_panels() {
        let ids: HashSet<&str> = PANELS.iter().map(|panel| panel.id).collect();
        assert_eq!(ids.len(), PANELS.len());
        for panel in PANELS {
            assert!(!panel.id.is_empty() && !panel.title.is_empty());
            assert!(panel.icon.starts_with("icons/") && panel.icon.ends_with(".svg"));
            // Ids go into command ids and the saved file as they are.
            assert!(panel.id.chars().all(|c| c.is_ascii_lowercase() || c == '-'));
        }
        for side in DockSide::ALL {
            assert!(panels(side).count() > 0, "{side:?} has no panel");
        }
        let right: Vec<&str> = panels(DockSide::Right).map(|p| p.title).collect();
        assert_eq!(right, ["AI", "Collab", "Developer"]);
        let bottom: Vec<&str> = panels(DockSide::Bottom).map(|p| p.title).collect();
        assert_eq!(bottom, ["Terminal", "Convert Queue", "Log"]);
    }

    #[test]
    fn docks_start_hidden_on_their_first_panel() {
        let docks = Docks::new();
        for side in DockSide::ALL {
            let dock = docks.dock(side);
            assert_eq!(dock.side, side);
            assert!(!dock.is_visible());
            assert_eq!(dock.size(), side.default_size());
            assert_eq!(dock.active(), panels(side).next());
        }
    }

    #[test]
    fn toggle_flips_only_its_own_dock() {
        let mut docks = Docks::new();
        docks.dock_mut(DockSide::Bottom).toggle();
        assert!(docks.dock(DockSide::Bottom).is_visible());
        assert!(!docks.dock(DockSide::Right).is_visible());
        docks.dock_mut(DockSide::Bottom).toggle();
        assert!(!docks.dock(DockSide::Bottom).is_visible());
    }

    #[test]
    fn activating_a_panel_shows_its_dock() {
        let mut docks = Docks::new();
        assert!(docks.show_panel("log"));
        let bottom = docks.dock(DockSide::Bottom);
        assert!(bottom.is_visible());
        assert_eq!(bottom.active().map(|p| p.id), Some("log"));
        // The other dock is left alone.
        assert!(!docks.dock(DockSide::Right).is_visible());

        // Already shown: it stays shown and switches panel.
        assert!(docks.show_panel("terminal"));
        assert_eq!(
            docks.dock(DockSide::Bottom).active().map(|p| p.id),
            Some("terminal")
        );
    }

    #[test]
    fn unknown_or_foreign_panel_ids_are_ignored() {
        let mut docks = Docks::new();
        let before = docks.clone();
        assert!(!docks.show_panel("nope"));
        assert!(!docks.show_panel(""));
        assert!(!docks.show_panel("AI"));
        assert_eq!(docks, before);
        // A dock refuses a panel of the other side.
        assert!(!docks.dock_mut(DockSide::Bottom).activate("ai"));
        assert!(!docks.dock_mut(DockSide::Right).select("log"));
        assert_eq!(docks, before);
    }

    #[test]
    fn select_changes_the_panel_but_not_visibility() {
        let mut dock = Dock::new(DockSide::Bottom);
        assert!(dock.select("log"));
        assert!(!dock.is_visible());
        assert_eq!(dock.active().map(|p| p.id), Some("log"));
    }

    #[test]
    fn sizes_are_clamped_to_the_side_range() {
        for side in DockSide::ALL {
            let mut dock = Dock::new(side);
            assert!(dock.set_size(side.min_size() - 50.));
            assert_eq!(dock.size(), side.min_size());
            assert!(dock.set_size(side.max_size() + 500.));
            assert_eq!(dock.size(), side.max_size());
            assert!(!dock.set_size(side.max_size() + 1.), "no change");
            let middle = (side.min_size() + side.max_size()) / 2.;
            assert!(dock.set_size(middle));
            assert_eq!(dock.size(), middle);
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                assert!(!dock.set_size(bad));
                assert_eq!(dock.size(), middle);
            }
            assert!(side.min_size() < side.default_size());
            assert!(side.default_size() < side.max_size());
        }
    }

    #[test]
    fn fit_leaves_room_for_the_panes() {
        // Plenty of room: the size as it is.
        assert_eq!(fit(300., 1200., 320., 200.), 300.);
        // Tight: the panes keep their share.
        assert_eq!(fit(700., 900., 320., 200.), 580.);
        // Very tight: the dock keeps its minimum, the panes give way.
        assert_eq!(fit(300., 400., 320., 200.), 200.);
        // Never more than there is.
        assert_eq!(fit(300., 150., 320., 200.), 150.);
        assert_eq!(fit(300., -10., 320., 200.), 0.);
    }
}
