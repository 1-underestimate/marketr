//! The pages of one Browser pane, like a browser's tabs: their order and
//! which one shows. Ids are never reused, so a page keeps its id while
//! others open and close around it. Pure, tested without a window.

/// Most pages one pane holds. A page only loads once it has been shown, but
/// every loaded page keeps its memory.
pub const MAX_TABS: usize = 20;

/// What closing a tab did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// The tab is gone; another one shows if it was the one showing.
    Tab,
    /// It is the only tab: nothing changed, and the pane closes instead.
    Last,
    /// No tab has this id.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabSet {
    order: Vec<usize>,
    active: usize,
    next: usize,
}

impl Default for TabSet {
    fn default() -> Self {
        Self::new()
    }
}

impl TabSet {
    /// One tab, showing.
    pub fn new() -> Self {
        Self {
            order: vec![0],
            active: 0,
            next: 1,
        }
    }

    /// The tab ids, left to right.
    pub fn ids(&self) -> &[usize] {
        &self.order
    }

    /// The tab that shows.
    pub fn active(&self) -> usize {
        self.active
    }

    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn contains(&self, id: usize) -> bool {
        self.order.contains(&id)
    }

    /// Opens a tab right of the showing one and shows it, as a browser does
    /// for a link opened in a new tab. `None`, changing nothing, at
    /// `MAX_TABS`.
    pub fn add(&mut self) -> Option<usize> {
        if self.order.len() >= MAX_TABS {
            return None;
        }
        let id = self.next;
        self.next += 1;
        let place = self
            .order
            .iter()
            .position(|tab| *tab == self.active)
            .map_or(self.order.len(), |index| index + 1);
        self.order.insert(place, id);
        self.active = id;
        Some(id)
    }

    /// Shows tab `id`. False, changing nothing, for an unknown id.
    pub fn activate(&mut self, id: usize) -> bool {
        let known = self.contains(id);
        if known {
            self.active = id;
        }
        known
    }

    /// Shows the tab right (or left) of the showing one, going round at the
    /// ends. False, changing nothing, with a single tab.
    pub fn step(&mut self, forward: bool) -> bool {
        let count = self.order.len();
        let Some(index) = self.order.iter().position(|tab| *tab == self.active) else {
            return false;
        };
        if count < 2 {
            return false;
        }
        let next = if forward { (index + 1) % count } else { (index + count - 1) % count };
        self.active = self.order[next];
        true
    }

    /// Moves tab `id` to where tab `target` is (a tab dropped on another);
    /// the ones between shift over. Which tab shows does not change. False,
    /// changing nothing, for an unknown id or onto itself.
    pub fn move_to(&mut self, id: usize, target: usize) -> bool {
        let place = |tab: usize| self.order.iter().position(|other| *other == tab);
        let (Some(from), Some(to)) = (place(id), place(target)) else {
            return false;
        };
        if from == to {
            return false;
        }
        let tab = self.order.remove(from);
        self.order.insert(to, tab);
        true
    }

    /// Closes tab `id`. When it was showing, the tab that takes its place
    /// shows (the one to its right, or the new last one).
    pub fn close(&mut self, id: usize) -> Closed {
        let Some(index) = self.order.iter().position(|tab| *tab == id) else {
            return Closed::Unknown;
        };
        if self.order.len() == 1 {
            return Closed::Last;
        }
        self.order.remove(index);
        if self.active == id {
            self.active = self.order[index.min(self.order.len() - 1)];
        }
        Closed::Tab
    }
}

/// What changed between two frames of a strip's tabs, by id: the tabs that
/// are new, and the ones that are gone, each with the place it had.
pub fn changes(before: &[usize], after: &[usize]) -> (Vec<usize>, Vec<(usize, usize)>) {
    let entered = after.iter().copied().filter(|id| !before.contains(id)).collect();
    let gone = before
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, id)| !after.contains(id))
        .collect();
    (entered, gone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_name_new_tabs_and_gone_ones_with_their_places() {
        assert_eq!(changes(&[1, 2, 3], &[1, 2, 3]), (vec![], vec![]));
        // A reorder is neither.
        assert_eq!(changes(&[1, 2, 3], &[3, 1, 2]), (vec![], vec![]));
        assert_eq!(changes(&[1, 2], &[1, 2, 5]), (vec![5], vec![]));
        assert_eq!(changes(&[1, 2, 3], &[1, 3]), (vec![], vec![(1, 2)]));
        // One closed and one opened in the same frame.
        assert_eq!(changes(&[4, 7], &[7, 9]), (vec![9], vec![(0, 4)]));
        assert_eq!(changes(&[], &[1]), (vec![1], vec![]));
        assert_eq!(changes(&[1], &[]), (vec![], vec![(0, 1)]));
    }

    #[test]
    fn a_new_set_has_one_tab_showing() {
        let tabs = TabSet::new();
        assert_eq!(tabs.ids(), [0]);
        assert_eq!(tabs.active(), 0);
        assert_eq!(tabs.len(), 1);
    }

    #[test]
    fn a_new_tab_opens_right_of_the_showing_one_and_shows() {
        let mut tabs = TabSet::new();
        assert_eq!(tabs.add(), Some(1));
        assert_eq!(tabs.add(), Some(2));
        assert_eq!(tabs.ids(), [0, 1, 2]);
        assert_eq!(tabs.active(), 2);

        // From the first tab, the new one lands beside it, not at the end.
        assert!(tabs.activate(0));
        assert_eq!(tabs.add(), Some(3));
        assert_eq!(tabs.ids(), [0, 3, 1, 2]);
        assert_eq!(tabs.active(), 3);
        assert!(!tabs.activate(9));
        assert_eq!(tabs.active(), 3);
    }

    #[test]
    fn a_tab_dropped_on_another_takes_its_place() {
        let mut tabs = TabSet::new();
        tabs.add();
        tabs.add();
        tabs.add();
        // [0, 1, 2, 3], 3 showing.
        assert!(tabs.move_to(0, 2));
        assert_eq!(tabs.ids(), [1, 2, 0, 3]);
        assert!(tabs.move_to(3, 1));
        assert_eq!(tabs.ids(), [3, 1, 2, 0]);
        assert_eq!(tabs.active(), 3);
        assert!(!tabs.move_to(2, 2));
        assert!(!tabs.move_to(2, 9));
        assert!(!tabs.move_to(9, 2));
        assert_eq!(tabs.ids(), [3, 1, 2, 0]);
    }

    #[test]
    fn stepping_goes_round_the_tabs() {
        let mut tabs = TabSet::new();
        assert!(!tabs.step(true));
        tabs.add();
        tabs.add();
        // [0, 1, 2], 2 showing.
        assert!(tabs.step(true));
        assert_eq!(tabs.active(), 0);
        assert!(tabs.step(false));
        assert_eq!(tabs.active(), 2);
        assert!(tabs.step(false));
        assert_eq!(tabs.active(), 1);
        assert_eq!(tabs.ids(), [0, 1, 2]);
    }

    #[test]
    fn closing_the_showing_tab_shows_its_neighbour() {
        let mut tabs = TabSet::new();
        tabs.add();
        tabs.add();
        // [0, 1, 2], 2 showing: closing it shows the new last one.
        assert_eq!(tabs.close(2), Closed::Tab);
        assert_eq!((tabs.ids(), tabs.active()), (&[0, 1][..], 1));

        // Closing the first while it shows: the one that takes its place.
        tabs.activate(0);
        assert_eq!(tabs.close(0), Closed::Tab);
        assert_eq!((tabs.ids(), tabs.active()), (&[1][..], 1));
    }

    #[test]
    fn closing_another_tab_keeps_the_showing_one() {
        let mut tabs = TabSet::new();
        tabs.add();
        tabs.add();
        tabs.activate(1);
        assert_eq!(tabs.close(0), Closed::Tab);
        assert_eq!((tabs.ids(), tabs.active()), (&[1, 2][..], 1));
        assert_eq!(tabs.close(7), Closed::Unknown);
    }

    #[test]
    fn the_last_tab_does_not_close_and_ids_are_never_reused() {
        let mut tabs = TabSet::new();
        assert_eq!(tabs.close(0), Closed::Last);
        assert_eq!(tabs.ids(), [0]);

        tabs.add();
        tabs.close(1);
        // 1 is not handed out again.
        assert_eq!(tabs.add(), Some(2));
    }

    #[test]
    fn a_set_holds_at_most_the_maximum() {
        let mut tabs = TabSet::new();
        while tabs.add().is_some() {}
        assert_eq!(tabs.len(), MAX_TABS);
        let showing = tabs.active();
        assert_eq!(tabs.add(), None);
        assert_eq!(tabs.active(), showing);
    }
}
