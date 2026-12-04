//! Sections: named workspaces, each with its own pane layout.
//!
//! The section row switches between them, a chip dropped on another chip
//! takes its place, and a pane's tab can be dragged from one section to
//! another. Pure data, tested without a window.

use crate::panes::{PaneKind, PaneTree, Space};

/// Alt+1 to Alt+9 reach this many sections, so adding stops here.
pub const MAX_SECTIONS: usize = 9;

/// Where the default layouts are built: the pane area of the first window,
/// so they are shaped for the window they first show in (a larger area
/// would put more views side by side than that window holds). Every default
/// view still gets a split of its own there.
fn default_layout_area() -> (f32, f32) {
    crate::ui::initial_pane_area(false)
}

pub struct Section {
    /// Stable and unique; never reused, unlike the position.
    pub id: u32,
    pub name: String,
    pub panes: PaneTree,
}

impl Section {
    /// A section showing `kinds`, opened in order with the normal split rule.
    /// Focus ends on the first pane.
    fn with_views(id: u32, name: &str, kinds: &[PaneKind]) -> Self {
        let mut panes = PaneTree::new();
        for kind in kinds {
            panes.open(*kind, default_layout_area());
        }
        if let Some(first) = panes.leaf_ids().first() {
            panes.focus(*first);
        }
        Self {
            id,
            name: name.to_string(),
            panes,
        }
    }
}

pub struct Sections {
    items: Vec<Section>,
    active: usize,
    next_id: u32,
}

impl Sections {
    /// Social, Story, Contents and Research, with Social active.
    pub fn defaults() -> Self {
        let items = vec![
            Section::with_views(1, "Social", &[PaneKind::Social, PaneKind::Analytics]),
            Section::with_views(2, "Story", &[PaneKind::Storyboard, PaneKind::Notes]),
            Section::with_views(
                3,
                "Contents",
                &[PaneKind::Assets, PaneKind::PostEditor, PaneKind::Calendar],
            ),
            Section::with_views(4, "Research", &[PaneKind::Browser, PaneKind::Notes]),
        ];
        Self {
            items,
            active: 0,
            next_id: 5,
        }
    }

    /// Sections rebuilt from a saved layout, as `persist` does. Ids must be
    /// unique and there must be 1 to `MAX_SECTIONS` (the caller checks);
    /// `None` for an empty list. An active index past the end becomes 0.
    /// New ids continue after the largest.
    pub fn restore(items: Vec<Section>, active: usize) -> Option<Self> {
        let next_id = items.iter().map(|section| section.id).max()? + 1;
        let active = if active < items.len() { active } else { 0 };
        Some(Self {
            items,
            active,
            next_id,
        })
    }

    pub fn items(&self) -> &[Section] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn active(&self) -> &Section {
        &self.items[self.active]
    }

    pub fn active_mut(&mut self) -> &mut Section {
        &mut self.items[self.active]
    }

    /// Position of the section with this id.
    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.items.iter().position(|section| section.id == id)
    }

    /// Moves section `id` to where section `target` is (a chip dropped on
    /// another), as `TabSet::move_to` does; the ones between shift over.
    /// The active section stays the same section; ids and panes go with
    /// their sections. False, changing nothing, for an unknown id or onto
    /// itself.
    pub fn move_section(&mut self, id: u32, target: u32) -> bool {
        let (Some(from), Some(to)) = (self.index_of(id), self.index_of(target)) else {
            return false;
        };
        if from == to {
            return false;
        }
        let active = self.items[self.active].id;
        let section = self.items.remove(from);
        self.items.insert(to, section);
        self.active = self.index_of(active).unwrap_or(0);
        true
    }

    /// Makes `index` the active section. False when there is no such section.
    pub fn switch_to(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.active = index;
            true
        } else {
            false
        }
    }

    /// Activates the next section, wrapping from the last to the first.
    pub fn next(&mut self) {
        self.active = (self.active + 1) % self.items.len();
    }

    /// Activates the previous section, wrapping from the first to the last.
    pub fn previous(&mut self) {
        self.active = (self.active + self.items.len() - 1) % self.items.len();
    }

    /// Adds an empty section ("Section N", one empty tab) and activates it.
    /// Returns its position, or `None` when `MAX_SECTIONS` are open.
    pub fn add(&mut self) -> Option<usize> {
        if self.items.len() >= MAX_SECTIONS {
            return None;
        }
        // Number after the current count, skipping names already taken.
        let mut number = self.items.len() + 1;
        let name = loop {
            let name = format!("Section {number}");
            if self.items.iter().all(|section| section.name != name) {
                break name;
            }
            number += 1;
        };
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Section {
            id,
            name,
            panes: PaneTree::new(),
        });
        self.active = self.items.len() - 1;
        Some(self.active)
    }

    /// Removes a section. The last remaining section is never removed.
    ///
    /// When the active section goes, the one that takes its position becomes
    /// active (the previous one if it was last).
    pub fn remove(&mut self, index: usize) -> bool {
        if index >= self.items.len() || self.items.len() == 1 {
            return false;
        }
        self.items.remove(index);
        if index < self.active || self.active >= self.items.len() {
            self.active -= 1;
        }
        true
    }

    /// Whether a pane moved into section `index` would find room there.
    pub fn can_receive(&self, index: usize) -> bool {
        self.items
            .get(index)
            .is_some_and(|section| section.panes.can_place())
    }

    /// Closes pane `pane` of the section at `index`. False, changing
    /// nothing, for a missing section or pane.
    pub fn close_pane(&mut self, index: usize, pane: u32) -> bool {
        self.items
            .get_mut(index)
            .is_some_and(|section| section.panes.close(pane))
    }

    /// Moves a pane from one section to another, as when its tab is dropped
    /// on a section tab.
    ///
    /// The view opens in `to` without replacing any of its views (see
    /// `PaneTree::place`; `space` is where `to` is drawn), then the pane
    /// leaves `from`, which shows an empty tab if it becomes empty. The
    /// active section stays the same. Returns the pane's id in `to`, so
    /// what the shell keeps for the pane can follow it there. Refused
    /// (`None`), changing nothing: moving within one section, a missing
    /// section or pane, an empty tab, and a target that is full.
    pub fn move_pane(&mut self, from: usize, pane: u32, to: usize, space: &Space) -> Option<u32> {
        if from == to || from >= self.items.len() || to >= self.items.len() {
            return None;
        }
        let kind = match self.items[from].panes.kind_of(pane) {
            None | Some(PaneKind::Welcome) => return None,
            Some(kind) => kind,
        };
        // Placed first, so a full target leaves the source untouched.
        let placed = self.items[to].panes.place(kind, space)?;
        self.items[from].panes.take(pane).map(|_| placed)
    }
}

/// The question before a section closes: its title, and what goes with it.
/// `panes`: the section's views in order, each with the pages it holds (a
/// Browser pane's tabs; 0 for the others). The empty tab is left out.
/// No plural forms: the list and the count stand apart from the sentence,
/// so it can be put in another language whole (design.md, section 9).
pub fn close_question(name: &str, panes: &[(PaneKind, usize)]) -> (String, String) {
    let names: Vec<String> = panes
        .iter()
        .filter(|(kind, _)| *kind != PaneKind::Welcome)
        .map(|(kind, pages)| match pages {
            0 => kind.title().to_string(),
            pages => format!("{} (pages: {pages})", kind.title()),
        })
        .collect();
    let text = if names.is_empty() {
        "Files in the folder stay as they are.".to_string()
    } else {
        format!(
            "Views that close with it: {}. Files in the folder stay as they are.",
            names.join(", ")
        )
    };
    (format!("Close the section {name}?"), text)
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};

    use super::*;
    use crate::panes::{MAX_PANES, Node};

    const AREA: (f32, f32) = (1200.0, 800.0);
    /// The pane area of the 1440x900 startup window, with the shell's gap.
    fn startup_space() -> Space {
        Space {
            gap: crate::ui::GAP,
            ..Space::even(crate::ui::initial_pane_area(false))
        }
    }

    /// Views shown in all sections, not counting empty tabs.
    fn views(sections: &Sections) -> usize {
        sections
            .items()
            .iter()
            .flat_map(kinds)
            .filter(|kind| *kind != PaneKind::Welcome)
            .count()
    }

    fn kinds(section: &Section) -> Vec<PaneKind> {
        section
            .panes
            .leaf_ids()
            .into_iter()
            .filter_map(|id| section.panes.kind_of(id))
            .collect()
    }

    fn names(sections: &Sections) -> Vec<&str> {
        sections.items().iter().map(|s| s.name.as_str()).collect()
    }

    #[test]
    fn the_close_question_names_what_goes_with_the_section() {
        let (title, text) = close_question(
            "Research",
            &[(PaneKind::Browser, 3), (PaneKind::Notes, 0), (PaneKind::Storyboard, 0)],
        );
        assert_eq!(title, "Close the section Research?");
        assert_eq!(
            text,
            "Views that close with it: Browser (pages: 3), Notes, Storyboard. Files in the folder stay as they are."
        );
        // One page is counted as many are: no plural forms.
        let (_, text) = close_question("Social", &[(PaneKind::Browser, 1), (PaneKind::Welcome, 0)]);
        assert_eq!(
            text,
            "Views that close with it: Browser (pages: 1). Files in the folder stay as they are."
        );
        // Only an empty tab: nothing to list.
        let (_, text) = close_question("Other", &[(PaneKind::Welcome, 0)]);
        assert_eq!(text, "Files in the folder stay as they are.");
    }

    #[test]
    fn defaults_have_social_story_contents_research() {
        let sections = Sections::defaults();
        assert_eq!(names(&sections), vec!["Social", "Story", "Contents", "Research"]);
        assert_eq!(sections.active_index(), 0);
        assert_eq!(sections.active().name, "Social");

        let items = sections.items();
        assert_eq!(kinds(&items[0]), vec![PaneKind::Social, PaneKind::Analytics]);
        assert_eq!(kinds(&items[1]), vec![PaneKind::Storyboard, PaneKind::Notes]);
        assert_eq!(
            kinds(&items[2]),
            vec![PaneKind::Assets, PaneKind::PostEditor, PaneKind::Calendar]
        );
        assert_eq!(kinds(&items[3]), vec![PaneKind::Browser, PaneKind::Notes]);

        for section in items {
            // Focus starts on the first pane.
            assert_eq!(section.panes.focused(), section.panes.leaf_ids()[0]);
        }
        // Unique, and 1 to 4 in order.
        let ids: Vec<u32> = items.iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![1, 2, 3, 4]);
    }

    #[test]
    fn restore_keeps_order_and_ids_and_clamps_the_active_index() {
        let section = |id: u32, name: &str| Section {
            id,
            name: name.to_string(),
            panes: PaneTree::new(),
        };
        assert!(Sections::restore(Vec::new(), 0).is_none());

        let mut sections =
            Sections::restore(vec![section(7, "B"), section(3, "A")], 1).unwrap();
        assert_eq!(names(&sections), vec!["B", "A"]);
        assert_eq!(sections.active().id, 3);
        // A new section gets an id after the largest, never a used one.
        sections.add();
        assert_eq!(sections.active().id, 8);

        let sections = Sections::restore(vec![section(1, "Only")], 5).unwrap();
        assert_eq!(sections.active_index(), 0);
    }

    #[test]
    fn switch_to_accepts_only_existing_sections() {
        let mut sections = Sections::defaults();
        assert!(sections.switch_to(2));
        assert_eq!(sections.active().name, "Contents");
        assert!(!sections.switch_to(4));
        assert!(!sections.switch_to(usize::MAX));
        assert_eq!(sections.active_index(), 2);
    }

    #[test]
    fn next_and_previous_wrap_around() {
        let mut sections = Sections::defaults();
        sections.previous();
        assert_eq!(sections.active_index(), 3);
        sections.next();
        assert_eq!(sections.active_index(), 0);
        sections.next();
        assert_eq!(sections.active_index(), 1);
    }

    #[test]
    fn next_and_previous_stay_put_with_one_section() {
        let mut sections = Sections::defaults();
        while sections.len() > 1 {
            assert!(sections.remove(0));
        }
        sections.next();
        assert_eq!(sections.active_index(), 0);
        sections.previous();
        assert_eq!(sections.active_index(), 0);
    }

    #[test]
    fn add_creates_an_active_empty_section_with_a_fresh_id() {
        let mut sections = Sections::defaults();
        let index = sections.add().unwrap();
        assert_eq!(index, 4);
        assert_eq!(sections.active_index(), 4);
        let added = sections.active();
        assert_eq!(added.name, "Section 5");
        assert_eq!(kinds(added), vec![PaneKind::Welcome]);
        assert!(sections.items()[..4].iter().all(|s| s.id != added.id));
    }

    #[test]
    fn added_names_and_ids_stay_unique_after_removals() {
        let mut sections = Sections::defaults();
        sections.add(); // Section 5
        let first_id = sections.active().id;
        assert!(sections.remove(1));
        sections.add(); // 5 would clash, so Section 6
        assert_eq!(sections.active().name, "Section 6");
        assert_ne!(sections.active().id, first_id);
    }

    #[test]
    fn add_stops_at_the_maximum() {
        let mut sections = Sections::defaults();
        while sections.len() < MAX_SECTIONS {
            assert!(sections.add().is_some());
        }
        let active = sections.active_index();
        assert_eq!(sections.add(), None);
        assert_eq!(sections.len(), MAX_SECTIONS);
        assert_eq!(sections.active_index(), active);
    }

    #[test]
    fn the_last_section_is_never_removed() {
        let mut sections = Sections::defaults();
        assert!(!sections.remove(4));
        while sections.len() > 1 {
            assert!(sections.remove(sections.len() - 1));
        }
        assert!(!sections.remove(0));
        assert_eq!(sections.len(), 1);
        assert_eq!(sections.active().name, "Social");
    }

    #[test]
    fn removing_the_active_section_activates_the_one_in_its_place() {
        let mut sections = Sections::defaults();
        sections.switch_to(1);
        assert!(sections.remove(1));
        assert_eq!(sections.active().name, "Contents");

        // The last one goes: the new last one takes over.
        sections.switch_to(2);
        assert!(sections.remove(2));
        assert_eq!(sections.active().name, "Contents");
        assert_eq!(names(&sections), vec!["Social", "Contents"]);
    }

    #[test]
    fn removing_another_section_keeps_the_same_section_active() {
        let mut sections = Sections::defaults();
        sections.switch_to(2);
        assert!(sections.remove(0));
        assert_eq!(sections.active().name, "Contents");
        assert!(sections.remove(2));
        assert_eq!(sections.active().name, "Contents");
        assert!(sections.active_index() < sections.len());
    }

    fn ids(sections: &Sections) -> Vec<u32> {
        sections.items().iter().map(|s| s.id).collect()
    }

    #[test]
    fn move_section_takes_the_target_place_forward_and_backward() {
        let mut sections = Sections::defaults();
        // Social (1) onto Contents (3): the two between shift left.
        assert!(sections.move_section(1, 3));
        assert_eq!(names(&sections), vec!["Story", "Contents", "Social", "Research"]);
        assert_eq!(ids(&sections), vec![2, 3, 1, 4]);

        // Research (4) onto Story (2): the rest shift right.
        assert!(sections.move_section(4, 2));
        assert_eq!(names(&sections), vec!["Research", "Story", "Contents", "Social"]);
        assert_eq!(ids(&sections), vec![4, 2, 3, 1]);
    }

    #[test]
    fn move_section_refuses_itself_and_unknown_ids() {
        let mut sections = Sections::defaults();
        sections.switch_to(2);
        for (id, target) in [(2, 2), (99, 1), (1, 99), (0, 0)] {
            assert!(!sections.move_section(id, target), "{id} onto {target}");
            assert_eq!(ids(&sections), vec![1, 2, 3, 4]);
            assert_eq!(sections.active_index(), 2);
        }
    }

    #[test]
    fn move_section_keeps_the_active_section_and_what_each_holds() {
        let mut sections = Sections::defaults();
        sections.switch_to(1); // Story
        let before: HashMap<u32, (String, Node)> = sections
            .items()
            .iter()
            .map(|s| (s.id, (s.name.clone(), s.panes.root().clone())))
            .collect();

        // The active one itself moves.
        assert!(sections.move_section(2, 4));
        assert_eq!(sections.active().id, 2);
        assert_eq!(sections.active_index(), 3);
        // Others move across it.
        assert!(sections.move_section(4, 1));
        assert_eq!(sections.active().id, 2);
        assert_eq!(sections.active_index(), 3);
        assert!(sections.move_section(2, 4));
        assert_eq!(sections.active().id, 2);
        assert_eq!(sections.active_index(), 0);

        for section in sections.items() {
            let (name, root) = &before[&section.id];
            assert_eq!((&section.name, section.panes.root()), (name, root));
        }
        // New ids carry on as before.
        sections.add();
        assert_eq!(sections.active().id, 5);
    }

    #[test]
    fn move_pane_takes_the_view_to_the_other_section() {
        let mut sections = Sections::defaults();
        sections.switch_to(1);
        let notes = sections.items()[1].panes.leaf_ids()[1];
        let moved = sections.move_pane(1, notes, 0, &Space::even(AREA)).unwrap();

        assert_eq!(kinds(&sections.items()[1]), vec![PaneKind::Storyboard]);
        let social = &sections.items()[0];
        assert_eq!(
            kinds(social),
            vec![PaneKind::Social, PaneKind::Notes, PaneKind::Analytics]
        );
        // The moved view is focused where it landed; the active section stays.
        assert_eq!(social.panes.focused_kind(), PaneKind::Notes);
        assert_eq!(sections.active_index(), 1);
        // The id returned is where it landed, so the shell can follow it.
        assert_eq!(social.panes.focused(), moved);
        assert_eq!(social.panes.kind_of(moved), Some(PaneKind::Notes));
    }

    #[test]
    fn moving_the_last_pane_out_leaves_an_empty_tab() {
        let mut sections = Sections::defaults();
        let index = sections.add().unwrap();
        let id = sections.active_mut().panes.open(PaneKind::Converter, AREA);
        assert!(sections.move_pane(index, id, 0, &Space::even(AREA)).is_some());
        assert_eq!(kinds(&sections.items()[index]), vec![PaneKind::Welcome]);
        assert!(kinds(&sections.items()[0]).contains(&PaneKind::Converter));
        assert_eq!(sections.active_index(), index);
    }

    #[test]
    fn moving_into_an_empty_section_fills_its_empty_tab() {
        let mut sections = Sections::defaults();
        let target = sections.add().unwrap();
        sections.switch_to(1);
        let storyboard = sections.items()[1].panes.leaf_ids()[0];
        assert!(sections.move_pane(1, storyboard, target, &Space::even(AREA)).is_some());
        let landed = &sections.items()[target];
        assert_eq!(kinds(landed), vec![PaneKind::Storyboard]);
        assert_eq!(landed.panes.focused_kind(), PaneKind::Storyboard);
        assert_eq!(sections.active_index(), 1);
    }

    #[test]
    fn a_move_fills_the_empty_tab_and_an_empty_tab_never_moves() {
        let mut sections = Sections::defaults();
        let space = startup_space();
        // Social, the active section, gets an empty tab beside its two
        // views; its first view takes the focus back.
        assert_eq!(sections.active_index(), 0);
        let blank = sections.active_mut().panes.new_tab(&space).unwrap();
        let social = sections.items()[0].panes.leaf_ids()[0];
        assert!(sections.active_mut().panes.focus(social));

        // The empty tab refuses to move, among other panes too.
        assert!(sections.move_pane(0, blank, 1, &space).is_none());
        // A view moved in lands in it, without a split.
        let notes = sections.items()[1].panes.leaf_ids()[1];
        assert_eq!(sections.move_pane(1, notes, 0, &space), Some(blank));
        let target = &sections.items()[0].panes;
        assert_eq!(target.kind_of(blank), Some(PaneKind::Notes));
        assert_eq!(target.focused(), blank);
        assert_eq!(target.leaf_count(), 3);
        assert_eq!(target.blank(), None);
    }

    #[test]
    fn moving_within_one_section_is_refused() {
        let mut sections = Sections::defaults();
        let notes = sections.items()[1].panes.leaf_ids()[1];
        assert!(sections.move_pane(1, notes, 1, &Space::even(AREA)).is_none());
        assert_eq!(
            kinds(&sections.items()[1]),
            vec![PaneKind::Storyboard, PaneKind::Notes]
        );
    }

    #[test]
    fn moving_missing_sections_panes_or_an_empty_tab_is_refused() {
        let mut sections = Sections::defaults();
        let notes = sections.items()[1].panes.leaf_ids()[1];
        assert!(sections.move_pane(1, notes, 9, &Space::even(AREA)).is_none());
        assert!(sections.move_pane(9, notes, 0, &Space::even(AREA)).is_none());
        assert!(sections.move_pane(1, 999, 0, &Space::even(AREA)).is_none());

        let empty = sections.add().unwrap();
        let blank = sections.items()[empty].panes.leaf_ids()[0];
        assert!(sections.move_pane(empty, blank, 1, &Space::even(AREA)).is_none());
        assert_eq!(kinds(&sections.items()[1]), vec![PaneKind::Storyboard, PaneKind::Notes]);
        assert_eq!(kinds(&sections.items()[empty]), vec![PaneKind::Welcome]);
    }

    #[test]
    fn index_of_finds_sections_by_id() {
        let mut sections = Sections::defaults();
        let contents = sections.items()[2].id;
        assert_eq!(sections.index_of(contents), Some(2));
        sections.remove(0);
        assert_eq!(sections.index_of(contents), Some(1));
        assert_eq!(sections.index_of(12345), None);
    }

    #[test]
    fn two_moves_into_one_section_keep_every_view() {
        let mut sections = Sections::defaults();
        let space = startup_space();
        let total = views(&sections);
        let [storyboard, notes] = sections.items()[1].panes.leaf_ids()[..] else {
            panic!("Story has two panes");
        };

        assert!(sections.move_pane(1, notes, 2, &space).is_some());
        // Every Contents pane is now 566x390, too small to split: the first
        // one splits anyway instead of Notes being replaced.
        assert!(sections.move_pane(1, storyboard, 2, &space).is_some());

        assert_eq!(kinds(&sections.items()[1]), vec![PaneKind::Welcome]);
        assert_eq!(
            kinds(&sections.items()[2]),
            vec![
                PaneKind::Assets,
                PaneKind::Storyboard,
                PaneKind::Notes,
                PaneKind::PostEditor,
                PaneKind::Calendar
            ]
        );
        assert_eq!(sections.items()[2].panes.focused_kind(), PaneKind::Storyboard);
        assert_eq!(views(&sections), total);
    }

    #[test]
    fn a_move_splits_the_largest_pane_that_fits() {
        let mut sections = Sections::defaults();
        let space = startup_space();
        let [storyboard, notes] = sections.items()[1].panes.leaf_ids()[..] else {
            panic!("Story has two panes");
        };
        // Social is Social | Analytics, 566x780 each, Social focused.
        assert!(sections.move_pane(1, notes, 0, &space).is_some());
        // The focused Notes is now 566x390; Analytics still has room.
        assert!(sections.move_pane(1, storyboard, 0, &space).is_some());
        assert_eq!(
            kinds(&sections.items()[0]),
            vec![
                PaneKind::Social,
                PaneKind::Notes,
                PaneKind::Analytics,
                PaneKind::Storyboard
            ]
        );
    }

    #[test]
    fn a_full_section_refuses_a_move_and_the_view_stays() {
        const HUGE: (f32, f32) = (16000.0, 12000.0);
        let mut sections = Sections::defaults();
        let full = sections.add().unwrap();
        for kind in &PaneKind::OPENABLE[..MAX_PANES] {
            sections.active_mut().panes.open(*kind, HUGE);
        }
        assert!(!sections.can_receive(full));
        assert!(sections.can_receive(0));
        assert!(!sections.can_receive(99));

        sections.switch_to(0);
        let converter = sections.active_mut().panes.open(PaneKind::Converter, AREA);
        let social = kinds(&sections.items()[0]);
        let target = kinds(&sections.items()[full]);
        assert!(sections.move_pane(0, converter, full, &startup_space()).is_none());
        assert_eq!(kinds(&sections.items()[0]), social);
        assert_eq!(kinds(&sections.items()[full]), target);
        assert!(social.contains(&PaneKind::Converter));
    }

    #[test]
    fn moving_the_focused_pane_focuses_its_sibling() {
        let mut sections = Sections::defaults();
        // Contents is Assets | (Post Draft / Calendar), Assets focused.
        let assets = sections.items()[2].panes.focused();
        assert!(sections.move_pane(2, assets, 0, &Space::even(AREA)).is_some());
        let contents = &sections.items()[2].panes;
        assert_eq!(contents.focused_kind(), PaneKind::PostEditor);
        assert!(contents.leaf_ids().contains(&contents.focused()));
    }

    /// A tiny deterministic generator, so a failing walk repeats exactly.
    struct Lcg(u64);

    impl Lcg {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % n.max(1)
        }

        fn pick<T: Copy>(&mut self, items: &[T]) -> T {
            items[self.below(items.len())]
        }
    }

    fn random_space(rng: &mut Lcg, tree: &PaneTree) -> Space {
        let mut space = Space {
            area: rng.pick(&[
                crate::ui::initial_pane_area(false),
                (600.0, 400.0),
                (2400.0, 1600.0),
            ]),
            gap: rng.pick(&[0.0, 8.0]),
            ..Space::default()
        };
        for split in tree.split_ids() {
            space.ratios.insert(split, rng.pick(&[0.2, 0.5, 0.8]));
        }
        space
    }

    /// Checks what the shell relies on. `seen` holds every node id each
    /// section has ever had, `last` the ids of the previous step.
    fn check(
        sections: &Sections,
        seen: &mut HashMap<u32, HashSet<u32>>,
        last: &mut HashMap<u32, HashSet<u32>>,
    ) {
        assert!((1..=MAX_SECTIONS).contains(&sections.len()));
        assert!(sections.active_index() < sections.len());
        let ids: HashSet<u32> = sections.items().iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), sections.len(), "section ids are unique");

        for section in sections.items() {
            let tree = &section.panes;
            let (leaves, splits) = (tree.leaf_ids(), tree.split_ids());
            assert!(leaves.contains(&tree.focused()), "focus is on a pane");
            assert_eq!(splits.len() + 1, leaves.len());
            assert!(leaves.len() <= MAX_PANES);
            let blanks: Vec<u32> = leaves
                .iter()
                .copied()
                .filter(|id| tree.kind_of(*id) == Some(PaneKind::Welcome))
                .collect();
            assert!(blanks.len() <= 1, "at most one empty tab per section");
            assert_eq!(tree.blank(), blanks.first().copied());
            let now: HashSet<u32> = leaves.iter().chain(&splits).copied().collect();
            assert_eq!(now.len(), leaves.len() + splits.len(), "node ids are unique");

            let ever = seen.entry(section.id).or_default();
            let before = last.entry(section.id).or_default();
            for id in now.difference(before) {
                assert!(!ever.contains(id), "id {id} was reused");
            }
            ever.extend(&now);
            *before = now;
        }
    }

    #[test]
    fn random_operations_keep_every_invariant() {
        let mut rng = Lcg(0x5EED);
        let mut sections = Sections::defaults();
        let (mut seen, mut last) = (HashMap::new(), HashMap::new());
        check(&sections, &mut seen, &mut last);

        for _ in 0..5000 {
            match rng.below(12) {
                0 | 1 => {
                    let kind = rng.pick(&PaneKind::OPENABLE);
                    let space = random_space(&mut rng, &sections.active().panes);
                    sections.active_mut().panes.open_in(kind, &space);
                }
                2 => {
                    let panes = &mut sections.active_mut().panes;
                    let focused = panes.focused();
                    assert!(panes.close(focused));
                }
                3 => {
                    let leaves = sections.active().panes.leaf_ids();
                    let (a, b) = (rng.pick(&leaves), rng.pick(&leaves));
                    let panes = &mut sections.active_mut().panes;
                    assert_eq!(panes.swap(a, b), a != b);
                    if a != b {
                        assert_eq!(panes.focused(), b);
                    }
                }
                4 | 5 => {
                    let (from, to) = (rng.below(sections.len()), rng.below(sections.len()));
                    let pane = rng.pick(&sections.items()[from].panes.leaf_ids());
                    let space = random_space(&mut rng, &sections.items()[to].panes);
                    let expected = from != to
                        && sections.items()[from].panes.kind_of(pane) != Some(PaneKind::Welcome)
                        && sections.can_receive(to);
                    let roots: Vec<Node> =
                        sections.items().iter().map(|s| s.panes.root().clone()).collect();
                    let (total, active) = (views(&sections), sections.active_index());

                    let moved = sections.move_pane(from, pane, to, &space);
                    assert_eq!(moved.is_some(), expected);
                    if let Some(moved) = moved {
                        // The id it returns is the view's pane in the target.
                        assert!(sections.items()[to].panes.leaf_ids().contains(&moved));
                    }
                    assert_eq!(views(&sections), total, "a move never loses a view");
                    assert_eq!(sections.active_index(), active);
                    if !expected {
                        let after: Vec<Node> =
                            sections.items().iter().map(|s| s.panes.root().clone()).collect();
                        assert_eq!(after, roots, "a refused move changes nothing");
                    }
                }
                6 => {
                    sections.add();
                }
                7 => {
                    let (index, removable) = (rng.below(sections.len()), sections.len() > 1);
                    assert_eq!(sections.remove(index), removable);
                }
                8 => match rng.below(4) {
                    0 => assert!(sections.switch_to(rng.below(sections.len()))),
                    1 => sections.next(),
                    2 => sections.previous(),
                    _ => {
                        let pick = |rng: &mut Lcg| sections.items()[rng.below(sections.len())].id;
                        let (id, target) = (pick(&mut rng), pick(&mut rng));
                        let active = sections.active().id;
                        assert_eq!(sections.move_section(id, target), id != target);
                        assert_eq!(sections.active().id, active);
                    }
                },
                9 => {
                    let id = rng.pick(&sections.active().panes.leaf_ids());
                    assert!(sections.active_mut().panes.focus(id));
                }
                10 => {
                    let space = random_space(&mut rng, &sections.active().panes);
                    let panes = &mut sections.active_mut().panes;
                    let (root, focused, had) = (panes.root().clone(), panes.focused(), panes.blank());
                    let count = panes.leaf_count();
                    match panes.new_tab(&space) {
                        Some(blank) => {
                            assert_eq!(panes.focused(), blank);
                            assert_eq!(panes.blank(), Some(blank));
                            match had {
                                Some(old) => {
                                    assert_eq!(blank, old, "the empty tab there is comes back");
                                    assert_eq!(panes.root(), &root);
                                }
                                None => assert_eq!(panes.leaf_count(), count + 1),
                            }
                        }
                        None => {
                            assert_eq!(had, None);
                            assert_eq!(panes.root(), &root, "a refused new tab changes nothing");
                            assert_eq!(panes.focused(), focused);
                        }
                    }
                }
                _ => {
                    let pane = rng.pick(&sections.active().panes.leaf_ids());
                    let kind = rng.pick(&PaneKind::OPENABLE);
                    let panes = &mut sections.active_mut().panes;
                    let expected = panes.kind_of(pane) == Some(PaneKind::Welcome);
                    let (count, focused) = (panes.leaf_count(), panes.focused());
                    assert_eq!(panes.show_in(pane, kind), expected);
                    assert_eq!(panes.leaf_count(), count);
                    if expected {
                        assert_eq!(panes.kind_of(pane), Some(kind));
                        assert_eq!(panes.focused(), pane);
                    } else {
                        assert_eq!(panes.focused(), focused);
                    }
                }
            }
            check(&sections, &mut seen, &mut last);
        }
    }
}
