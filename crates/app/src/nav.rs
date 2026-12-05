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
    /// An empty tab to pick a view in (Ctrl+T).
    NewTab,
    /// Goes to the view where it is open, else opens one; Alt+click or a
    /// right click says where it goes (`open_where`).
    View(PaneKind),
    /// The guide, kept at the bottom of the rail apart from the list (and
    /// there also when the views leave it).
    Guide,
}

impl NavEntry {
    /// Every entry, top to bottom: the file tree, New Tab, then the views.
    pub fn all() -> impl Iterator<Item = NavEntry> {
        [NavEntry::Files, NavEntry::NewTab]
            .into_iter()
            .chain(PaneKind::OPENABLE.map(NavEntry::View))
    }

    /// The entries the rail shows, top to bottom: the file tree and New
    /// Tab always, the views only with `views` (a setting; on by default).
    pub fn listed(views: bool) -> Vec<NavEntry> {
        Self::all()
            .filter(|entry| views || !matches!(entry, NavEntry::View(_)))
            .collect()
    }

    pub fn title(self) -> &'static str {
        match self {
            NavEntry::Files => "Files",
            NavEntry::NewTab => "New Tab",
            NavEntry::View(kind) => kind.title(),
            NavEntry::Guide => PaneKind::Guide.title(),
        }
    }

    /// Path of the icon inside the bundled Lucide set.
    pub fn icon_path(self) -> &'static str {
        match self {
            NavEntry::Files => "icons/folder-tree.svg",
            NavEntry::NewTab => "icons/plus.svg",
            NavEntry::View(kind) => kind.icon_path(),
            NavEntry::Guide => PaneKind::Guide.icon_path(),
        }
    }

    /// Whether the entry is marked: Files while the tree shows, New Tab
    /// while the focused pane is an empty tab, a view (or the guide) while
    /// the focused pane shows it.
    pub fn is_on(self, focused: PaneKind, files_visible: bool) -> bool {
        match self {
            NavEntry::Files => files_visible,
            NavEntry::NewTab => focused == PaneKind::Welcome,
            NavEntry::View(kind) => kind == focused,
            NavEntry::Guide => focused == PaneKind::Guide,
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
    fn files_and_new_tab_come_first_then_every_view_in_order() {
        let entries: Vec<NavEntry> = NavEntry::all().collect();
        assert_eq!(entries[..2], [NavEntry::Files, NavEntry::NewTab]);
        assert_eq!(entries.len(), 2 + PaneKind::OPENABLE.len());
        for (entry, kind) in entries[2..].iter().zip(PaneKind::OPENABLE) {
            assert_eq!(*entry, NavEntry::View(kind));
            assert_eq!(entry.title(), kind.title());
            assert_eq!(entry.icon_path(), kind.icon_path());
        }
        assert_eq!(NavEntry::NewTab.title(), "New Tab");
        assert_eq!(NavEntry::NewTab.icon_path(), "icons/plus.svg");
    }

    #[test]
    fn clips_comes_last_in_the_rail() {
        let entries: Vec<NavEntry> = NavEntry::all().collect();
        assert_eq!(entries.last(), Some(&NavEntry::View(PaneKind::Clips)));
        assert_eq!(NavEntry::View(PaneKind::Clips).title(), "Clips");
        assert!(NavEntry::View(PaneKind::Clips).is_on(PaneKind::Clips, false));
    }

    #[test]
    fn the_views_can_leave_the_rail_and_the_rest_stays() {
        assert_eq!(NavEntry::listed(true), NavEntry::all().collect::<Vec<_>>());
        assert_eq!(NavEntry::listed(false), [NavEntry::Files, NavEntry::NewTab]);
    }

    #[test]
    fn the_guide_sits_apart_at_the_bottom_whatever_the_list_shows() {
        // Not in the list, with or without the views: the rail draws it
        // below the list.
        assert!(!NavEntry::all().any(|entry| entry == NavEntry::Guide));
        assert!(!NavEntry::listed(false).contains(&NavEntry::Guide));
        assert!(!NavEntry::all().any(|entry| entry == NavEntry::View(PaneKind::Guide)));
        assert_eq!(NavEntry::Guide.title(), "Guide");
        assert_eq!(NavEntry::Guide.icon_path(), PaneKind::Guide.icon_path());
        assert!(NavEntry::Guide.is_on(PaneKind::Guide, false));
        assert!(!NavEntry::Guide.is_on(PaneKind::Notes, true));
        assert!(!NavEntry::Guide.is_on(PaneKind::Welcome, false));
    }

    #[test]
    fn every_entry_has_its_own_name_and_icon() {
        let entries: Vec<NavEntry> = NavEntry::all().chain([NavEntry::Guide]).collect();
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
    fn each_entry_follows_what_it_stands_for() {
        assert!(NavEntry::Files.is_on(PaneKind::Notes, true));
        assert!(!NavEntry::Files.is_on(PaneKind::Notes, false));
        let notes = NavEntry::View(PaneKind::Notes);
        assert!(notes.is_on(PaneKind::Notes, false));
        assert!(!notes.is_on(PaneKind::Storyboard, true));
        assert!(!NavEntry::NewTab.is_on(PaneKind::Notes, false));
        // With an empty tab focused, New Tab is the one entry marked.
        let marked: Vec<NavEntry> = NavEntry::all()
            .filter(|entry| entry.is_on(PaneKind::Welcome, false))
            .collect();
        assert_eq!(marked, [NavEntry::NewTab]);
    }

    #[test]
    fn toggling_flips_the_rail_and_what_its_button_says() {
        let mut nav = Nav::default();
        assert!(!nav.is_expanded());
        assert!(nav.shows_tooltips());
        assert_eq!(nav.toggle_tooltip(), "Expand navigation");
        let collapsed_icon = nav.toggle_icon();

        nav.toggle();
        assert!(nav.is_expanded());
        assert!(!nav.shows_tooltips());
        assert_eq!(nav.toggle_tooltip(), "Collapse navigation");
        assert_ne!(nav.toggle_icon(), collapsed_icon);

        nav.toggle();
        assert_eq!(nav, Nav::new(false));
    }
}
