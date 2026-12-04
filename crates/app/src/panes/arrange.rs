//! Laying out a section's panes by hand: Columns, Rows and Grid put every
//! pane in a new place in reading order with equal shares, Turn Split turns
//! the split that holds the focused pane, and Even Out gives every split
//! equal shares again.
//!
//! Only the tree's shape and the splits' shares change. Every pane keeps
//! its id, so its view, its tabs, its page and the focus go with it. A
//! choice by hand may go below the sizes the app keeps by itself
//! (`PaneKind::comfortable_width`, `MIN_PANE_HEIGHT`), down to
//! `ui::ARRANGE_MIN_WIDTH` by `ui::ARRANGE_MIN_HEIGHT` per card; past that
//! it is refused, changing nothing, with a sentence for the status bar.

use super::{Node, PaneTree, Settle, Space, SplitAxis};
use crate::ui::{ARRANGE_MIN_HEIGHT, ARRANGE_MIN_WIDTH};

/// A layout of every pane of a section, picked by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Arrangement {
    /// Every pane side by side, equal widths.
    Columns,
    /// Every pane stacked, equal heights.
    Rows,
    /// Rows of side by side panes, about as many rows as columns, columns
    /// first (see `rows`).
    Grid,
}

impl Arrangement {
    pub const ALL: [Arrangement; 3] = [Arrangement::Columns, Arrangement::Rows, Arrangement::Grid];

    /// Stable name, for command ids. Never change one.
    pub fn id(self) -> &'static str {
        match self {
            Arrangement::Columns => "columns",
            Arrangement::Rows => "rows",
            Arrangement::Grid => "grid",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Arrangement::Columns => "Columns",
            Arrangement::Rows => "Rows",
            Arrangement::Grid => "Grid",
        }
    }

    /// How many panes each row holds, top to bottom, for `panes` panes.
    ///
    /// A grid has as many columns as the smallest square that holds every
    /// pane, and as few rows as those columns need; the panes are shared
    /// out so rows differ by one at most, the fuller rows on top. So three
    /// panes are two above one, four are two by two, five are three above
    /// two, seven are three, two and two, and eight three, three and two.
    /// There are never more rows than columns.
    pub fn rows(self, panes: usize) -> Vec<usize> {
        let panes = panes.max(1);
        match self {
            Arrangement::Columns => vec![panes],
            Arrangement::Rows => vec![1; panes],
            Arrangement::Grid => {
                let columns = (1..=panes).find(|columns| columns * columns >= panes).unwrap_or(panes);
                let rows = panes.div_ceil(columns);
                let (each, fuller) = (panes / rows, panes % rows);
                (0..rows).map(|row| each + usize::from(row < fuller)).collect()
            }
        }
    }
}

/// Why a change by hand was refused. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The section has one pane: there is nothing to lay out.
    Alone,
    /// This arrangement of this many panes would leave a card under the
    /// floor: too narrow, or else too short.
    Arrangement {
        arrangement: Arrangement,
        panes: usize,
        too_narrow: bool,
    },
    /// Turned, the split would leave a card under the floor.
    Turn { too_narrow: bool },
}

impl Refusal {
    /// What the status bar says: what is in the way, then the way out.
    /// Whole sentences, so they can be put in another language whole.
    pub fn sentence(self) -> String {
        match self {
            Refusal::Alone => "This section has one pane. Open another view first.".to_string(),
            Refusal::Arrangement {
                arrangement,
                panes,
                too_narrow,
            } => {
                let count = count_word(panes);
                match (arrangement, too_narrow) {
                    (Arrangement::Columns, true) => {
                        format!("{count} columns need a wider window. Widen it or close a pane.")
                    }
                    (Arrangement::Columns, false) => {
                        format!("{count} columns need a taller window. Make it taller.")
                    }
                    (Arrangement::Rows, true) => format!("{count} rows need a wider window. Widen it."),
                    (Arrangement::Rows, false) => {
                        format!("{count} rows need a taller window. Make it taller or close a pane.")
                    }
                    (Arrangement::Grid, true) => {
                        "This grid needs a wider window. Widen it or close a pane.".to_string()
                    }
                    (Arrangement::Grid, false) => {
                        "This grid needs a taller window. Make it taller or close a pane.".to_string()
                    }
                }
            }
            Refusal::Turn { too_narrow: true } => {
                "Turned, these panes would be too narrow. Widen the window or close a pane.".to_string()
            }
            Refusal::Turn { too_narrow: false } => {
                "Turned, these panes would be too short. Make the window taller or close a pane."
                    .to_string()
            }
        }
    }
}

/// A count at the start of a sentence: a word up to the most panes there
/// can be, digits past it.
fn count_word(count: usize) -> String {
    const WORDS: [&str; 9] = [
        "No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight",
    ];
    WORDS
        .get(count)
        .map_or_else(|| count.to_string(), |word| word.to_string())
}

/// Whether a card of this slot (the gap around it taken off) keeps the
/// floor; `Some(true)` when it is too narrow, `Some(false)` too short.
fn under_floor((width, height): (f32, f32), gap: f32) -> Option<bool> {
    // Written so that NaN counts as under.
    if !(width - gap >= ARRANGE_MIN_WIDTH) {
        Some(true)
    } else if !(height - gap >= ARRANGE_MIN_HEIGHT) {
        Some(false)
    } else {
        None
    }
}

/// A tree's shape with its ids and shares left out, and splits along one
/// axis inside each other taken as one row (or column) of parts: four
/// columns are four columns however their splits nest.
#[derive(Clone, Debug, PartialEq)]
enum Shape {
    Pane,
    Line(SplitAxis, Vec<Shape>),
}

impl Shape {
    fn of(node: &Node) -> Shape {
        match node {
            Node::Leaf { .. } => Shape::Pane,
            Node::Split {
                axis, first, second, ..
            } => {
                let mut parts = Vec::new();
                for child in [first, second] {
                    match Shape::of(child) {
                        Shape::Line(inner, more) if inner == *axis => parts.extend(more),
                        other => parts.push(other),
                    }
                }
                Shape::Line(*axis, parts)
            }
        }
    }

    /// The shape of rows holding these many panes each, top to bottom.
    fn rows(rows: &[usize]) -> Shape {
        let row = |panes: usize| match panes {
            1 => Shape::Pane,
            panes => Shape::Line(SplitAxis::Horizontal, vec![Shape::Pane; panes]),
        };
        match rows {
            [only] => row(*only),
            rows => Shape::Line(SplitAxis::Vertical, rows.iter().map(|panes| row(*panes)).collect()),
        }
    }

    /// The same rows built column by column (columns side by side, each
    /// with a pane per row), which looks the same: only when every row
    /// holds as many panes, and there are two rows of two or more.
    fn columns_of(rows: &[usize]) -> Option<Shape> {
        let (&across, rest) = rows.split_first()?;
        if rest.is_empty() || across < 2 || rest.iter().any(|row| *row != across) {
            return None;
        }
        let column = Shape::Line(SplitAxis::Vertical, vec![Shape::Pane; rows.len()]);
        Some(Shape::Line(SplitAxis::Horizontal, vec![column; across]))
    }
}

/// The parts of `node` in one line along `along`: splits along it inside
/// each other count as one line, as in `Shape::of`.
fn parts<'a>(node: &'a Node, along: SplitAxis, out: &mut Vec<&'a Node>) {
    match node {
        Node::Split {
            axis, first, second, ..
        } if *axis == along => {
            parts(first, along, out);
            parts(second, along, out);
        }
        other => out.push(other),
    }
}

/// The panes in the order a grid takes them, row by row. That is reading
/// order (`leaves`), except for columns of single panes stacked (what
/// views opened one after another on a narrow window end as, see
/// `PaneTree::plan`): those are read across, the top pane of each column,
/// then the second of each, and so on. So two columns of two keep every
/// pane where it is when they become a grid (added when the lane was
/// merged, 2026-12-04: they used to swap two panes).
fn grid_order(root: &Node) -> Vec<Node> {
    let mut columns = Vec::new();
    parts(root, SplitAxis::Horizontal, &mut columns);
    let mut stacks = Vec::with_capacity(columns.len());
    for column in columns {
        let mut cells = Vec::new();
        parts(column, SplitAxis::Vertical, &mut cells);
        if cells.iter().any(|cell| !matches!(cell, Node::Leaf { .. })) {
            let mut panes = Vec::new();
            leaves(root, &mut panes);
            return panes;
        }
        stacks.push(cells);
    }
    let deepest = stacks.iter().map(Vec::len).max().unwrap_or(0);
    (0..deepest)
        .flat_map(|row| stacks.iter().filter_map(move |cells| cells.get(row).map(|cell| (*cell).clone())))
        .collect()
}

/// The leaves of `node`, in reading order.
fn leaves(node: &Node, out: &mut Vec<Node>) {
    match node {
        Node::Leaf { .. } => out.push(node.clone()),
        Node::Split { first, second, .. } => {
            leaves(first, out);
            leaves(second, out);
        }
    }
}

/// How many panes sit in a line along `axis` in `node` at most: side by
/// side for `Horizontal`, stacked for `Vertical`.
fn span(node: &Node, along: SplitAxis) -> usize {
    match node {
        Node::Leaf { .. } => 1,
        Node::Split {
            axis, first, second, ..
        } if *axis == along => span(first, along) + span(second, along),
        Node::Split { first, second, .. } => span(first, along).max(span(second, along)),
    }
}

/// Every split's even share, by split id: each pane in a line gets the
/// same length, whatever the splits inside are.
fn even_shares(node: &Node, out: &mut Vec<(u32, f32)>) {
    if let Node::Split {
        id,
        axis,
        first,
        second,
    } = node
    {
        let (a, b) = (span(first, *axis), span(second, *axis));
        out.push((*id, a as f32 / (a + b) as f32));
        even_shares(first, out);
        even_shares(second, out);
    }
}

/// The split whose child is the leaf `target`, with the slot that split
/// fills when `node` fills `size`.
fn holder(node: &Node, target: u32, size: (f32, f32), space: &Space) -> Option<(u32, (f32, f32))> {
    let Node::Split {
        id,
        axis,
        first,
        second,
    } = node
    else {
        return None;
    };
    let is_target = |child: &Node| matches!(child, Node::Leaf { id, .. } if *id == target);
    if is_target(first) || is_target(second) {
        return Some((*id, size));
    }
    let share = space.share(*id);
    let (width, height) = size;
    let (a, b) = match axis {
        SplitAxis::Horizontal => ((width * share, height), (width * (1.0 - share), height)),
        SplitAxis::Vertical => ((width, height * share), (width, height * (1.0 - share))),
    };
    holder(first, target, a, space).or_else(|| holder(second, target, b, space))
}

/// The split `split` inside `node`, to change it in place.
fn split_mut(node: &mut Node, split: u32) -> Option<&mut Node> {
    match node {
        Node::Leaf { .. } => None,
        Node::Split { id, .. } if *id == split => Some(node),
        Node::Split { first, second, .. } => {
            split_mut(first, split).or_else(|| split_mut(second, split))
        }
    }
}

impl PaneTree {
    /// Lays every pane out again as `arrangement`: in reading order, left
    /// to right and then top to bottom (a Grid reads columns of stacked
    /// panes across, see `grid_order`), each row of the same height and
    /// each pane in a row of the same width. Returns the share of each new
    /// split, for the split sizes the shell keeps.
    ///
    /// Refused, changing nothing, when the section has one pane, or when a
    /// card would be under `ARRANGE_MIN_WIDTH` by `ARRANGE_MIN_HEIGHT` in
    /// `space`.
    pub fn arrange(&mut self, arrangement: Arrangement, space: &Space) -> Result<Vec<(u32, f32)>, Refusal> {
        let panes = match arrangement {
            Arrangement::Grid => grid_order(&self.root),
            Arrangement::Columns | Arrangement::Rows => {
                let mut panes = Vec::new();
                leaves(&self.root, &mut panes);
                panes
            }
        };
        if panes.len() < 2 {
            return Err(Refusal::Alone);
        }
        let rows = arrangement.rows(panes.len());
        let across = rows.iter().copied().max().unwrap_or(1);
        let (width, height) = space.area;
        let card = (width / across as f32, height / rows.len() as f32);
        if let Some(too_narrow) = under_floor(card, space.gap) {
            return Err(Refusal::Arrangement {
                arrangement,
                panes: panes.len(),
                too_narrow,
            });
        }
        let mut shares = Vec::new();
        let mut rest = panes.into_iter();
        let mut lines = Vec::with_capacity(rows.len());
        for count in rows {
            let row: Vec<Node> = rest.by_ref().take(count).collect();
            lines.push(self.line(row, SplitAxis::Horizontal, &mut shares));
        }
        self.root = self.line(lines, SplitAxis::Vertical, &mut shares);
        self.settle = Settle::Held;
        Ok(shares)
    }

    /// `parts` in one line along `axis`, each with the same length: half of
    /// them (rounded down) in the first child, the rest in the second, and
    /// so on down. Pushes each new split's share to `shares`. `parts` is
    /// never empty: every row holds a pane, and halves of two or more are
    /// never empty either.
    fn line(&mut self, mut parts: Vec<Node>, axis: SplitAxis, shares: &mut Vec<(u32, f32)>) -> Node {
        let count = parts.len();
        if count <= 1 {
            return parts.pop().expect("a line holds at least one part");
        }
        let id = self.fresh_id();
        let later = parts.split_off(count / 2);
        shares.push((id, (count / 2) as f32 / count as f32));
        let first = self.line(parts, axis, shares);
        let second = self.line(later, axis, shares);
        Node::Split {
            id,
            axis,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    /// The arrangement the section has, when its shape is one of the three
    /// (the shares do not matter). Two panes side by side are Columns, not
    /// also a Grid; one pane has none. A grid built column by column (two
    /// columns of two, as views opened on a narrow window end) is a Grid
    /// too: it looks the same, and Grid keeps its panes in place.
    pub fn arrangement(&self) -> Option<Arrangement> {
        let panes = self.leaf_count();
        if panes < 2 {
            return None;
        }
        let shape = Shape::of(&self.root);
        Arrangement::ALL.into_iter().find(|arrangement| {
            let rows = arrangement.rows(panes);
            Shape::rows(&rows) == shape
                || (*arrangement == Arrangement::Grid && Shape::columns_of(&rows).as_ref() == Some(&shape))
        })
    }

    /// Turns the split that holds the focused pane: side by side becomes
    /// stacked and stacked becomes side by side, each side keeping what it
    /// holds and its share. Returns the split and its share, which the
    /// shell keeps.
    ///
    /// Refused, changing nothing, when the section has one pane, or when a
    /// card inside the turned split would be under the floor in `space`.
    pub fn turn_split(&mut self, space: &Space) -> Result<(u32, f32), Refusal> {
        let Some((split, slot)) = holder(&self.root, self.focused, space.area, space) else {
            return Err(Refusal::Alone);
        };
        let Some(Node::Split { axis, .. }) = split_mut(&mut self.root, split) else {
            return Err(Refusal::Alone);
        };
        let was = *axis;
        *axis = match was {
            SplitAxis::Horizontal => SplitAxis::Vertical,
            SplitAxis::Vertical => SplitAxis::Horizontal,
        };
        // The cards inside it, as they would be turned.
        let mut cards = Vec::new();
        if let Some(turned) = split_mut(&mut self.root, split) {
            turned.collect_slots(slot, space, &mut cards);
        }
        let under = cards
            .iter()
            .filter_map(|(_, card)| under_floor(*card, space.gap))
            // Too narrow first: it is the likelier way out.
            .max();
        if let Some(too_narrow) = under {
            if let Some(Node::Split { axis, .. }) = split_mut(&mut self.root, split) {
                *axis = was;
            }
            return Err(Refusal::Turn { too_narrow });
        }
        self.settle = Settle::Held;
        Ok((split, space.share(split)))
    }

    /// Every split's share when each pane in a line gets the same length
    /// (a split with one pane on one side and two side by side on the
    /// other gives a third and two thirds). The tree stays as it is: the
    /// shell gives the splits these shares. Refused with one pane.
    pub fn even_shares(&self) -> Result<Vec<(u32, f32)>, Refusal> {
        if self.leaf_count() < 2 {
            return Err(Refusal::Alone);
        }
        let mut shares = Vec::new();
        even_shares(&self.root, &mut shares);
        Ok(shares)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::panes::{MAX_PANES, PaneKind};

    /// The owner's maximized window, the file tree hidden.
    const WIDE: (f32, f32) = (1700.0, 950.0);

    fn space(area: (f32, f32)) -> Space {
        Space {
            gap: crate::ui::GAP,
            ..Space::even(area)
        }
    }

    /// `count` panes opened one after another on a huge area, then
    /// focused on the one in the middle of the reading order.
    fn tree_of(count: usize) -> PaneTree {
        let mut tree = PaneTree::new();
        for index in 0..count {
            let kind = PaneKind::OPENABLE[index % PaneKind::OPENABLE.len()];
            tree.open_in(kind, &Space::even((16000.0, 12000.0)));
        }
        assert_eq!(tree.leaf_count(), count);
        let middle = tree.leaf_ids()[count / 2];
        assert!(tree.focus(middle));
        tree
    }

    fn kinds(tree: &PaneTree) -> Vec<(u32, PaneKind)> {
        tree.leaf_ids()
            .into_iter()
            .map(|id| (id, tree.kind_of(id).unwrap()))
            .collect()
    }

    /// Each pane's card (slot less the gap) with the shares `shares` gives.
    fn cards(tree: &PaneTree, area: (f32, f32), shares: &[(u32, f32)]) -> Vec<(u32, (f32, f32))> {
        let mut space = space(area);
        space.ratios = shares.iter().copied().collect::<HashMap<_, _>>();
        tree.slots(&space)
            .into_iter()
            .map(|(id, (w, h))| (id, (w - space.gap, h - space.gap)))
            .collect()
    }

    #[test]
    fn grid_rows_are_even_and_columns_come_first() {
        let grid = |panes| Arrangement::Grid.rows(panes);
        assert_eq!(grid(1), [1]);
        assert_eq!(grid(2), [2]);
        assert_eq!(grid(3), [2, 1]);
        assert_eq!(grid(4), [2, 2]);
        assert_eq!(grid(5), [3, 2]);
        assert_eq!(grid(6), [3, 3]);
        assert_eq!(grid(7), [3, 2, 2]);
        assert_eq!(grid(8), [3, 3, 2]);
        for panes in 1..=MAX_PANES {
            let rows = grid(panes);
            assert_eq!(rows.iter().sum::<usize>(), panes);
            let (most, least) = (*rows.iter().max().unwrap(), *rows.iter().min().unwrap());
            assert!(most - least <= 1, "{panes}: {rows:?}");
            assert!(rows.len() <= most, "never more rows than columns: {panes}");
            assert!(rows.windows(2).all(|pair| pair[0] >= pair[1]), "fuller rows on top");
            assert_eq!(Arrangement::Columns.rows(panes), [panes]);
            assert_eq!(Arrangement::Rows.rows(panes), vec![1; panes]);
        }
    }

    #[test]
    fn every_arrangement_keeps_panes_order_focus_and_equal_shares() {
        let area = (2400.0, 1600.0);
        for panes in 2..=MAX_PANES {
            for arrangement in Arrangement::ALL {
                let mut tree = tree_of(panes);
                let (before, focused) = (kinds(&tree), tree.focused());
                let old_splits = tree.split_ids();
                let shares = tree.arrange(arrangement, &space(area)).unwrap();
                let what = format!("{arrangement:?} of {panes}");

                // The same panes with the same views, in the same order.
                assert_eq!(kinds(&tree), before, "{what}");
                assert_eq!(tree.focused(), focused, "{what}");
                // A grid of two is two side by side: Columns.
                let named = match (arrangement, panes) {
                    (Arrangement::Grid, 2) => Arrangement::Columns,
                    _ => arrangement,
                };
                assert_eq!(tree.arrangement(), Some(named), "{what}");
                // Every split is new and has its share.
                let splits = tree.split_ids();
                assert_eq!(splits.len(), panes - 1);
                assert!(splits.iter().all(|split| !old_splits.contains(split)), "{what}");
                let mut listed: Vec<u32> = shares.iter().map(|(split, _)| *split).collect();
                listed.sort();
                let mut all = splits.clone();
                all.sort();
                assert_eq!(listed, all, "{what}");

                // Rows of equal height, panes in a row of equal width.
                let rows = arrangement.rows(panes);
                let cards = cards(&tree, area, &shares);
                let mut at = 0;
                for count in &rows {
                    let row = &cards[at..at + count];
                    let (w, h) = (area.0 / *count as f32, area.1 / rows.len() as f32);
                    for (id, card) in row {
                        let (cw, ch) = (card.0 + crate::ui::GAP, card.1 + crate::ui::GAP);
                        assert!((cw - w).abs() < 0.01 && (ch - h).abs() < 0.01, "{what}: pane {id} is {card:?}");
                    }
                    at += count;
                }
                // Even Out keeps those shares.
                let mut even = tree.even_shares().unwrap();
                let mut given = shares.clone();
                even.sort_by_key(|(split, _)| *split);
                given.sort_by_key(|(split, _)| *split);
                for ((a, x), (b, y)) in even.iter().zip(&given) {
                    assert_eq!(a, b);
                    assert!((x - y).abs() < 1e-6, "{what}: split {a} {x} {y}");
                }
            }
        }
    }

    #[test]
    fn four_panes_as_columns_rows_and_grid() {
        let mut tree = tree_of(4);
        tree.arrange(Arrangement::Rows, &space(WIDE)).unwrap();
        assert_eq!(tree.arrangement(), Some(Arrangement::Rows));
        let shares = tree.arrange(Arrangement::Grid, &space(WIDE)).unwrap();
        assert_eq!(tree.arrangement(), Some(Arrangement::Grid));
        // Two above two, each 850 by 475 before the gap.
        for (_, card) in cards(&tree, WIDE, &shares) {
            assert_eq!(card, (850.0 - 8.0, 475.0 - 8.0));
        }
        let shares = tree.arrange(Arrangement::Columns, &space(WIDE)).unwrap();
        assert_eq!(tree.arrangement(), Some(Arrangement::Columns));
        for (_, card) in cards(&tree, WIDE, &shares) {
            assert_eq!(card, (425.0 - 8.0, 950.0 - 8.0));
        }
    }

    /// A tree from nested splits written as `h(..)`, `v(..)` and pane ids
    /// (kinds go round `OPENABLE`), focused on its first pane.
    fn build(root: Node) -> PaneTree {
        let first = root.first_leaf();
        PaneTree::restore(root, first)
    }

    fn leaf(id: u32) -> Node {
        Node::Leaf {
            id,
            kind: PaneKind::OPENABLE[id as usize % PaneKind::OPENABLE.len()],
        }
    }

    fn split(id: u32, axis: SplitAxis, first: Node, second: Node) -> Node {
        Node::Split {
            id,
            axis,
            first: Box::new(first),
            second: Box::new(second),
        }
    }

    #[test]
    fn two_columns_of_two_are_a_grid_and_grid_keeps_each_pane_in_place() {
        // Added at the merge (2026-12-04). Four views opened one after
        // another on a narrow window end as two columns of two. Grid used
        // to take them in reading order (down the first column), so two
        // panes swapped places, and the menu did not mark them as a grid.
        let narrow = space((1050.0, 900.0));
        let mut tree = PaneTree::new();
        for kind in [PaneKind::Notes, PaneKind::Browser, PaneKind::Clips, PaneKind::PostEditor] {
            tree.open_in(kind, &narrow);
        }
        // Notes over Post Draft | Browser over Clips.
        let order: Vec<PaneKind> = kinds(&tree).into_iter().map(|(_, kind)| kind).collect();
        assert_eq!(order, [PaneKind::Notes, PaneKind::PostEditor, PaneKind::Browser, PaneKind::Clips]);
        assert_eq!(tree.arrangement(), Some(Arrangement::Grid));
        let focused = tree.focused();
        tree.arrange(Arrangement::Grid, &narrow).unwrap();
        // Rows now: Notes | Browser above Post Draft | Clips, as they were.
        let order: Vec<PaneKind> = kinds(&tree).into_iter().map(|(_, kind)| kind).collect();
        assert_eq!(order, [PaneKind::Notes, PaneKind::Browser, PaneKind::PostEditor, PaneKind::Clips]);
        let Node::Split { axis, first, second, .. } = tree.root() else { panic!() };
        assert_eq!(*axis, SplitAxis::Vertical);
        assert!(matches!(**first, Node::Split { axis: SplitAxis::Horizontal, .. }));
        assert!(matches!(**second, Node::Split { axis: SplitAxis::Horizontal, .. }));
        assert_eq!(tree.focused(), focused);
        assert_eq!(tree.arrangement(), Some(Arrangement::Grid));

        // Three columns of two look like a grid of two rows of three.
        let six = build(split(
            20,
            SplitAxis::Horizontal,
            split(21, SplitAxis::Vertical, leaf(1), leaf(2)),
            split(
                22,
                SplitAxis::Horizontal,
                split(23, SplitAxis::Vertical, leaf(3), leaf(4)),
                split(24, SplitAxis::Vertical, leaf(5), leaf(6)),
            ),
        ));
        assert_eq!(six.arrangement(), Some(Arrangement::Grid));
        // Columns of uneven depth are not a grid, and are read across:
        // 1 over 2, beside 3, becomes 1 | 3 above 2.
        let mut three = build(split(
            10,
            SplitAxis::Horizontal,
            split(11, SplitAxis::Vertical, leaf(1), leaf(2)),
            leaf(3),
        ));
        assert_eq!(three.arrangement(), None);
        three.arrange(Arrangement::Grid, &space(WIDE)).unwrap();
        let ids: Vec<u32> = kinds(&three).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [1, 3, 2]);
        assert_eq!(three.arrangement(), Some(Arrangement::Grid));
        // Anything else is taken in reading order, as Columns and Rows
        // always are: a pane beside a stack with a split inside.
        let mut nested = build(split(
            30,
            SplitAxis::Horizontal,
            split(31, SplitAxis::Vertical, leaf(1), split(32, SplitAxis::Horizontal, leaf(2), leaf(3))),
            leaf(4),
        ));
        nested.arrange(Arrangement::Grid, &space(WIDE)).unwrap();
        let ids: Vec<u32> = kinds(&nested).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [1, 2, 3, 4]);
        let mut columns = build(split(
            10,
            SplitAxis::Horizontal,
            split(11, SplitAxis::Vertical, leaf(1), leaf(2)),
            leaf(3),
        ));
        columns.arrange(Arrangement::Columns, &space(WIDE)).unwrap();
        let ids: Vec<u32> = kinds(&columns).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [1, 2, 3]);
    }

    #[test]
    fn past_the_floor_nothing_changes_and_the_sentence_names_the_way_out() {
        for panes in 2..=MAX_PANES {
            for arrangement in Arrangement::ALL {
                for area in [(400.0, 300.0), (1000.0, 600.0), WIDE, (700.0, 2000.0)] {
                    let mut tree = tree_of(panes);
                    let (root, focused) = (tree.root().clone(), tree.focused());
                    let rows = arrangement.rows(panes);
                    let across = *rows.iter().max().unwrap() as f32;
                    let fits = area.0 / across - crate::ui::GAP >= ARRANGE_MIN_WIDTH
                        && area.1 / rows.len() as f32 - crate::ui::GAP >= ARRANGE_MIN_HEIGHT;
                    match tree.arrange(arrangement, &space(area)) {
                        Ok(_) => assert!(fits, "{arrangement:?} of {panes} in {area:?}"),
                        Err(refusal) => {
                            assert!(!fits, "{arrangement:?} of {panes} in {area:?}");
                            assert_eq!(tree.root(), &root, "a refusal changes nothing");
                            assert_eq!(tree.focused(), focused);
                            let sentence = refusal.sentence();
                            assert!(sentence.ends_with('.') && sentence.contains(". "), "{sentence}");
                        }
                    }
                }
            }
        }
        // The owner's window takes six columns, not seven.
        let mut tree = tree_of(7);
        let refusal = tree.arrange(Arrangement::Columns, &space(WIDE)).unwrap_err();
        assert_eq!(
            refusal.sentence(),
            "Seven columns need a wider window. Widen it or close a pane."
        );
        let mut tree = tree_of(6);
        assert!(tree.arrange(Arrangement::Columns, &space(WIDE)).is_ok());
        // Four columns on a narrow window.
        let mut tree = tree_of(4);
        let refusal = tree.arrange(Arrangement::Columns, &space((900.0, 700.0))).unwrap_err();
        assert_eq!(
            refusal.sentence(),
            "Four columns need a wider window. Widen it or close a pane."
        );
        assert_eq!(
            tree.arrange(Arrangement::Rows, &space((900.0, 500.0))).unwrap_err().sentence(),
            "Four rows need a taller window. Make it taller or close a pane."
        );
    }

    #[test]
    fn one_pane_has_nothing_to_arrange() {
        let mut tree = PaneTree::new();
        tree.open_in(PaneKind::Notes, &space(WIDE));
        let root = tree.root().clone();
        for arrangement in Arrangement::ALL {
            assert_eq!(tree.arrange(arrangement, &space(WIDE)), Err(Refusal::Alone));
        }
        assert_eq!(tree.turn_split(&space(WIDE)), Err(Refusal::Alone));
        assert_eq!(tree.even_shares(), Err(Refusal::Alone));
        assert_eq!(tree.root(), &root);
        assert_eq!(tree.arrangement(), None);
        assert_eq!(
            Refusal::Alone.sentence(),
            "This section has one pane. Open another view first."
        );
    }

    #[test]
    fn turn_split_turns_the_focused_panes_split_and_keeps_its_share() {
        let mut tree = tree_of(4);
        tree.arrange(Arrangement::Columns, &space(WIDE)).unwrap();
        // ((A | B) | (C | D)); B is focused.
        let ids = tree.leaf_ids();
        assert!(tree.focus(ids[1]));
        let before = kinds(&tree);
        let mut shared = space(WIDE);
        let holder = holder(tree.root(), ids[1], WIDE, &shared).unwrap().0;
        shared.ratios.insert(holder, 0.6);
        assert_eq!(tree.turn_split(&shared), Ok((holder, 0.6)));
        // A above B on the left half, C | D on the right.
        assert_eq!(kinds(&tree), before);
        assert_eq!(tree.focused(), ids[1]);
        let Node::Split { axis, first, second, .. } = tree.root() else { panic!() };
        assert_eq!(*axis, SplitAxis::Horizontal);
        assert!(matches!(**first, Node::Split { axis: SplitAxis::Vertical, .. }));
        assert!(matches!(**second, Node::Split { axis: SplitAxis::Horizontal, .. }));
        // None of the three.
        assert_eq!(tree.arrangement(), None);
        // Turned back, it is four columns again.
        assert_eq!(tree.turn_split(&shared), Ok((holder, 0.6)));
        assert_eq!(tree.arrangement(), Some(Arrangement::Columns));
    }

    #[test]
    fn turn_split_is_refused_under_the_floor() {
        // Stacked in 400 by 1000: side by side each would be 200 wide.
        let mut tall = PaneTree::new();
        tall.open_in(PaneKind::Notes, &Space::even((400.0, 1000.0)));
        tall.open_in(PaneKind::Clips, &Space::even((400.0, 1000.0)));
        let Node::Split { axis, .. } = tall.root() else { panic!() };
        assert_eq!(*axis, SplitAxis::Vertical);
        let root = tall.root().clone();
        assert_eq!(
            tall.turn_split(&space((400.0, 1000.0))),
            Err(Refusal::Turn { too_narrow: true })
        );
        assert_eq!(tall.root(), &root, "a refused turn changes nothing");
        assert!(Refusal::Turn { too_narrow: true }.sentence().starts_with("Turned, "));
        // Side by side in 1000 by 300: stacked each would be 150 tall.
        let mut short = PaneTree::new();
        short.open_in(PaneKind::Notes, &Space::even((1000.0, 300.0)));
        short.open_in(PaneKind::Clips, &Space::even((1000.0, 300.0)));
        assert_eq!(
            short.turn_split(&space((1000.0, 300.0))),
            Err(Refusal::Turn { too_narrow: false })
        );
        // With room, both ways work.
        assert!(short.turn_split(&space((1000.0, 700.0))).is_ok());
        assert!(short.turn_split(&space((1000.0, 700.0))).is_ok());
    }

    #[test]
    fn even_shares_give_each_pane_in_a_line_the_same_length() {
        // Notes | (Browser / Storyboard): a half each way.
        let mut tree = PaneTree::new();
        let area = (1200.0, 800.0);
        tree.open(PaneKind::Notes, area);
        tree.open(PaneKind::Browser, area);
        tree.open(PaneKind::Storyboard, area);
        let mut axes = Vec::new();
        let mut node = tree.root();
        while let Node::Split { axis, second, .. } = node {
            axes.push(*axis);
            node = second;
        }
        assert_eq!(axes, [SplitAxis::Horizontal, SplitAxis::Vertical]);
        let shares = tree.even_shares().unwrap();
        assert!(shares.iter().all(|(_, share)| *share == 0.5), "{shares:?}");

        // Three side by side, nested: a third, then a half.
        let mut tree = PaneTree::new();
        let area = (2400.0, 800.0);
        for kind in [PaneKind::Notes, PaneKind::Browser, PaneKind::Clips] {
            tree.open(kind, area);
        }
        let shares: HashMap<u32, f32> = tree.even_shares().unwrap().into_iter().collect();
        let root = tree.split_ids()[0];
        assert!((shares[&root] - 1.0 / 3.0).abs() < 1e-6);
        let widths: Vec<f32> = cards(&tree, area, &shares.into_iter().collect::<Vec<_>>())
            .into_iter()
            .map(|(_, (w, _))| w)
            .collect();
        assert!(widths.iter().all(|w| (w - widths[0]).abs() < 0.01), "{widths:?}");
    }

    #[test]
    fn a_close_keeps_the_shape_the_user_chose() {
        // Three rows across a wide window, then one closes: two rows stay.
        let mut tree = tree_of(3);
        tree.arrange(Arrangement::Rows, &space(WIDE)).unwrap();
        let first = tree.leaf_ids()[0];
        assert!(tree.close(first));
        assert_eq!(tree.settle_pair(&space(WIDE)), None);
        assert_eq!(tree.arrangement(), Some(Arrangement::Rows));
        // Two side by side turned by hand stay stacked, too.
        let mut tree = tree_of(2);
        tree.arrange(Arrangement::Columns, &space(WIDE)).unwrap();
        tree.turn_split(&space(WIDE)).unwrap();
        assert_eq!(tree.settle_pair(&space(WIDE)), None);
        assert_eq!(tree.arrangement(), Some(Arrangement::Rows));
        // Once a view opens by splitting, a close settles again.
        let mut tree = tree_of(2);
        tree.arrange(Arrangement::Rows, &space(WIDE)).unwrap();
        let opened = tree.open_in(PaneKind::Notes, &space(WIDE));
        assert!(tree.close(opened));
        assert!(tree.settle_pair(&space(WIDE)).is_some());
    }

    #[test]
    fn an_arranged_tree_saves_and_loads_unchanged() {
        use crate::persist::{Layout, parse, to_json};
        for arrangement in Arrangement::ALL {
            let mut layout = Layout::default();
            let section = layout.sections.active().id;
            let panes = &mut layout.sections.active_mut().panes;
            for kind in [PaneKind::Notes, PaneKind::Clips, PaneKind::Browser, PaneKind::PostEditor, PaneKind::Calendar] {
                panes.open_in(kind, &Space::even((4000.0, 3000.0)));
            }
            // Seven panes: seven columns need more than the owner's window.
            let shares = panes.arrange(arrangement, &space((2400.0, 1600.0))).unwrap();
            let (root, focused) = (panes.root().clone(), panes.focused());
            for (split, share) in shares {
                layout.ratios.insert((section, split), share);
            }
            let restored = parse(&to_json(&layout.capture()));
            assert_eq!(restored.issues, vec![], "{arrangement:?}");
            let back = restored.layout.sections.active();
            assert_eq!(back.panes.root(), &root, "{arrangement:?}");
            assert_eq!(back.panes.focused(), focused);
            assert_eq!(back.panes.arrangement(), Some(arrangement));
            for (key, share) in &layout.ratios {
                let loaded = restored.layout.ratios[key];
                // Saved to four decimals.
                assert!((loaded - share).abs() < 1e-4, "{arrangement:?} {key:?}: {loaded} {share}");
            }
        }
    }
}
