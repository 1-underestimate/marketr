//! The navigation rail on the left: what it lists and whether it shows the
//! names. Collapsed, it is a column of icons with tooltips; expanded, a row
//! per entry with its icon and name. Pure data, tested without a window;
//! sizes live in `ui`.

use crate::panes::PaneKind;

/// One entry in the rail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavEntry {
    /// Shows or hides the file tree card.
    Files,
    /// Opens a view, splitting the focused pane.
    View(PaneKind),
}

impl NavEntry {
    /// Every entry, top to bottom: the file tree, then the views.
    pub fn all() -> impl Iterator<Item = NavEntry> {
        std::iter::once(NavEntry::Files).chain(PaneKind::OPENABLE.map(NavEntry::View))
    }

    pub fn title(self) -> &'static str {
        match self {
            NavEntry::Files => "Files",
            NavEntry::View(kind) => kind.title(),
        }
    }

    /// Path of the icon inside the bundled Lucide set.
    pub fn icon_path(self) -> &'static str {
        match self {
            NavEntry::Files => "icons/folder-tree.svg",
            NavEntry::View(kind) => kind.icon_path(),
        }
    }

    /// Whether the entry is marked: Files while the tree shows, a view while
    /// the focused pane shows it.
    pub fn is_on(self, focused: PaneKind, files_visible: bool) -> bool {
        match self {
            NavEntry::Files => files_visible,
            NavEntry::View(kind) => kind == focused,
        }
    }
}

/// Whether the rail shows names next to its icons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Nav {
    expanded: bool,
}

impl Nav {
    pub fn new(expanded: bool) -> Self {
        Self { expanded }
    }

    pub fn is_expanded(self) -> bool {
        self.expanded
    }

    pub fn toggle(&mut self) {
        self.expanded = !self.expanded;
    }

    /// Entries name themselves when expanded; collapsed, they need tooltips.
    pub fn shows_tooltips(self) -> bool {
        !self.expanded
    }

    /// Tooltip of the button that toggles the rail: what a press does.
    pub fn toggle_tooltip(self) -> &'static str {
        if self.expanded {
            "Collapse navigation"
        } else {
            "Expand navigation"
        }
    }

    /// The same, as a View menu item.
    pub fn menu_label(self) -> &'static str {
        if self.expanded {
            "Collapse Navigation"
        } else {
            "Expand Navigation"
        }
    }

    /// Icon of the toggle button: the panel opening or closing.
    pub fn toggle_icon(self) -> &'static str {
        if self.expanded {
            "icons/panel-left-close.svg"
        } else {
            "icons/panel-left-open.svg"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_comes_first_then_every_view_in_order() {
        let entries: Vec<NavEntry> = NavEntry::all().collect();
        assert_eq!(entries[0], NavEntry::Files);
        assert_eq!(entries.len(), 1 + PaneKind::OPENABLE.len());
        for (entry, kind) in entries[1..].iter().zip(PaneKind::OPENABLE) {
            assert_eq!(*entry, NavEntry::View(kind));
            assert_eq!(entry.title(), kind.title());
            assert_eq!(entry.icon_path(), kind.icon_path());
        }
    }

    #[test]
    fn every_entry_has_its_own_name_and_icon() {
        let entries: Vec<NavEntry> = NavEntry::all().collect();
        for (i, a) in entries.iter().enumerate() {
            assert!(!a.title().is_empty());
            assert!(a.icon_path().starts_with("icons/") && a.icon_path().ends_with(".svg"));
            for b in &entries[i + 1..] {
                assert_ne!(a.title(), b.title());
                assert_ne!(a.icon_path(), b.icon_path());
            }
        }
    }

    #[test]
    fn files_follows_the_tree_and_a_view_follows_the_focused_pane() {
        assert!(NavEntry::Files.is_on(PaneKind::Notes, true));
        assert!(!NavEntry::Files.is_on(PaneKind::Notes, false));
        let notes = NavEntry::View(PaneKind::Notes);
        assert!(notes.is_on(PaneKind::Notes, false));
        assert!(!notes.is_on(PaneKind::Storyboard, true));
        // The Welcome pane has no entry, so nothing but Files is marked.
        let marked = NavEntry::all()
            .filter(|entry| entry.is_on(PaneKind::Welcome, false))
            .count();
        assert_eq!(marked, 0);
    }

    #[test]
    fn toggling_flips_the_rail_and_what_its_button_says() {
        let mut nav = Nav::default();
        assert!(!nav.is_expanded());
        assert!(nav.shows_tooltips());
        assert_eq!(nav.toggle_tooltip(), "Expand navigation");
        assert_eq!(nav.menu_label(), "Expand Navigation");
        let collapsed_icon = nav.toggle_icon();

        nav.toggle();
        assert!(nav.is_expanded());
        assert!(!nav.shows_tooltips());
        assert_eq!(nav.toggle_tooltip(), "Collapse navigation");
        assert_eq!(nav.menu_label(), "Collapse Navigation");
        assert_ne!(nav.toggle_icon(), collapsed_icon);

        nav.toggle();
        assert_eq!(nav, Nav::new(false));
    }
}
