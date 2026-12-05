//! The tiling pane tree.
//!
//! Opening a view splits a pane in half, side by side first: almost every
//! view is read top to bottom, so a tall pane suits it and a square one is
//! the worst shape. The focused pane splits side by side when both halves
//! keep a comfortable width for their views, else the widest pane that
//! does; only when no pane has room for another column does a pane split
//! top and bottom (see `PaneTree::plan`). A tree holds at most one empty
//! tab (`PaneKind::Welcome`), in which the user picks what it becomes; a
//! view that opens goes into it first. The user can also lay the panes out
//! by hand (`arrange`). This module is pure data, so it is tested without
//! a window.

use std::collections::HashMap;

mod arrange;
#[cfg(test)]
mod plan_tests;
mod sides;

pub use arrange::{Arrangement, Refusal};
pub use sides::{Blocked, Side};

/// What a pane shows. Most kinds are placeholders for now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PaneKind {
    /// The empty tab: a pane that shows nothing yet, where the user picks
    /// the view it becomes. The only pane of an empty section is one, and
    /// New Tab makes one among other panes. The name stays for the saved
    /// layouts (`"welcome"`).
    Welcome,
    Notes,
    Storyboard,
    Browser,
    Social,
    Analytics,
    Assets,
    Calendar,
    PostEditor,
    Converter,
    /// Shows the file opened in the tree when it is not text.
    Preview,
    /// Every clip in the open folder's `clips/`, newest first, with a
    /// search. After the nine with a Ctrl+number key, so it has none.
    Clips,
    /// The guide to the app, compiled into it (`crate::guide`). Opened from
    /// the bottom of the rail, F1 and Help, not from the list of views.
    Guide,
}

impl PaneKind {
    /// The kinds a user can open, in navigation-rail order. The first nine
    /// have Ctrl+1 to Ctrl+9.
    pub const OPENABLE: [PaneKind; 10] = [
        PaneKind::Notes,
        PaneKind::Storyboard,
        PaneKind::Assets,
        PaneKind::Calendar,
        PaneKind::PostEditor,
        PaneKind::Browser,
        PaneKind::Social,
        PaneKind::Analytics,
        PaneKind::Converter,
        PaneKind::Clips,
    ];

    /// Every kind, the empty tab first.
    pub const ALL: [PaneKind; 13] = [
        PaneKind::Welcome,
        PaneKind::Notes,
        PaneKind::Storyboard,
        PaneKind::Browser,
        PaneKind::Social,
        PaneKind::Analytics,
        PaneKind::Assets,
        PaneKind::Calendar,
        PaneKind::PostEditor,
        PaneKind::Converter,
        PaneKind::Preview,
        PaneKind::Clips,
        PaneKind::Guide,
    ];

    /// Stable name, for command ids and the saved layout. Never change one:
    /// saved layouts would lose that view.
    pub fn id(self) -> &'static str {
        match self {
            PaneKind::Welcome => "welcome",
            PaneKind::Notes => "notes",
            PaneKind::Storyboard => "storyboard",
            PaneKind::Browser => "browser",
            PaneKind::Social => "social",
            PaneKind::Analytics => "analytics",
            PaneKind::Assets => "assets",
            PaneKind::Calendar => "calendar",
            PaneKind::PostEditor => "post-editor",
            PaneKind::Converter => "converter",
            PaneKind::Preview => "preview",
            PaneKind::Clips => "clips",
            PaneKind::Guide => "guide",
        }
    }

    /// The kind with this stable name.
    pub fn from_id(id: &str) -> Option<PaneKind> {
        PaneKind::ALL.into_iter().find(|kind| kind.id() == id)
    }

    pub fn title(self) -> &'static str {
        match self {
            PaneKind::Welcome => "New Tab",
            PaneKind::Notes => "Notes",
            PaneKind::Storyboard => "Storyboard",
            PaneKind::Browser => "Browser",
            PaneKind::Social => "SNS Columns",
            PaneKind::Analytics => "Analytics",
            PaneKind::Assets => "Asset Library",
            PaneKind::Calendar => "Content Calendar",
            PaneKind::PostEditor => "Post Draft",
            PaneKind::Converter => "Convert / Compress",
            PaneKind::Preview => "Preview",
            PaneKind::Clips => "Clips",
            PaneKind::Guide => "Guide",
        }
    }

    /// One short line on what the view is for, as the empty tab's chooser
    /// shows it under the title.
    pub fn summary(self) -> &'static str {
        match self {
            PaneKind::Welcome => "Choose what to open here",
            PaneKind::Notes => "Write and link notes in Markdown",
            PaneKind::Storyboard => "Draw on a board, with notes beside it",
            PaneKind::Browser => "Browse the web and clip what you find",
            PaneKind::Social => "Your feeds side by side, one per account",
            PaneKind::Analytics => "Results from every platform in one place",
            PaneKind::Assets => "Find the folder's images, videos and PDFs",
            PaneKind::Calendar => "Plan the day each post goes out",
            PaneKind::PostEditor => "Write a post once, fit it to each platform",
            PaneKind::Converter => "Shrink a video, sound or picture to fit",
            PaneKind::Preview => "The file opened in the file tree",
            PaneKind::Clips => "Everything you clipped, newest first",
            PaneKind::Guide => "How to use the app, Postiz included",
        }
    }

    /// Whether the view works; false while it is only a sketch of the plan.
    /// Flip a kind here when its view is built: the empty tab's chooser and
    /// the sketch mark on the view follow it. The empty tab counts as built.
    pub fn is_built(self) -> bool {
        match self {
            PaneKind::Welcome
            | PaneKind::Notes
            | PaneKind::Storyboard
            | PaneKind::Browser
            | PaneKind::Social
            | PaneKind::Assets
            | PaneKind::Calendar
            | PaneKind::PostEditor
            | PaneKind::Converter
            | PaneKind::Preview
            | PaneKind::Clips
            | PaneKind::Guide
            | PaneKind::Analytics => true,
        }
    }

    /// Path of the icon inside the bundled Lucide set.
    pub fn icon_path(self) -> &'static str {
        match self {
            PaneKind::Welcome => "icons/plus.svg",
            PaneKind::Notes => "icons/notebook-pen.svg",
            PaneKind::Storyboard => "icons/clapperboard.svg",
            PaneKind::Browser => "icons/globe.svg",
            PaneKind::Social => "icons/smartphone.svg",
            PaneKind::Analytics => "icons/chart-column.svg",
            PaneKind::Assets => "icons/images.svg",
            PaneKind::Calendar => "icons/calendar-days.svg",
            PaneKind::PostEditor => "icons/square-pen.svg",
            PaneKind::Converter => "icons/file-output.svg",
            PaneKind::Preview => "icons/eye.svg",
            PaneKind::Clips => "icons/bookmark.svg",
            PaneKind::Guide => "icons/circle-question-mark.svg",
        }
    }

    /// The narrowest this view is left at, or arrives at, by a side by side
    /// split the app picks itself. Views read top to bottom (a feed, a
    /// page, a note, a list) read well down to the minimum pane width; the
    /// ones that need breadth (a board, a month, a grid of thumbnails, the
    /// converter's rows) need more. Only when no pane has room for that
    /// and none for a stacked split does the app go down to the minimum
    /// (`PaneTree::plan`). A choice by hand (`arrange`) may go below either.
    pub fn comfortable_width(self) -> f32 {
        match self {
            PaneKind::Welcome
            | PaneKind::Notes
            | PaneKind::Browser
            | PaneKind::Social
            | PaneKind::PostEditor
            | PaneKind::Clips
            // Pages of the guide, read top to bottom like a note.
            | PaneKind::Guide
            // A file's picture or player shrinks to the pane.
            | PaneKind::Preview => MIN_PANE_WIDTH,
            PaneKind::Storyboard
            | PaneKind::Analytics
            | PaneKind::Assets
            | PaneKind::Calendar
            | PaneKind::Converter => crate::ui::WIDE_VIEW_MIN_WIDTH,
        }
    }
}

/// How a split lays out its two halves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitAxis {
    /// Side by side.
    Horizontal,
    /// Stacked.
    Vertical,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Leaf {
        id: u32,
        kind: PaneKind,
    },
    Split {
        id: u32,
        axis: SplitAxis,
        first: Box<Node>,
        second: Box<Node>,
    },
}

impl Node {
    fn first_leaf(&self) -> u32 {
        match self {
            Node::Leaf { id, .. } => *id,
            Node::Split { first, .. } => first.first_leaf(),
        }
    }

    fn collect_ids(&self, leaves: &mut Vec<u32>, splits: &mut Vec<u32>) {
        match self {
            Node::Leaf { id, .. } => leaves.push(*id),
            Node::Split {
                id, first, second, ..
            } => {
                splits.push(*id);
                first.collect_ids(leaves, splits);
                second.collect_ids(leaves, splits);
            }
        }
    }

    fn leaf_count(&self) -> usize {
        match self {
            Node::Leaf { .. } => 1,
            Node::Split { first, second, .. } => first.leaf_count() + second.leaf_count(),
        }
    }

    fn kind_of(&self, target: u32) -> Option<PaneKind> {
        match self {
            Node::Leaf { id, kind } => (*id == target).then_some(*kind),
            Node::Split { first, second, .. } => {
                first.kind_of(target).or_else(|| second.kind_of(target))
            }
        }
    }

    /// The first leaf in reading order that shows `wanted`.
    fn find(&self, wanted: PaneKind) -> Option<u32> {
        match self {
            Node::Leaf { id, kind } => (*kind == wanted).then_some(*id),
            Node::Split { first, second, .. } => first.find(wanted).or_else(|| second.find(wanted)),
        }
    }

    fn set_kind(&mut self, target: u32, new_kind: PaneKind) -> bool {
        match self {
            Node::Leaf { id, kind } => {
                if *id == target {
                    *kind = new_kind;
                    true
                } else {
                    false
                }
            }
            Node::Split { first, second, .. } => {
                first.set_kind(target, new_kind) || second.set_kind(target, new_kind)
            }
        }
    }

    /// Pushes the slot size (card plus the gap around it) of every leaf, in
    /// reading order, when this node fills `size`.
    fn collect_slots(&self, size: (f32, f32), space: &Space, out: &mut Vec<(u32, (f32, f32))>) {
        match self {
            Node::Leaf { id, .. } => out.push((*id, size)),
            Node::Split {
                id,
                axis,
                first,
                second,
            } => {
                let share = space.share(*id);
                let (width, height) = size;
                let (a, b) = match axis {
                    SplitAxis::Horizontal => {
                        ((width * share, height), (width * (1.0 - share), height))
                    }
                    SplitAxis::Vertical => {
                        ((width, height * share), (width, height * (1.0 - share)))
                    }
                };
                first.collect_slots(a, space, out);
                second.collect_slots(b, space, out);
            }
        }
    }

    fn split_leaf(&mut self, target: u32, axis: SplitAxis, split_id: u32, new_leaf: Node) -> bool {
        match self {
            Node::Leaf { id, kind } if *id == target => {
                let old = Node::Leaf {
                    id: *id,
                    kind: *kind,
                };
                *self = Node::Split {
                    id: split_id,
                    axis,
                    first: Box::new(old),
                    second: Box::new(new_leaf),
                };
                true
            }
            Node::Leaf { .. } => false,
            Node::Split { first, second, .. } => {
                if first.kind_of(target).is_some() {
                    first.split_leaf(target, axis, split_id, new_leaf)
                } else {
                    second.split_leaf(target, axis, split_id, new_leaf)
                }
            }
        }
    }

    /// The first leaf of the pane that takes over when `target` closes.
    fn sibling_of(&self, target: u32) -> Option<u32> {
        match self {
            Node::Leaf { .. } => None,
            Node::Split { first, second, .. } => {
                if matches!(**first, Node::Leaf { id, .. } if id == target) {
                    Some(second.first_leaf())
                } else if matches!(**second, Node::Leaf { id, .. } if id == target) {
                    Some(first.first_leaf())
                } else {
                    first
                        .sibling_of(target)
                        .or_else(|| second.sibling_of(target))
                }
            }
        }
    }

    /// Removes a leaf. Its sibling takes the parent's place.
    fn remove(self, target: u32) -> Option<Node> {
        match self {
            Node::Leaf { id, .. } if id == target => None,
            leaf @ Node::Leaf { .. } => Some(leaf),
            Node::Split {
                id,
                axis,
                first,
                second,
            } => match ((*first).remove(target), (*second).remove(target)) {
                (Some(a), Some(b)) => Some(Node::Split {
                    id,
                    axis,
                    first: Box::new(a),
                    second: Box::new(b),
                }),
                (Some(a), None) => Some(a),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            },
        }
    }
}

/// Past this many panes, opening a view reuses the focused pane instead of
/// splitting again, so panes never get too small to use.
pub const MAX_PANES: usize = 8;

/// The size a split keeps its halves at: the width side by side, the height
/// stacked. When neither way does, opening a view reuses the focused pane,
/// and New Tab goes to another pane or refuses.
pub const MIN_PANE_WIDTH: f32 = 320.0;
pub const MIN_PANE_HEIGHT: f32 = 220.0;

/// The space a tree is drawn in. Decides split directions and whether a
/// pane is big enough to split.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Space {
    /// Width and height of the whole pane area.
    pub area: (f32, f32),
    /// Share of a split's length (0 to 1) that its first child gets, by
    /// split id. Splits not listed divide in half.
    pub ratios: HashMap<u32, f32>,
    /// Width and height each pane loses to the gap around its card.
    pub gap: f32,
}

impl Space {
    /// `area` halved at every split, with no gaps.
    pub fn even(area: (f32, f32)) -> Self {
        Self {
            area,
            ..Self::default()
        }
    }

    fn share(&self, split: u32) -> f32 {
        self.ratios
            .get(&split)
            .copied()
            // The comparisons also drop NaN.
            .filter(|share| *share > 0.0 && *share < 1.0)
            .unwrap_or(0.5)
    }
}

/// How a slot of this size splits, and whether both halves keep the minimum
/// size once the gap around each card is taken off.
///
/// Its shape picks the direction: side by side when at least as wide as
/// tall, stacked otherwise. When the halves are too small that way but not
/// the other, it splits the other way. When they are too small both ways it
/// cannot split, and the direction is the shape's (`place` squeezes with it).
fn plan_split(slot: (f32, f32), gap: f32) -> (SplitAxis, bool) {
    let (width, height) = slot;
    let beside = (SplitAxis::Horizontal, width / 2.0 - gap >= MIN_PANE_WIDTH);
    let stacked = (SplitAxis::Vertical, height / 2.0 - gap >= MIN_PANE_HEIGHT);
    let (shape, other) = if width >= height {
        (beside, stacked)
    } else {
        (stacked, beside)
    };
    if !shape.1 && other.1 { other } else { shape }
}

/// Whether `settle_pair` may turn two stacked panes side by side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Settle {
    /// Nothing closed since the last split: the shape stays as it is. A
    /// layout loaded from the file starts here too.
    Idle,
    /// A pane closed: two stacked panes left across a wide area turn.
    AfterClose,
    /// The user chose the shape (Arrange, Turn Split): a close keeps it,
    /// until a view opens by splitting again.
    Held,
}

pub struct PaneTree {
    root: Node,
    focused: u32,
    next_id: u32,
    settle: Settle,
}

impl Default for PaneTree {
    fn default() -> Self {
        Self::new()
    }
}

impl PaneTree {
    pub fn new() -> Self {
        Self {
            root: Node::Leaf {
                id: 1,
                kind: PaneKind::Welcome,
            },
            focused: 1,
            next_id: 2,
            settle: Settle::Idle,
        }
    }

    /// A tree from a saved root, as `persist` rebuilds it. Ids must be
    /// unique (the caller checks). Focus falls back to the first pane when
    /// `focused` is not one, and new ids continue after the largest.
    pub fn restore(root: Node, focused: u32) -> Self {
        let (mut leaves, mut splits) = (Vec::new(), Vec::new());
        root.collect_ids(&mut leaves, &mut splits);
        let next_id = leaves.iter().chain(&splits).max().map_or(1, |max| max + 1);
        let focused = if leaves.contains(&focused) {
            focused
        } else {
            root.first_leaf()
        };
        Self {
            root,
            focused,
            next_id,
            settle: Settle::Idle,
        }
    }

    pub fn root(&self) -> &Node {
        &self.root
    }

    pub fn focused(&self) -> u32 {
        self.focused
    }

    pub fn focused_kind(&self) -> PaneKind {
        self.root
            .kind_of(self.focused)
            .unwrap_or(PaneKind::Welcome)
    }

    pub fn leaf_count(&self) -> usize {
        self.root.leaf_count()
    }

    /// What a pane shows, or `None` when no such pane exists.
    pub fn kind_of(&self, id: u32) -> Option<PaneKind> {
        self.root.kind_of(id)
    }

    /// The empty tab's pane, if the tree has one. It never has two.
    pub fn blank(&self) -> Option<u32> {
        self.root.find(PaneKind::Welcome)
    }

    /// Puts `kind` in the empty tab, if there is one, and focuses it.
    fn fill_blank(&mut self, kind: PaneKind) -> Option<u32> {
        let blank = self.blank()?;
        self.root.set_kind(blank, kind);
        self.focused = blank;
        Some(blank)
    }

    /// Pane ids, left to right and top to bottom.
    pub fn leaf_ids(&self) -> Vec<u32> {
        let (mut leaves, mut splits) = (Vec::new(), Vec::new());
        self.root.collect_ids(&mut leaves, &mut splits);
        leaves
    }

    /// Ids of every split, parents before children.
    pub fn split_ids(&self) -> Vec<u32> {
        let (mut leaves, mut splits) = (Vec::new(), Vec::new());
        self.root.collect_ids(&mut leaves, &mut splits);
        splits
    }

    fn fresh_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Focuses a pane. Returns false when no such pane exists.
    pub fn focus(&mut self, id: u32) -> bool {
        if self.root.kind_of(id).is_some() {
            self.focused = id;
            true
        } else {
            false
        }
    }

    /// Slot sizes of every pane in reading order (see `Node::collect_slots`).
    fn slots(&self, space: &Space) -> Vec<(u32, (f32, f32))> {
        let mut slots = Vec::new();
        self.root.collect_slots(space.area, space, &mut slots);
        slots
    }

    /// Where a view of `kind` goes when it opens by splitting a pane: the
    /// pane to split and the direction. Side by side first, as most views
    /// read top to bottom and a tall pane suits them better than a square:
    ///
    /// 1. The focused pane side by side, when both halves keep a
    ///    comfortable width (`PaneKind::comfortable_width`), each for its
    ///    view: the one that stays and the one that arrives.
    /// 2. Else the widest pane that splits side by side so (the first in
    ///    reading order among equals).
    /// 3. Else stacked: the focused pane when both halves keep
    ///    `MIN_PANE_HEIGHT`, else the tallest pane whose halves do.
    /// 4. Else side by side under a comfortable width but at
    ///    `MIN_PANE_WIDTH`: the focused pane, else the widest. Before this
    ///    rule such a split was made too, and a view is better beside the
    ///    others a little narrow than not opened, or opened in place of
    ///    another (added when the rule was merged, 2026-12-04).
    ///
    /// `None` when no pane splits either way at the minimum sizes. The gap
    /// around each card counts against the sizes.
    fn plan(&self, kind: PaneKind, space: &Space) -> Option<(u32, SplitAxis)> {
        let slots = self.slots(space);
        let beside = |(id, (width, _)): (u32, (f32, f32))| {
            let half = width / 2.0 - space.gap;
            let stays = self.kind_of(id).unwrap_or(PaneKind::Welcome);
            half >= stays.comfortable_width() && half >= kind.comfortable_width()
        };
        let stacked = |(_, (_, height)): (u32, (f32, f32))| height / 2.0 - space.gap >= MIN_PANE_HEIGHT;
        let focused = slots.iter().copied().find(|(id, _)| *id == self.focused);
        // The largest by `length` among the slots that `fits`. `max_by`
        // keeps the last of equals; reversed, that is the first in reading
        // order.
        let largest = |fits: &dyn Fn((u32, (f32, f32))) -> bool, length: fn((f32, f32)) -> f32| {
            slots
                .iter()
                .copied()
                .rev()
                .filter(|slot| fits(*slot))
                .max_by(|a, b| length(a.1).total_cmp(&length(b.1)))
                .map(|(id, _)| id)
        };
        if focused.is_some_and(beside) {
            return Some((self.focused, SplitAxis::Horizontal));
        }
        if let Some(widest) = largest(&beside, |(width, _)| width) {
            return Some((widest, SplitAxis::Horizontal));
        }
        if focused.is_some_and(stacked) {
            return Some((self.focused, SplitAxis::Vertical));
        }
        if let Some(tallest) = largest(&stacked, |(_, height)| height) {
            return Some((tallest, SplitAxis::Vertical));
        }
        let narrow = |(_, (width, _)): (u32, (f32, f32))| width / 2.0 - space.gap >= MIN_PANE_WIDTH;
        if focused.is_some_and(narrow) {
            return Some((self.focused, SplitAxis::Horizontal));
        }
        largest(&narrow, |(width, _)| width).map(|widest| (widest, SplitAxis::Horizontal))
    }

    /// Splits pane `target`, puts `kind` in the new half and focuses it.
    fn split(&mut self, target: u32, axis: SplitAxis, kind: PaneKind) -> u32 {
        let split_id = self.fresh_id();
        let leaf_id = self.fresh_id();
        let new_leaf = Node::Leaf { id: leaf_id, kind };
        self.root.split_leaf(target, axis, split_id, new_leaf);
        self.focused = leaf_id;
        // The app picked this split: the shape is no longer only the
        // user's, and nothing closed since.
        self.settle = Settle::Idle;
        leaf_id
    }

    /// `open_in` with `area` halved at every split and no gaps.
    pub fn open(&mut self, kind: PaneKind, area: (f32, f32)) -> u32 {
        self.open_in(kind, &Space::even(area))
    }

    /// Opens `kind` and returns the pane that now shows it.
    ///
    /// The empty tab takes it when there is one, focused or not. Otherwise
    /// a pane splits in half as `plan` picks in `space`: side by side
    /// first, the focused pane first. The focused pane shows `kind` itself
    /// instead when no pane can split, or when `MAX_PANES` are open.
    pub fn open_in(&mut self, kind: PaneKind, space: &Space) -> u32 {
        if let Some(blank) = self.fill_blank(kind) {
            return blank;
        }
        if self.leaf_count() < MAX_PANES {
            if let Some((target, axis)) = self.plan(kind, space) {
                return self.split(target, axis, kind);
            }
        }
        let focused = self.focused;
        self.root.set_kind(focused, kind);
        focused
    }

    /// Whether `place` has room for another view.
    pub fn can_place(&self) -> bool {
        self.blank().is_some() || self.leaf_count() < MAX_PANES
    }

    /// The pane to split for a new one, with its slot: the focused pane when
    /// both halves keep the minimum size in either direction, else the
    /// largest pane whose halves do (the first in reading order among
    /// equals). With `squeeze`, when none fits, the largest pane even below
    /// the minimum.
    fn split_target(&self, space: &Space, squeeze: bool) -> Option<(u32, (f32, f32))> {
        let fits = |slot: (f32, f32)| plan_split(slot, space.gap).1;
        let slots = self.slots(space);
        slots
            .iter()
            .copied()
            .find(|(id, slot)| *id == self.focused && fits(*slot))
            .or_else(|| {
                // `max_by` keeps the last of equal panes; reversed, that is
                // the first in reading order.
                slots
                    .iter()
                    .copied()
                    .rev()
                    .filter(|(_, slot)| squeeze || fits(*slot))
                    .max_by(|(_, a), (_, b)| {
                        fits(*a)
                            .cmp(&fits(*b))
                            .then((a.0 * a.1).total_cmp(&(b.0 * b.1)))
                    })
            })
    }

    /// Opens `kind` without replacing any view, as when a tab arrives from
    /// another section, and focuses it. Returns `None`, changing nothing,
    /// when `MAX_PANES` are already open.
    ///
    /// The empty tab takes it when there is one. Otherwise a pane splits as
    /// `plan` picks; when no pane can split so, the focused pane when its
    /// halves keep the minimum size in either direction, else the largest
    /// pane whose halves do, else the largest pane even below the minimum.
    pub fn place(&mut self, kind: PaneKind, space: &Space) -> Option<u32> {
        if let Some(blank) = self.fill_blank(kind) {
            return Some(blank);
        }
        if !self.can_place() {
            return None;
        }
        if let Some((target, axis)) = self.plan(kind, space) {
            return Some(self.split(target, axis, kind));
        }
        let (target, slot) = self.split_target(space, true)?;
        let (axis, _) = plan_split(slot, space.gap);
        Some(self.split(target, axis, kind))
    }

    /// Focuses an empty tab to pick a view in and returns its pane: the one
    /// the tree has, or a new one, from a split that `plan` picks in
    /// `space` (side by side first, the focused pane first).
    ///
    /// It never replaces a view and never makes a pane under the minimum
    /// size: with `MAX_PANES` open, or when no pane can split either way, it
    /// returns `None` and changes nothing.
    pub fn new_tab(&mut self, space: &Space) -> Option<u32> {
        if let Some(blank) = self.blank() {
            self.focused = blank;
            return Some(blank);
        }
        if self.leaf_count() >= MAX_PANES {
            return None;
        }
        let (target, axis) = self.plan(PaneKind::Welcome, space)?;
        Some(self.split(target, axis, PaneKind::Welcome))
    }

    /// Turns the empty tab `pane` into `kind` and focuses it. False,
    /// changing nothing, when `pane` is missing or shows a view, or when
    /// `kind` is the empty tab itself.
    pub fn show_in(&mut self, pane: u32, kind: PaneKind) -> bool {
        if kind == PaneKind::Welcome || self.kind_of(pane) != Some(PaneKind::Welcome) {
            return false;
        }
        self.root.set_kind(pane, kind);
        self.focused = pane;
        true
    }

    /// With exactly two panes, one above the other, in an area that is
    /// wider than tall and where both keep a comfortable width side by
    /// side: turns the split so they sit left and right. Two stacked panes
    /// are what is left when a third closes, and across a wide window they
    /// are hard to read. Returns the split that turned.
    ///
    /// Only after a pane closed: a shape the user chose (`arrange`) and a
    /// layout loaded from the file stay as they are.
    pub fn settle_pair(&mut self, space: &Space) -> Option<u32> {
        if self.settle != Settle::AfterClose {
            return None;
        }
        let (width, height) = space.area;
        let Node::Split {
            id,
            axis,
            first,
            second,
        } = &mut self.root
        else {
            return None;
        };
        let (Node::Leaf { kind: a, .. }, Node::Leaf { kind: b, .. }) = (&**first, &**second) else {
            return None;
        };
        let half = width / 2.0 - space.gap;
        let fits = width >= height && half >= a.comfortable_width() && half >= b.comfortable_width();
        if *axis == SplitAxis::Vertical && fits {
            *axis = SplitAxis::Horizontal;
            self.settle = Settle::Idle;
            return Some(*id);
        }
        None
    }

    /// Closes a pane. Closing the last pane leaves an empty tab.
    pub fn close(&mut self, id: u32) -> bool {
        if self.root.kind_of(id).is_none() {
            return false;
        }
        let heir = self.root.sibling_of(id);
        if self.settle != Settle::Held {
            self.settle = Settle::AfterClose;
        }
        let placeholder = Node::Leaf {
            id: 0,
            kind: PaneKind::Welcome,
        };
        let root = std::mem::replace(&mut self.root, placeholder);
        match root.remove(id) {
            Some(rest) => {
                self.root = rest;
                if self.focused == id {
                    self.focused = heir.unwrap_or_else(|| self.root.first_leaf());
                }
            }
            None => {
                let blank = self.fresh_id();
                self.root = Node::Leaf {
                    id: blank,
                    kind: PaneKind::Welcome,
                };
                self.focused = blank;
            }
        }
        true
    }

    /// Closes a pane and returns what it showed, so it can open elsewhere.
    pub fn take(&mut self, id: u32) -> Option<PaneKind> {
        let kind = self.kind_of(id)?;
        self.close(id);
        Some(kind)
    }

    /// The pane that takes the focus when `id` closes: the first pane of
    /// its sibling. `None` for the only pane, or one that is not there.
    pub fn heir(&self, id: u32) -> Option<u32> {
        self.root.sibling_of(id)
    }

    /// Swaps what two panes show, as when a tab is dropped on another pane.
    ///
    /// Focus follows the content of `a` to its new place, pane `b`. Returns
    /// false, changing nothing, when either pane is missing or both are one.
    pub fn swap(&mut self, a: u32, b: u32) -> bool {
        if a == b {
            return false;
        }
        let (Some(kind_a), Some(kind_b)) = (self.kind_of(a), self.kind_of(b)) else {
            return false;
        };
        self.root.set_kind(a, kind_b);
        self.root.set_kind(b, kind_a);
        self.focused = b;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: (f32, f32) = (1200.0, 800.0);

    #[test]
    fn two_stacked_panes_turn_side_by_side_in_a_wide_area() {
        // Notes | (Storyboard over Assets), then Notes closes: the two that
        // are left are stacked across the whole width.
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        tree.open(PaneKind::Storyboard, WIDE);
        tree.open(PaneKind::Assets, WIDE);
        assert_eq!(tree.leaf_count(), 3);
        // Three panes are left as they are.
        assert_eq!(tree.settle_pair(&Space::even(WIDE)), None);
        tree.close(notes);
        let mut found = Vec::new();
        axes(tree.root(), &mut found);
        assert_eq!(found, [SplitAxis::Vertical]);

        // Not in a tall area, nor where two halves would be too narrow.
        assert_eq!(tree.settle_pair(&Space::even((700.0, 900.0))), None);
        assert_eq!(tree.settle_pair(&Space::even((600.0, 400.0))), None);
        let turned = tree.settle_pair(&Space::even(WIDE));
        assert_eq!(turned, tree.split_ids().first().copied());
        let mut found = Vec::new();
        axes(tree.root(), &mut found);
        assert_eq!(found, [SplitAxis::Horizontal]);
        // Already side by side: nothing to do.
        assert_eq!(tree.settle_pair(&Space::even(WIDE)), None);
        assert_eq!(tree.leaf_count(), 2);
    }

    fn axes(node: &Node, out: &mut Vec<SplitAxis>) {
        if let Node::Split {
            axis,
            first,
            second,
            ..
        } = node
        {
            out.push(*axis);
            axes(first, out);
            axes(second, out);
        }
    }

    #[test]
    fn kind_ids_are_unique_and_round_trip() {
        for kind in PaneKind::ALL {
            assert_eq!(PaneKind::from_id(kind.id()), Some(kind));
            assert!(kind.id().chars().all(|c| c.is_ascii_lowercase() || c == '-'));
        }
        let ids: std::collections::HashSet<&str> = PaneKind::ALL.map(PaneKind::id).into();
        assert_eq!(ids.len(), PaneKind::ALL.len());
        assert_eq!(PaneKind::from_id("Notes"), None);
        assert_eq!(PaneKind::from_id(""), None);
        assert!(PaneKind::OPENABLE.iter().all(|kind| PaneKind::ALL.contains(kind)));
    }

    #[test]
    fn restore_keeps_ids_and_falls_back_to_the_first_pane() {
        let (tree, notes, browser, storyboard) = three_panes();
        let restored = PaneTree::restore(tree.root().clone(), storyboard);
        assert_eq!(restored.root(), tree.root());
        assert_eq!(restored.focused(), storyboard);
        assert_eq!(PaneTree::restore(tree.root().clone(), 999).focused(), notes);

        // New ids continue after the largest, never reusing one.
        let mut restored = PaneTree::restore(tree.root().clone(), browser);
        let mut seen = restored.leaf_ids();
        seen.extend(restored.split_ids());
        let fresh = restored.open(PaneKind::Assets, LARGE);
        assert!(seen.iter().all(|id| *id < fresh));
    }

    #[test]
    fn first_open_fills_the_empty_tab() {
        let mut tree = PaneTree::new();
        let id = tree.open(PaneKind::Notes, WIDE);
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.focused(), id);
        assert_eq!(tree.focused_kind(), PaneKind::Notes);
    }

    #[test]
    fn opening_splits_in_half_side_by_side_first() {
        // Changed with the side-by-side rule (2026-12-04): splits used to
        // alternate with the pane's shape (side by side, stacked, side by
        // side), which ends four views as a grid of squares. Now a pane
        // splits side by side while the halves keep their views'
        // comfortable widths.
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, LARGE);
        // 2400 wide: halves of 1200.
        tree.open(PaneKind::Browser, LARGE);
        // The focused Browser, 1200 wide: halves of 600 fit the
        // Storyboard's 520.
        tree.open(PaneKind::Storyboard, LARGE);
        // The focused Storyboard has no room for two 520s; the widest pane,
        // Notes, does.
        tree.open(PaneKind::Assets, LARGE);

        let mut seen = Vec::new();
        axes(tree.root(), &mut seen);
        assert_eq!(seen, vec![SplitAxis::Horizontal; 3]);
        assert_eq!(tree.leaf_count(), 4);
        assert_eq!(tree.focused_kind(), PaneKind::Assets);
        assert_eq!(
            kinds(&tree),
            vec![
                PaneKind::Notes,
                PaneKind::Assets,
                PaneKind::Browser,
                PaneKind::Storyboard
            ]
        );
    }

    #[test]
    fn closing_gives_the_space_to_the_sibling() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        let browser = tree.open(PaneKind::Browser, WIDE);
        assert!(tree.close(browser));
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.focused(), notes);
        assert_eq!(
            tree.root(),
            &Node::Leaf {
                id: notes,
                kind: PaneKind::Notes
            }
        );
    }

    #[test]
    fn closing_the_last_pane_leaves_an_empty_tab() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        assert!(tree.close(notes));
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.focused_kind(), PaneKind::Welcome);
        assert_eq!(tree.blank(), Some(tree.focused()));
    }

    #[test]
    fn closing_an_unknown_pane_changes_nothing() {
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, WIDE);
        assert!(!tree.close(999));
        assert_eq!(tree.leaf_count(), 1);
    }

    #[test]
    fn a_split_never_goes_below_the_minimum_size() {
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, WIDE); // 1200x800
        tree.open(PaneKind::Browser, WIDE); // 600x800 each
        tree.open(PaneKind::Storyboard, WIDE); // Browser and it 600x400
        assert_eq!(tree.leaf_count(), 3);
        // Changed with the side-by-side rule (2026-12-04): the focused
        // Storyboard's halves would be 300 wide or 200 tall, both under the
        // minimum. It used to be reused at once; now the tallest pane with
        // room, Notes (600x800), splits instead.
        let notes = tree.leaf_ids()[0];
        let id = tree.open(PaneKind::Assets, WIDE);
        assert_eq!(tree.leaf_count(), 4);
        assert_eq!(tree.heir(id), Some(notes));
        // Every pane is 600x400 now: none has room, so the focused one is
        // reused.
        let reused = tree.focused();
        assert_eq!(tree.open(PaneKind::Calendar, WIDE), reused);
        assert_eq!(tree.leaf_count(), 4);
        assert_eq!(tree.focused_kind(), PaneKind::Calendar);
    }

    #[test]
    fn pane_count_is_capped() {
        // Big enough that the minimum size never stops a split.
        const HUGE: (f32, f32) = (16000.0, 12000.0);
        let mut tree = PaneTree::new();
        for _ in 0..(MAX_PANES + 3) {
            tree.open(PaneKind::Notes, HUGE);
        }
        assert_eq!(tree.leaf_count(), MAX_PANES);
        // At the cap, opening reuses the focused pane.
        tree.open(PaneKind::Calendar, HUGE);
        assert_eq!(tree.leaf_count(), MAX_PANES);
        assert_eq!(tree.focused_kind(), PaneKind::Calendar);
    }

    #[test]
    fn focus_only_accepts_existing_panes() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        let browser = tree.open(PaneKind::Browser, WIDE);
        assert!(tree.focus(notes));
        assert_eq!(tree.focused(), notes);
        assert!(!tree.focus(12345));
        assert_eq!(tree.focused(), notes);
        assert!(tree.focus(browser));
    }

    #[test]
    fn leaf_and_split_ids_follow_the_tree() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        assert_eq!(tree.leaf_ids(), vec![notes]);
        assert!(tree.split_ids().is_empty());
        let browser = tree.open(PaneKind::Browser, WIDE);
        assert_eq!(tree.leaf_ids(), vec![notes, browser]);
        assert_eq!(tree.split_ids().len(), 1);
    }

    #[test]
    fn take_closes_the_pane_and_returns_its_kind() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        let browser = tree.open(PaneKind::Browser, WIDE);
        assert_eq!(tree.take(browser), Some(PaneKind::Browser));
        assert_eq!(tree.leaf_ids(), vec![notes]);
        assert_eq!(tree.focused(), notes);
        assert_eq!(tree.take(browser), None);
    }

    #[test]
    fn taking_the_last_pane_leaves_an_empty_tab() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        assert_eq!(tree.take(notes), Some(PaneKind::Notes));
        assert_eq!(tree.leaf_count(), 1);
        assert_eq!(tree.focused_kind(), PaneKind::Welcome);
    }

    #[test]
    fn swap_exchanges_kinds_and_focus_follows_the_dragged_pane() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        let browser = tree.open(PaneKind::Browser, WIDE);
        assert!(tree.focus(notes));
        // Notes is dragged onto the browser pane.
        assert!(tree.swap(notes, browser));
        assert_eq!(tree.kind_of(notes), Some(PaneKind::Browser));
        assert_eq!(tree.kind_of(browser), Some(PaneKind::Notes));
        assert_eq!(tree.focused(), browser);
        assert_eq!(tree.focused_kind(), PaneKind::Notes);
        assert_eq!(tree.leaf_ids(), vec![notes, browser]);
    }

    #[test]
    fn swap_with_itself_or_unknown_panes_changes_nothing() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        let browser = tree.open(PaneKind::Browser, WIDE);
        assert!(!tree.swap(notes, notes));
        assert!(!tree.swap(notes, 999));
        assert!(!tree.swap(999, browser));
        assert_eq!(tree.kind_of(notes), Some(PaneKind::Notes));
        assert_eq!(tree.kind_of(browser), Some(PaneKind::Browser));
        assert_eq!(tree.focused(), browser);
    }

    const LARGE: (f32, f32) = (2400.0, 1600.0);

    /// Notes | (Browser | Storyboard), focus on Storyboard. (Before the
    /// side-by-side rule, Browser and Storyboard were stacked; the tests
    /// that use it only need the nesting, which is the same.)
    fn three_panes() -> (PaneTree, u32, u32, u32) {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, LARGE);
        let browser = tree.open(PaneKind::Browser, LARGE);
        let storyboard = tree.open(PaneKind::Storyboard, LARGE);
        (tree, notes, browser, storyboard)
    }

    fn kinds(tree: &PaneTree) -> Vec<PaneKind> {
        tree.leaf_ids()
            .into_iter()
            .filter_map(|id| tree.kind_of(id))
            .collect()
    }

    #[test]
    fn closing_the_focused_pane_focuses_the_first_pane_of_its_sibling() {
        let (mut tree, notes, browser, _) = three_panes();
        assert!(tree.focus(notes));
        // The sibling of Notes is the Browser / Storyboard split.
        assert!(tree.close(notes));
        assert_eq!(tree.focused(), browser);
    }

    #[test]
    fn closing_another_pane_keeps_the_focus() {
        let (mut tree, notes, _, storyboard) = three_panes();
        assert!(tree.close(notes));
        assert_eq!(tree.focused(), storyboard);
    }

    #[test]
    fn the_heir_is_the_pane_that_closing_focuses() {
        let (mut tree, notes, browser, storyboard) = three_panes();
        assert_eq!(tree.heir(notes), Some(browser));
        assert_eq!(tree.heir(storyboard), Some(browser));
        assert_eq!(tree.heir(999), None);
        for pane in [notes, browser, storyboard] {
            let (mut closed, ..) = three_panes();
            assert!(closed.focus(pane));
            let heir = closed.heir(pane);
            assert!(closed.close(pane));
            assert_eq!(heir, Some(closed.focused()));
        }
        // The only pane has none.
        assert!(tree.close(notes) && tree.close(browser));
        assert_eq!(tree.heir(storyboard), None);
    }

    #[test]
    fn ids_are_never_reused() {
        let (mut tree, notes, browser, storyboard) = three_panes();
        let mut seen: Vec<u32> = tree.leaf_ids();
        seen.extend(tree.split_ids());

        assert!(tree.close(browser));
        let assets = tree.open(PaneKind::Assets, LARGE);
        assert!(!seen.contains(&assets));
        seen.push(assets);
        seen.extend(tree.split_ids());

        for id in [notes, storyboard, assets] {
            assert!(tree.take(id).is_some());
        }
        // The fresh empty tab gets a new id too.
        let blank = tree.focused();
        assert_eq!(tree.focused_kind(), PaneKind::Welcome);
        assert!(!seen.contains(&blank));
    }

    #[test]
    fn swap_keeps_the_shape_and_only_moves_kinds() {
        let (mut tree, notes, _, storyboard) = three_panes();
        let (leaves, splits) = (tree.leaf_ids(), tree.split_ids());
        let mut axes_before = Vec::new();
        axes(tree.root(), &mut axes_before);

        assert!(tree.swap(notes, storyboard));
        let mut axes_after = Vec::new();
        axes(tree.root(), &mut axes_after);
        assert_eq!(tree.leaf_ids(), leaves);
        assert_eq!(tree.split_ids(), splits);
        assert_eq!(axes_after, axes_before);
        assert_eq!(
            kinds(&tree),
            vec![PaneKind::Storyboard, PaneKind::Browser, PaneKind::Notes]
        );
    }

    #[test]
    fn open_in_uses_the_real_split_ratio() {
        // 1200x400 split in half: each pane is 600x400; 300 is too narrow
        // and 200 too short.
        const SHORT: (f32, f32) = (1200.0, 400.0);
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, SHORT);
        tree.open(PaneKind::Browser, SHORT);
        let split = tree.split_ids()[0];
        let mut space = Space::even(SHORT);

        // As before the side-by-side rule: with no room at the comfortable
        // widths, a pane still splits at the minimum (`plan`, step 4).
        // Even halves: the focused Browser pane is reused.
        tree.open_in(PaneKind::Assets, &space);
        assert_eq!(tree.leaf_count(), 2);

        // The user dragged Browser to 70% (840 wide): it splits.
        space.ratios.insert(split, 0.3);
        tree.open_in(PaneKind::Calendar, &space);
        assert_eq!(tree.leaf_count(), 3);
    }

    #[test]
    fn a_shrunk_pane_is_reused_instead_of_split() {
        // Notes | Browser in 1400x400, Browser focused.
        const AREA: (f32, f32) = (1400.0, 400.0);
        let build = || {
            let mut tree = PaneTree::new();
            tree.open(PaneKind::Notes, AREA);
            tree.open(PaneKind::Browser, AREA);
            tree
        };

        // At half, 700 wide, it splits (at the minimum width: Assets would
        // like 520, and nothing has room for that or for a stacked split).
        let mut tree = build();
        tree.open_in(PaneKind::Assets, &Space::even(AREA));
        assert_eq!(tree.leaf_count(), 3);

        // Changed with the side-by-side rule (2026-12-04): a pane too small
        // to split no longer means reuse when another pane has room.
        // Shrunk to 560x400, a half would be 280 wide or 200 tall; the
        // Notes pane, 840 wide, splits instead.
        let mut tree = build();
        let mut space = Space::even(AREA);
        space.ratios.insert(tree.split_ids()[0], 0.6);
        tree.open_in(PaneKind::Assets, &space);
        assert_eq!(
            kinds(&tree),
            vec![PaneKind::Notes, PaneKind::Assets, PaneKind::Browser]
        );

        // When no pane has room, the shrunk pane is reused: 1000 wide at
        // the same share, Notes (600) and Browser (400) halve under 320.
        const NARROW: (f32, f32) = (1000.0, 400.0);
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, NARROW);
        tree.open(PaneKind::Browser, NARROW);
        let mut space = Space::even(NARROW);
        space.ratios.insert(tree.split_ids()[0], 0.6);
        tree.open_in(PaneKind::Assets, &space);
        assert_eq!(tree.leaf_count(), 2);
        assert_eq!(tree.focused_kind(), PaneKind::Assets);
    }

    #[test]
    fn bad_ratios_fall_back_to_halves() {
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, LARGE);
        tree.open(PaneKind::Browser, LARGE);
        let split = tree.split_ids()[0];
        for bad in [0.0, 1.0, -2.0, 7.0, f32::NAN] {
            let mut space = Space::even(LARGE);
            space.ratios.insert(split, bad);
            assert_eq!(tree.slots(&space), tree.slots(&Space::even(LARGE)));
        }
    }

    #[test]
    fn the_gap_counts_against_the_minimum_size() {
        // Halves of 325 wide fit 320 without a gap, not with an 8px one.
        // Stacked, halves of 200 tall fit neither way.
        const NARROW: (f32, f32) = (650.0, 400.0);
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, NARROW);
        tree.open(PaneKind::Browser, NARROW);
        assert_eq!(tree.leaf_count(), 2);

        let mut tree = PaneTree::new();
        let space = Space {
            gap: 8.0,
            ..Space::even(NARROW)
        };
        tree.open_in(PaneKind::Notes, &space);
        tree.open_in(PaneKind::Browser, &space);
        assert_eq!(tree.leaf_count(), 1);
    }

    /// Two panes side by side in `area`, with the shell's gap: Notes, and
    /// Browser, which is focused.
    fn notes_beside_browser(area: (f32, f32)) -> (PaneTree, Space) {
        let space = Space {
            gap: crate::ui::GAP,
            ..Space::even(area)
        };
        let mut tree = PaneTree::new();
        tree.open_in(PaneKind::Notes, &space);
        tree.open_in(PaneKind::Browser, &space);
        let mut found = Vec::new();
        axes(tree.root(), &mut found);
        assert_eq!(found, [SplitAxis::Horizontal], "{area:?}");
        (tree, space)
    }

    #[test]
    fn a_pane_too_narrow_to_halve_side_by_side_stacks() {
        // Two panes of 566x540, a little wider than tall: side by side the
        // halves would be 283 wide, stacked they are 270 tall.
        const AREA: (f32, f32) = (1132.0, 540.0);
        let (mut tree, space) = notes_beside_browser(AREA);
        tree.open_in(PaneKind::Storyboard, &space);
        let mut found = Vec::new();
        axes(tree.root(), &mut found);
        assert_eq!(found, [SplitAxis::Horizontal, SplitAxis::Vertical]);
        // Nothing was replaced.
        assert_eq!(
            kinds(&tree),
            vec![PaneKind::Notes, PaneKind::Browser, PaneKind::Storyboard]
        );
        assert_eq!(tree.focused_kind(), PaneKind::Storyboard);

        let (mut tree, space) = notes_beside_browser(AREA);
        let blank = tree.new_tab(&space).unwrap();
        let mut found = Vec::new();
        axes(tree.root(), &mut found);
        assert_eq!(found, [SplitAxis::Horizontal, SplitAxis::Vertical]);
        assert_eq!(
            kinds(&tree),
            vec![PaneKind::Notes, PaneKind::Browser, PaneKind::Welcome]
        );
        assert_eq!(tree.focused(), blank);
    }

    #[test]
    fn a_pane_too_small_both_ways_does_not_split() {
        // Two panes of 566x440: halves of 283 wide, or of 220 tall before
        // the gap is taken off.
        const AREA: (f32, f32) = (1132.0, 440.0);
        let (mut tree, space) = notes_beside_browser(AREA);
        let before = tree.root().clone();
        assert_eq!(tree.new_tab(&space), None);
        assert_eq!(tree.root(), &before);
        let reused = tree.focused();
        assert_eq!(tree.open_in(PaneKind::Storyboard, &space), reused);
        assert_eq!(kinds(&tree), vec![PaneKind::Notes, PaneKind::Storyboard]);

        // Taller than wide and too short to stack: with these minimums such
        // a pane is never wide enough for side by side either.
        const TALL: (f32, f32) = (430.0, 450.0);
        assert_eq!(plan_split(TALL, crate::ui::GAP), (SplitAxis::Vertical, false));
    }

    #[test]
    fn a_split_goes_the_way_of_the_shape_unless_only_the_other_way_fits() {
        for gap in [0.0, crate::ui::GAP, 32.0] {
            for w in 1..=80 {
                for h in 1..=80 {
                    let slot = (w as f32 * 20.0, h as f32 * 20.0);
                    let beside = slot.0 / 2.0 - gap >= MIN_PANE_WIDTH;
                    let stacked = slot.1 / 2.0 - gap >= MIN_PANE_HEIGHT;
                    let wide = slot.0 >= slot.1;
                    let (axis, fits) = plan_split(slot, gap);
                    assert_eq!(fits, beside || stacked, "{slot:?} {gap}");
                    let expected = match (beside, stacked) {
                        (true, false) => SplitAxis::Horizontal,
                        (false, true) => SplitAxis::Vertical,
                        _ if wide => SplitAxis::Horizontal,
                        _ => SplitAxis::Vertical,
                    };
                    assert_eq!(axis, expected, "{slot:?} {gap}");
                }
            }
        }
    }

    #[test]
    fn place_replaces_only_the_empty_tab() {
        let mut tree = PaneTree::new();
        let blank = tree.focused();
        assert_eq!(tree.place(PaneKind::Notes, &Space::even(WIDE)), Some(blank));
        assert_eq!(kinds(&tree), vec![PaneKind::Notes]);
    }

    #[test]
    fn place_splits_the_focused_pane_when_it_fits() {
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, WIDE);
        let id = tree.place(PaneKind::Browser, &Space::even(WIDE)).unwrap();
        assert_eq!(kinds(&tree), vec![PaneKind::Notes, PaneKind::Browser]);
        assert_eq!(tree.focused(), id);
    }

    #[test]
    fn place_splits_the_largest_pane_when_the_focused_one_is_too_small() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE); // 600x800 after the next open
        tree.open(PaneKind::Browser, WIDE);
        tree.open(PaneKind::Storyboard, WIDE); // 600x400, focused, too small
        let space = Space::even(WIDE);

        let id = tree.place(PaneKind::Assets, &space).unwrap();
        assert_eq!(tree.leaf_count(), 4);
        assert_eq!(tree.focused(), id);
        // Notes (600x800) was split, and nothing was replaced.
        assert_eq!(
            kinds(&tree),
            vec![
                PaneKind::Notes,
                PaneKind::Assets,
                PaneKind::Browser,
                PaneKind::Storyboard
            ]
        );
        assert_eq!(tree.leaf_ids()[0], notes);
    }

    #[test]
    fn place_goes_below_the_minimum_rather_than_replace_a_view() {
        const SMALL: (f32, f32) = (500.0, 300.0);
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, SMALL);
        tree.open(PaneKind::Browser, SMALL);
        assert_eq!(tree.leaf_count(), 1, "too small for open to split");

        let space = Space::even(SMALL);
        tree.place(PaneKind::Assets, &space).unwrap();
        // Two equal 250x300 panes, neither fits: the first one splits.
        tree.place(PaneKind::Calendar, &space).unwrap();
        assert_eq!(
            kinds(&tree),
            vec![PaneKind::Browser, PaneKind::Calendar, PaneKind::Assets]
        );
    }

    #[test]
    fn place_refuses_at_the_cap_and_changes_nothing() {
        const HUGE: (f32, f32) = (16000.0, 12000.0);
        let mut tree = PaneTree::new();
        for kind in &PaneKind::OPENABLE[..MAX_PANES] {
            tree.open(*kind, HUGE);
        }
        assert_eq!(tree.leaf_count(), MAX_PANES);
        assert!(!tree.can_place());
        let before = tree.root().clone();
        let focused = tree.focused();
        assert_eq!(tree.place(PaneKind::Converter, &Space::even(HUGE)), None);
        assert_eq!(tree.root(), &before);
        assert_eq!(tree.focused(), focused);
    }

    /// Notes | (Browser / empty tab) in `WIDE`, Notes focused.
    fn with_unfocused_blank() -> (PaneTree, u32, u32) {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        tree.open(PaneKind::Browser, WIDE);
        let blank = tree.new_tab(&Space::even(WIDE)).unwrap();
        assert!(tree.focus(notes));
        (tree, notes, blank)
    }

    #[test]
    fn every_kind_has_a_short_summary_of_its_own() {
        let mut seen = std::collections::HashSet::new();
        for kind in PaneKind::ALL {
            let summary = kind.summary();
            assert!(!summary.is_empty(), "{kind:?}");
            assert!(summary.chars().count() <= 45, "{kind:?}: {summary}");
            assert!(!summary.ends_with('.'), "{kind:?}: {summary}");
            assert!(seen.insert(summary), "{kind:?}: {summary}");
        }
    }

    #[test]
    fn every_kind_is_either_built_or_a_sketch() {
        // Both lists by name, in the order of `ALL`: a new kind has to be
        // put in one of them.
        let (built, sketches): (Vec<PaneKind>, Vec<PaneKind>) =
            PaneKind::ALL.into_iter().partition(|kind| kind.is_built());
        assert_eq!(
            built,
            [
                PaneKind::Welcome,
                PaneKind::Notes,
                PaneKind::Storyboard,
                PaneKind::Browser,
                PaneKind::Social,
                PaneKind::Analytics,
                PaneKind::Assets,
                PaneKind::Calendar,
                PaneKind::PostEditor,
                PaneKind::Converter,
                PaneKind::Preview,
                PaneKind::Clips,
                PaneKind::Guide,
            ]
        );
        assert!(sketches.is_empty(), "{sketches:?}");
    }

    #[test]
    fn a_view_opened_elsewhere_lands_in_the_unfocused_empty_tab() {
        let (mut tree, notes, blank) = with_unfocused_blank();
        assert_eq!(tree.blank(), Some(blank));
        assert_eq!(tree.open(PaneKind::Storyboard, WIDE), blank);
        assert_eq!(tree.focused(), blank);
        assert_eq!(tree.kind_of(blank), Some(PaneKind::Storyboard));
        assert_eq!(tree.kind_of(notes), Some(PaneKind::Notes));
        assert_eq!(tree.leaf_count(), 3);
        assert_eq!(tree.blank(), None);

        // `place` fills it the same way.
        let (mut tree, _, blank) = with_unfocused_blank();
        assert_eq!(tree.place(PaneKind::Assets, &Space::even(WIDE)), Some(blank));
        assert_eq!(tree.focused(), blank);
        assert_eq!(
            kinds(&tree),
            vec![PaneKind::Notes, PaneKind::Browser, PaneKind::Assets]
        );
    }

    #[test]
    fn new_tab_splits_the_focused_pane_and_focuses_the_empty_tab() {
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, WIDE);
        let blank = tree.new_tab(&Space::even(WIDE)).unwrap();
        assert_ne!(blank, notes);
        assert_eq!(tree.focused(), blank);
        assert_eq!(tree.focused_kind(), PaneKind::Welcome);
        assert_eq!(kinds(&tree), vec![PaneKind::Notes, PaneKind::Welcome]);
        let mut found = Vec::new();
        axes(tree.root(), &mut found);
        assert_eq!(found, [SplitAxis::Horizontal]);
    }

    #[test]
    fn new_tab_twice_gives_the_same_pane() {
        let (mut tree, notes, blank) = with_unfocused_blank();
        let before = tree.root().clone();
        assert_eq!(tree.new_tab(&Space::even(WIDE)), Some(blank));
        assert_eq!(tree.new_tab(&Space::even(WIDE)), Some(blank));
        assert_eq!(tree.root(), &before);
        assert_eq!(tree.focused(), blank);
        assert!(tree.focus(notes));
    }

    #[test]
    fn new_tab_splits_the_largest_pane_that_fits() {
        let mut tree = PaneTree::new();
        tree.open(PaneKind::Notes, WIDE); // 600x800 after the next open
        tree.open(PaneKind::Browser, WIDE);
        tree.open(PaneKind::Storyboard, WIDE); // 600x400, focused, too small
        let blank = tree.new_tab(&Space::even(WIDE)).unwrap();
        assert_eq!(tree.focused(), blank);
        assert_eq!(
            kinds(&tree),
            vec![
                PaneKind::Notes,
                PaneKind::Welcome,
                PaneKind::Browser,
                PaneKind::Storyboard
            ]
        );
    }

    #[test]
    fn new_tab_refuses_when_no_pane_can_split() {
        const SMALL: (f32, f32) = (500.0, 300.0);
        let mut tree = PaneTree::new();
        let notes = tree.open(PaneKind::Notes, SMALL);
        let before = tree.root().clone();
        assert_eq!(tree.new_tab(&Space::even(SMALL)), None);
        assert_eq!(tree.root(), &before);
        assert_eq!(tree.focused(), notes);
        // The gap counts too: 700 wide halves to 350, under 320 with 32 off
        // (and 300 tall is too short to stack).
        let gap = Space {
            gap: 32.0,
            ..Space::even((700.0, 300.0))
        };
        assert_eq!(tree.new_tab(&gap), None);
        assert!(tree.new_tab(&Space::even((700.0, 300.0))).is_some());
    }

    #[test]
    fn new_tab_refuses_at_the_cap_and_an_empty_tab_there_is_reused() {
        const HUGE: (f32, f32) = (16000.0, 12000.0);
        let space = Space::even(HUGE);
        let mut tree = PaneTree::new();
        for kind in &PaneKind::OPENABLE[..MAX_PANES] {
            tree.open(*kind, HUGE);
        }
        let (before, focused) = (tree.root().clone(), tree.focused());
        assert_eq!(tree.new_tab(&space), None);
        assert_eq!(tree.root(), &before);
        assert_eq!(tree.focused(), focused);

        // One short of the cap, the empty tab is the last pane there is room
        // for; asking again gives it back, and a view still fits in it.
        let mut tree = PaneTree::new();
        for kind in &PaneKind::OPENABLE[..MAX_PANES - 1] {
            tree.open(*kind, HUGE);
        }
        let blank = tree.new_tab(&space).unwrap();
        assert_eq!(tree.leaf_count(), MAX_PANES);
        assert!(tree.can_place());
        assert!(tree.focus(tree.leaf_ids()[0]));
        assert_eq!(tree.new_tab(&space), Some(blank));
        assert_eq!(tree.place(PaneKind::Converter, &space), Some(blank));
        assert!(!tree.can_place());
        assert_eq!(tree.leaf_count(), MAX_PANES);
    }

    #[test]
    fn show_in_turns_only_the_empty_tab_into_a_view() {
        let (mut tree, notes, blank) = with_unfocused_blank();
        let before = tree.root().clone();
        // A pane that already shows a view, a missing pane, and the empty
        // tab as the view: all refused, nothing changes.
        assert!(!tree.show_in(notes, PaneKind::Assets));
        assert!(!tree.show_in(999, PaneKind::Assets));
        assert!(!tree.show_in(blank, PaneKind::Welcome));
        assert_eq!(tree.root(), &before);
        assert_eq!(tree.focused(), notes);

        assert!(tree.show_in(blank, PaneKind::Calendar));
        assert_eq!(tree.kind_of(blank), Some(PaneKind::Calendar));
        assert_eq!(tree.focused(), blank);
        assert_eq!(tree.blank(), None);
        // Now it shows a view: refused like any other.
        assert!(!tree.show_in(blank, PaneKind::Assets));
    }
}
