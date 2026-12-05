//! Putting a view where the user says: in a new pane on one side of a pane
//! (splitting it in half), in a pane's place, or moving a pane beside
//! another. The rail's menu, a view dragged from the rail and a tab dragged
//! onto the side of a pane come here; `crate::open_where` decides which.
//!
//! A new pane is never made under the minimum size (`MIN_PANE_WIDTH` by
//! `MIN_PANE_HEIGHT`, the gap taken off) nor past the section's limit of
//! panes, and nothing here closes a view except `replace_view`, which the
//! user chose. A moved pane keeps its id, so its view, its tabs and its
//! pages go with it.

use super::{MAX_PANES, MIN_PANE_HEIGHT, MIN_PANE_WIDTH, Node, PaneKind, PaneTree, Settle, Space, SplitAxis};

/// A side of a pane, where a new pane goes beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    #[cfg(test)]
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

    /// How the pane splits for a new one on this side.
    pub fn axis(self) -> SplitAxis {
        match self {
            Side::Left | Side::Right => SplitAxis::Horizontal,
            Side::Top | Side::Bottom => SplitAxis::Vertical,
        }
    }

    /// Whether the new pane is the split's first child (left or above).
    fn first(self) -> bool {
        matches!(self, Side::Left | Side::Top)
    }
}

/// Why a pane was not made or moved there. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// The section holds as many panes as it keeps: its limit, this many
    /// (or more, from a layout saved before the limit was lowered).
    Full(usize),
    /// Halved that way, a pane would be under the minimum size; or no pane
    /// has room for another.
    TooSmall,
    /// A pane beside itself, or a pane that is not there.
    Nowhere,
}

/// Whether both halves of `slot` split along `axis` keep the minimum size
/// once the gap around each card is taken off. NaN does not fit.
fn halves_fit(slot: (f32, f32), axis: SplitAxis, gap: f32) -> bool {
    match axis {
        SplitAxis::Horizontal => slot.0 / 2.0 - gap >= MIN_PANE_WIDTH,
        SplitAxis::Vertical => slot.1 / 2.0 - gap >= MIN_PANE_HEIGHT,
    }
}

/// Splits the leaf `target` of `node` along `axis` with `new_leaf` as the
/// first child when `first`, else the second. False when there is no such
/// leaf.
fn insert_at(node: &mut Node, target: u32, axis: SplitAxis, split_id: u32, new_leaf: Node, first: bool) -> bool {
    match node {
        Node::Leaf { id, kind } if *id == target => {
            let old = Node::Leaf { id: *id, kind: *kind };
            let (a, b) = if first { (new_leaf, old) } else { (old, new_leaf) };
            *node = Node::Split {
                id: split_id,
                axis,
                first: Box::new(a),
                second: Box::new(b),
            };
            true
        }
        Node::Leaf { .. } => false,
        Node::Split { first: a, second: b, .. } => {
            if a.kind_of(target).is_some() {
                insert_at(a, target, axis, split_id, new_leaf, first)
            } else {
                insert_at(b, target, axis, split_id, new_leaf, first)
            }
        }
    }
}

impl PaneTree {
    /// The slot (card and gap) of `pane` when `root` fills `space`.
    fn slot_in(root: &Node, pane: u32, space: &Space) -> Option<(f32, f32)> {
        let mut slots = Vec::new();
        root.collect_slots(space.area, space, &mut slots);
        slots.into_iter().find(|(id, _)| *id == pane).map(|(_, slot)| slot)
    }

    /// Whether the section is at `limit` panes or past it (the limit is
    /// never more than `MAX_PANES`); the limit when it is.
    fn at_limit(&self, limit: usize) -> Option<usize> {
        let limit = limit.min(MAX_PANES);
        (self.leaf_count() >= limit).then_some(limit)
    }

    /// Whether a new pane may go on `side` of `target`: the section has
    /// fewer than `limit` panes, and both halves of `target` keep the
    /// minimum size.
    pub fn room_beside(&self, target: u32, side: Side, space: &Space, limit: usize) -> Result<(), Blocked> {
        let slot = Self::slot_in(&self.root, target, space).ok_or(Blocked::Nowhere)?;
        if let Some(limit) = self.at_limit(limit) {
            return Err(Blocked::Full(limit));
        }
        if !halves_fit(slot, side.axis(), space.gap) {
            return Err(Blocked::TooSmall);
        }
        Ok(())
    }

    /// Opens `kind` in a new pane on `side` of `target`, which splits in
    /// half, and focuses it. Refused as `room_beside` says, changing
    /// nothing.
    pub fn insert_beside(
        &mut self,
        target: u32,
        side: Side,
        kind: PaneKind,
        space: &Space,
        limit: usize,
    ) -> Result<u32, Blocked> {
        self.room_beside(target, side, space, limit)?;
        let split_id = self.fresh_id();
        let leaf_id = self.fresh_id();
        let leaf = Node::Leaf { id: leaf_id, kind };
        insert_at(&mut self.root, target, side.axis(), split_id, leaf, side.first());
        self.focused = leaf_id;
        // Laid out by hand, as a split the app picks: nothing closed since.
        self.settle = Settle::Idle;
        Ok(leaf_id)
    }

    /// Whether `pane` may move to `side` of `target`: two panes, and once
    /// `pane` is gone, both halves of `target` keep the minimum size. The
    /// count stays the same, so the limit does not apply.
    pub fn room_to_move(&self, pane: u32, target: u32, side: Side, space: &Space) -> Result<(), Blocked> {
        if pane == target || self.kind_of(pane).is_none() {
            return Err(Blocked::Nowhere);
        }
        let rest = self.root.clone().remove(pane).ok_or(Blocked::Nowhere)?;
        let slot = Self::slot_in(&rest, target, space).ok_or(Blocked::Nowhere)?;
        if !halves_fit(slot, side.axis(), space.gap) {
            return Err(Blocked::TooSmall);
        }
        Ok(())
    }

    /// Moves `pane` to `side` of `target`, which splits in half, and
    /// focuses it. The pane keeps its id, and with it its view. Refused as
    /// `room_to_move` says, changing nothing.
    pub fn move_beside(&mut self, pane: u32, target: u32, side: Side, space: &Space) -> Result<(), Blocked> {
        self.room_to_move(pane, target, side, space)?;
        let kind = self.kind_of(pane).ok_or(Blocked::Nowhere)?;
        let rest = self.root.clone().remove(pane).ok_or(Blocked::Nowhere)?;
        self.root = rest;
        let split_id = self.fresh_id();
        let leaf = Node::Leaf { id: pane, kind };
        insert_at(&mut self.root, target, side.axis(), split_id, leaf, side.first());
        self.focused = pane;
        self.settle = Settle::Idle;
        Ok(())
    }

    /// Shows `kind` in `pane` in place of its view, and focuses it. False,
    /// changing nothing, for a missing pane or the empty tab as the view.
    pub fn replace_view(&mut self, pane: u32, kind: PaneKind) -> bool {
        if kind == PaneKind::Welcome || self.kind_of(pane).is_none() {
            return false;
        }
        self.root.set_kind(pane, kind);
        self.focused = pane;
        true
    }

    /// Whether `open_new` would open `kind`: an empty tab takes it, or the
    /// section is under `limit` and a pane can split for it.
    pub fn room_for_new(&self, kind: PaneKind, space: &Space, limit: usize) -> Result<(), Blocked> {
        if self.blank().is_some() {
            return Ok(());
        }
        if let Some(limit) = self.at_limit(limit) {
            return Err(Blocked::Full(limit));
        }
        self.plan(kind, space).map(|_| ()).ok_or(Blocked::TooSmall)
    }

    /// Opens `kind` in a pane of its own and focuses it, never in place of
    /// another view: the empty tab if there is one, else a split `plan`
    /// picks (side by side first). Past `limit` panes, or when no pane can
    /// split, refused, changing nothing. (`open_in` instead shows the view
    /// in the focused pane then; the shell no longer opens views that way.)
    pub fn open_new(&mut self, kind: PaneKind, space: &Space, limit: usize) -> Result<u32, Blocked> {
        if let Some(blank) = self.fill_blank(kind) {
            return Ok(blank);
        }
        self.room_for_new(kind, space, limit)?;
        let (target, axis) = self.plan(kind, space).ok_or(Blocked::TooSmall)?;
        Ok(self.split(target, axis, kind))
    }

    /// `new_tab`, within `limit` panes: the empty tab there is, else a new
    /// one when the section has fewer than `limit` panes and a pane can
    /// split. Refused, changing nothing, otherwise.
    pub fn new_tab_within(&mut self, space: &Space, limit: usize) -> Result<u32, Blocked> {
        if self.blank().is_none() {
            if let Some(limit) = self.at_limit(limit) {
                return Err(Blocked::Full(limit));
            }
        }
        self.new_tab(space).ok_or(Blocked::TooSmall)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::GAP;

    const WIDE: (f32, f32) = (1600.0, 900.0);
    const HUGE: (f32, f32) = (16000.0, 12000.0);

    fn space(area: (f32, f32)) -> Space {
        Space {
            gap: GAP,
            ..Space::even(area)
        }
    }

    fn kinds(tree: &PaneTree) -> Vec<PaneKind> {
        tree.leaf_ids().into_iter().filter_map(|id| tree.kind_of(id)).collect()
    }

    fn axes(node: &Node, out: &mut Vec<SplitAxis>) {
        if let Node::Split { axis, first, second, .. } = node {
            out.push(*axis);
            axes(first, out);
            axes(second, out);
        }
    }

    /// Notes alone in `area`.
    fn notes_alone(area: (f32, f32)) -> (PaneTree, u32) {
        let mut tree = PaneTree::new();
        let notes = tree.open_in(PaneKind::Notes, &space(area));
        (tree, notes)
    }

    #[test]
    fn a_view_goes_on_each_side_it_is_put() {
        for (side, order, axis) in [
            (Side::Left, [PaneKind::Calendar, PaneKind::Notes], SplitAxis::Horizontal),
            (Side::Right, [PaneKind::Notes, PaneKind::Calendar], SplitAxis::Horizontal),
            (Side::Top, [PaneKind::Calendar, PaneKind::Notes], SplitAxis::Vertical),
            (Side::Bottom, [PaneKind::Notes, PaneKind::Calendar], SplitAxis::Vertical),
        ] {
            let (mut tree, notes) = notes_alone(WIDE);
            let new = tree.insert_beside(notes, side, PaneKind::Calendar, &space(WIDE), 6).unwrap();
            assert_eq!(kinds(&tree), order, "{side:?}");
            assert_eq!(tree.focused(), new, "{side:?}");
            let mut found = Vec::new();
            axes(tree.root(), &mut found);
            assert_eq!(found, [axis], "{side:?}");
        }
    }

    #[test]
    fn no_new_pane_under_the_minimum_size() {
        // 700 wide halves to 350, minus the gap 342: fits beside. 500 tall
        // halves to 250, minus the gap 242: fits stacked.
        let (tree, notes) = notes_alone((700.0, 500.0));
        let room = space((700.0, 500.0));
        assert_eq!(tree.room_beside(notes, Side::Right, &room, 6), Ok(()));
        assert_eq!(tree.room_beside(notes, Side::Bottom, &room, 6), Ok(()));
        // 640 wide: 320 minus the gap is under 320. 440 tall: 220 minus the
        // gap is under 220.
        let (mut tree, notes) = notes_alone((640.0, 440.0));
        let small = space((640.0, 440.0));
        for side in Side::ALL {
            assert_eq!(tree.room_beside(notes, side, &small, 6), Err(Blocked::TooSmall), "{side:?}");
            let before = tree.root().clone();
            assert_eq!(tree.insert_beside(notes, side, PaneKind::Clips, &small, 6), Err(Blocked::TooSmall));
            assert_eq!(tree.root(), &before);
            assert_eq!(tree.focused(), notes);
        }
        // Too narrow but tall enough: only above and below.
        let (tree, notes) = notes_alone((600.0, 900.0));
        let tall = space((600.0, 900.0));
        assert_eq!(tree.room_beside(notes, Side::Left, &tall, 6), Err(Blocked::TooSmall));
        assert_eq!(tree.room_beside(notes, Side::Top, &tall, 6), Ok(()));
    }

    #[test]
    fn the_limit_stops_a_new_pane_but_not_a_move_or_the_empty_tab() {
        let room = space(HUGE);
        let mut tree = PaneTree::new();
        for kind in &PaneKind::OPENABLE[..4] {
            tree.open_in(*kind, &room);
        }
        let first = tree.leaf_ids()[0];
        let last = *tree.leaf_ids().last().unwrap();
        assert_eq!(tree.room_beside(first, Side::Right, &room, 4), Err(Blocked::Full(4)));
        assert_eq!(tree.room_for_new(PaneKind::Clips, &room, 4), Err(Blocked::Full(4)));
        assert_eq!(tree.open_new(PaneKind::Clips, &room, 4), Err(Blocked::Full(4)));
        assert_eq!(tree.new_tab_within(&room, 4), Err(Blocked::Full(4)));
        assert_eq!(tree.leaf_count(), 4);
        // Raised to five, one more fits.
        assert!(tree.room_beside(first, Side::Right, &room, 5).is_ok());
        // Moving a pane keeps the count: allowed at the limit.
        assert_eq!(tree.move_beside(last, first, Side::Left, &room), Ok(()));
        assert_eq!(tree.leaf_ids()[0], last);
        // Lowered under the count, it names the limit.
        assert_eq!(tree.room_for_new(PaneKind::Clips, &room, 3), Err(Blocked::Full(3)));
        // The hard cap stays whatever the setting says.
        assert_eq!(tree.at_limit(99), None);
        let mut full = PaneTree::new();
        for kind in &PaneKind::OPENABLE[..MAX_PANES] {
            full.open_in(*kind, &room);
        }
        assert_eq!(full.at_limit(99), Some(MAX_PANES));

        // An empty tab there is takes a view, at the limit too.
        let mut tree = PaneTree::new();
        for kind in &PaneKind::OPENABLE[..3] {
            tree.open_in(*kind, &room);
        }
        let blank = tree.new_tab_within(&room, 4).unwrap();
        assert_eq!(tree.leaf_count(), 4);
        assert_eq!(tree.new_tab_within(&room, 4), Ok(blank));
        assert_eq!(tree.open_new(PaneKind::Clips, &room, 4), Ok(blank));
        assert_eq!(tree.kind_of(blank), Some(PaneKind::Clips));
    }

    #[test]
    fn open_new_never_puts_a_view_in_place_of_another() {
        // Two panes of 566x440: no pane can split either way (the old rule
        // showed the view in the focused pane then).
        const AREA: (f32, f32) = (1132.0, 440.0);
        let room = space(AREA);
        let mut tree = PaneTree::new();
        tree.open_in(PaneKind::Notes, &room);
        tree.open_in(PaneKind::Browser, &room);
        assert_eq!(tree.leaf_count(), 2);
        let before = tree.root().clone();
        assert_eq!(tree.room_for_new(PaneKind::Clips, &room, 6), Err(Blocked::TooSmall));
        assert_eq!(tree.open_new(PaneKind::Clips, &room, 6), Err(Blocked::TooSmall));
        assert_eq!(tree.root(), &before);
        // With room it splits as `plan` says, and focuses the new pane.
        let mut tree = PaneTree::new();
        tree.open_in(PaneKind::Notes, &space(WIDE));
        let new = tree.open_new(PaneKind::Clips, &space(WIDE), 6).unwrap();
        assert_eq!(kinds(&tree), [PaneKind::Notes, PaneKind::Clips]);
        assert_eq!(tree.focused(), new);
    }

    #[test]
    fn a_moved_pane_keeps_its_id_and_lands_on_its_side() {
        // Notes | Browser | Calendar side by side (Browser and Calendar in
        // one split).
        let room = space(HUGE);
        let mut tree = PaneTree::new();
        let notes = tree.open_in(PaneKind::Notes, &room);
        let browser = tree.open_in(PaneKind::Browser, &room);
        let calendar = tree.open_in(PaneKind::Calendar, &room);
        assert_eq!(kinds(&tree), [PaneKind::Notes, PaneKind::Browser, PaneKind::Calendar]);
        assert!(tree.focus(notes));

        // Calendar under Notes.
        tree.move_beside(calendar, notes, Side::Bottom, &room).unwrap();
        assert_eq!(tree.leaf_ids(), [notes, calendar, browser]);
        assert_eq!(tree.focused(), calendar);
        assert_eq!(tree.kind_of(calendar), Some(PaneKind::Calendar));
        assert_eq!(tree.leaf_count(), 3);
        // Then left of everything that was Browser's.
        tree.move_beside(calendar, browser, Side::Left, &room).unwrap();
        assert_eq!(tree.leaf_ids(), [notes, calendar, browser]);
        let mut found = Vec::new();
        axes(tree.root(), &mut found);
        assert_eq!(found, [SplitAxis::Horizontal, SplitAxis::Horizontal]);

        // Beside itself, or a pane that is not there: refused.
        let before = tree.root().clone();
        assert_eq!(tree.move_beside(notes, notes, Side::Right, &room), Err(Blocked::Nowhere));
        assert_eq!(tree.move_beside(999, notes, Side::Right, &room), Err(Blocked::Nowhere));
        assert_eq!(tree.move_beside(notes, 999, Side::Right, &room), Err(Blocked::Nowhere));
        assert_eq!(tree.root(), &before);
    }

    #[test]
    fn a_move_counts_the_room_left_once_the_pane_is_gone() {
        // Notes | Browser in 1000x400: each 500 wide, too narrow to halve.
        // Browser moved to the right of Notes takes the whole width first,
        // so the move fits where a new pane would not.
        const AREA: (f32, f32) = (1000.0, 400.0);
        let room = space(AREA);
        let mut tree = PaneTree::new();
        let notes = tree.open_in(PaneKind::Notes, &room);
        let browser = tree.open_in(PaneKind::Browser, &room);
        assert_eq!(tree.room_beside(notes, Side::Right, &room, 6), Err(Blocked::TooSmall));
        assert_eq!(tree.room_to_move(browser, notes, Side::Left, &room), Ok(()));
        tree.move_beside(browser, notes, Side::Left, &room).unwrap();
        assert_eq!(tree.leaf_ids(), [browser, notes]);
        // Stacked, 200 tall halves are too short.
        assert_eq!(tree.room_to_move(browser, notes, Side::Top, &room), Err(Blocked::TooSmall));
    }

    #[test]
    fn replace_view_changes_only_that_pane() {
        let room = space(WIDE);
        let mut tree = PaneTree::new();
        let notes = tree.open_in(PaneKind::Notes, &room);
        let browser = tree.open_in(PaneKind::Browser, &room);
        assert!(tree.replace_view(notes, PaneKind::Calendar));
        assert_eq!(kinds(&tree), [PaneKind::Calendar, PaneKind::Browser]);
        assert_eq!(tree.focused(), notes);
        let before = tree.root().clone();
        assert!(!tree.replace_view(999, PaneKind::Clips));
        assert!(!tree.replace_view(browser, PaneKind::Welcome));
        assert_eq!(tree.root(), &before);
    }
}
