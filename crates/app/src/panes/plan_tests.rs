//! Tests of where a new pane goes (`PaneTree::plan`): side by side first,
//! each view keeping its comfortable width, then stacked. Kept apart from
//! the tree's other tests so the rule reads as one piece.

use super::*;
use crate::ui::{GAP, WIDE_VIEW_MIN_WIDTH};

/// The owner's maximized window with the file tree hidden: two panes of
/// about 850 by 950 after the first split.
const OWNER: (f32, f32) = (1700.0, 950.0);

fn space(area: (f32, f32)) -> Space {
    Space {
        gap: GAP,
        ..Space::even(area)
    }
}

fn axes(node: &Node, out: &mut Vec<SplitAxis>) {
    if let Node::Split {
        axis, first, second, ..
    } = node
    {
        out.push(*axis);
        axes(first, out);
        axes(second, out);
    }
}

fn cards(tree: &PaneTree, space: &Space) -> Vec<(PaneKind, (f32, f32))> {
    tree.slots(space)
        .into_iter()
        .map(|(id, (w, h))| (tree.kind_of(id).unwrap(), (w - space.gap, h - space.gap)))
        .collect()
}

#[test]
fn the_wide_views_are_named_and_the_rest_read_at_the_minimum() {
    // Both lists by name, in the order of `ALL`: a new kind has to be put
    // in one of them.
    let (wide, reading): (Vec<PaneKind>, Vec<PaneKind>) = PaneKind::ALL
        .into_iter()
        .partition(|kind| kind.comfortable_width() > MIN_PANE_WIDTH);
    assert_eq!(
        wide,
        [
            PaneKind::Storyboard,
            PaneKind::Analytics,
            PaneKind::Assets,
            PaneKind::Calendar,
            PaneKind::Converter,
        ]
    );
    assert_eq!(
        reading,
        [
            PaneKind::Welcome,
            PaneKind::Notes,
            PaneKind::Browser,
            PaneKind::Social,
            PaneKind::PostEditor,
            PaneKind::Preview,
            PaneKind::Clips,
            PaneKind::Guide,
        ]
    );
    assert!(wide.iter().all(|kind| kind.comfortable_width() == WIDE_VIEW_MIN_WIDTH));
    assert!(reading.iter().all(|kind| kind.comfortable_width() == MIN_PANE_WIDTH));
}

#[test]
fn four_reading_views_on_the_owners_window_are_four_columns() {
    let space = space(OWNER);
    let mut tree = PaneTree::new();
    for kind in [PaneKind::Social, PaneKind::Browser, PaneKind::Notes, PaneKind::Clips] {
        tree.open_in(kind, &space);
    }
    let mut found = Vec::new();
    axes(tree.root(), &mut found);
    assert_eq!(found, [SplitAxis::Horizontal; 3], "no stacking: {found:?}");
    // Each 425 wide and the full height, the gap taken off.
    for (kind, card) in cards(&tree, &space) {
        assert_eq!(card, (425.0 - GAP, 950.0 - GAP), "{kind:?}");
    }
    // The fourth went beside the widest pane (the first), its focused
    // neighbour having no room for another column.
    let kinds: Vec<PaneKind> = tree.leaf_ids().iter().filter_map(|id| tree.kind_of(*id)).collect();
    assert_eq!(
        kinds,
        [PaneKind::Social, PaneKind::Clips, PaneKind::Browser, PaneKind::Notes]
    );
    assert_eq!(tree.focused_kind(), PaneKind::Clips);
    assert_eq!(tree.arrangement(), Some(Arrangement::Columns));

    // New Tab, four times, does the same.
    let mut tree = PaneTree::new();
    tree.open_in(PaneKind::Notes, &space);
    for kind in [PaneKind::Browser, PaneKind::Notes, PaneKind::Clips] {
        let blank = tree.new_tab(&space).unwrap();
        assert!(tree.show_in(blank, kind));
    }
    let mut found = Vec::new();
    axes(tree.root(), &mut found);
    assert_eq!(found, [SplitAxis::Horizontal; 3]);
}

#[test]
fn on_a_narrower_slot_two_sit_side_by_side_and_two_stack() {
    // No room for a third column: the old result stands, two by two.
    let space = space((1050.0, 900.0));
    let mut tree = PaneTree::new();
    for kind in [PaneKind::Notes, PaneKind::Browser, PaneKind::Clips, PaneKind::PostEditor] {
        tree.open_in(kind, &space);
    }
    let Node::Split {
        axis, first, second, ..
    } = tree.root()
    else {
        panic!("four panes")
    };
    assert_eq!(*axis, SplitAxis::Horizontal);
    // The third stacks under the focused second; the fourth under the
    // tallest, the first, as the third has no room for a half.
    for (side, kinds) in [
        (first, [PaneKind::Notes, PaneKind::PostEditor]),
        (second, [PaneKind::Browser, PaneKind::Clips]),
    ] {
        let Node::Split {
            axis,
            first: top,
            second: bottom,
            ..
        } = &**side
        else {
            panic!("a column of two")
        };
        assert_eq!(*axis, SplitAxis::Vertical);
        assert_eq!(
            [top.kind_of(top.first_leaf()), bottom.kind_of(bottom.first_leaf())],
            kinds.map(Some)
        );
    }
}

#[test]
fn a_view_that_needs_breadth_is_split_narrower_than_its_width_only_when_nothing_else_fits() {
    // A Calendar 900 wide: halves of 442 would be too narrow for it, so a
    // note goes under it.
    let narrow = space((900.0, 800.0));
    let mut tree = PaneTree::new();
    tree.open_in(PaneKind::Calendar, &narrow);
    tree.open_in(PaneKind::Notes, &narrow);
    let mut found = Vec::new();
    axes(tree.root(), &mut found);
    assert_eq!(found, [SplitAxis::Vertical]);
    // A Calendar arriving beside a note: the same.
    let mut tree = PaneTree::new();
    tree.open_in(PaneKind::Notes, &narrow);
    tree.open_in(PaneKind::Calendar, &narrow);
    let mut found = Vec::new();
    axes(tree.root(), &mut found);
    assert_eq!(found, [SplitAxis::Vertical]);
    // With room for both widths, side by side.
    let wide = space((1200.0, 800.0));
    let mut tree = PaneTree::new();
    tree.open_in(PaneKind::Calendar, &wide);
    tree.open_in(PaneKind::Notes, &wide);
    let mut found = Vec::new();
    axes(tree.root(), &mut found);
    assert_eq!(found, [SplitAxis::Horizontal]);
    // Changed at the merge (2026-12-04): New Tab was refused here. Before
    // the rule it opened beside the Calendar, which is left 442 wide, and
    // the rule must not refuse what opened before: with no room at the
    // comfortable width and none to stack, a pane splits side by side at
    // the minimum (`plan`, step 4).
    let short = space((900.0, 400.0));
    let mut tree = PaneTree::new();
    tree.open_in(PaneKind::Calendar, &short);
    assert!(tree.new_tab(&short).is_some());
    let mut found = Vec::new();
    axes(tree.root(), &mut found);
    assert_eq!(found, [SplitAxis::Horizontal]);
    // Too small even for that: refused, as before.
    let tiny = space((600.0, 400.0));
    let mut tree = PaneTree::new();
    tree.open_in(PaneKind::Calendar, &tiny);
    assert_eq!(tree.new_tab(&tiny), None);
    assert_eq!(tree.leaf_count(), 1);
}

#[test]
fn a_column_goes_beside_the_widest_pane_when_the_focused_one_is_narrow() {
    // Notes | Browser across 1300: the focused Browser has no room for a
    // half, but the Notes pane made wider by hand does. (The rule before
    // stacked the Browser pane.)
    let mut space = space((1300.0, 500.0));
    let mut tree = PaneTree::new();
    tree.open_in(PaneKind::Notes, &space);
    tree.open_in(PaneKind::Browser, &space);
    space.ratios.insert(tree.split_ids()[0], 0.7);
    tree.open_in(PaneKind::Clips, &space);
    let kinds: Vec<PaneKind> = tree.leaf_ids().iter().filter_map(|id| tree.kind_of(*id)).collect();
    assert_eq!(kinds, [PaneKind::Notes, PaneKind::Clips, PaneKind::Browser]);
    assert_eq!(tree.focused_kind(), PaneKind::Clips);
}

/// Whether a pane of `stays` in `slot` splits for `arriving`: side by side
/// keeping both comfortable widths, stacked keeping the minimum height,
/// and side by side keeping only the minimum width (the last resort).
fn admits(slot: (f32, f32), stays: PaneKind, arriving: PaneKind, gap: f32) -> (bool, bool, bool) {
    let half_width = slot.0 / 2.0 - gap;
    let beside = half_width >= stays.comfortable_width() && half_width >= arriving.comfortable_width();
    (beside, slot.1 / 2.0 - gap >= MIN_PANE_HEIGHT, half_width >= MIN_PANE_WIDTH)
}

/// Checks one open: when a pane split, the rule's order and sizes; when
/// none did, that none could, even at the minimum sizes (so nothing is
/// replaced that opened before the rule).
fn check_step(before: &PaneTree, after: &PaneTree, arriving: PaneKind, space: &Space, what: &str) {
    if before.blank().is_some() {
        return;
    }
    let slots = before.slots(space);
    let options: Vec<(u32, (f32, f32), (bool, bool, bool))> = slots
        .iter()
        .map(|(id, slot)| (*id, *slot, admits(*slot, before.kind_of(*id).unwrap(), arriving, space.gap)))
        .collect();
    let any_beside = options.iter().any(|(_, _, (beside, _, _))| *beside);
    let any_stacked = options.iter().any(|(_, _, (_, stacked, _))| *stacked);
    let any_narrow = options.iter().any(|(_, _, (_, _, narrow))| *narrow);
    if after.leaf_count() == before.leaf_count() {
        if before.leaf_count() < MAX_PANES {
            assert!(
                !any_beside && !any_stacked && !any_narrow,
                "{what}: a view was replaced while a pane had room"
            );
        }
        return;
    }
    // The pane that split is the new one's sibling, with its old id.
    let new = after.focused();
    let split = after.heir(new).expect("the new pane has a sibling");
    let (_, slot, (beside, stacked, narrow)) = options
        .iter()
        .copied()
        .find(|(id, _, _)| *id == split)
        .expect("the split pane was there before");
    let mut parent = None;
    find_parent(after.root(), new, &mut parent);
    let focused = options.iter().find(|(id, _, _)| *id == before.focused());
    // The focused pane when `fits` it, else the largest by `length` that
    // `fits`.
    let check_order = |fits: fn(&(bool, bool, bool)) -> bool, length: fn((f32, f32)) -> f32, rule: &str| {
        if focused.is_some_and(|(_, _, admits)| fits(admits)) {
            assert_eq!(split, before.focused(), "{what}: {rule}: the focused pane comes first");
        } else {
            let largest = options
                .iter()
                .filter(|(_, _, admits)| fits(admits))
                .map(|(_, slot, _)| length(*slot))
                .fold(0.0, f32::max);
            assert_eq!(length(slot), largest, "{what}: {rule}: else the largest");
        }
    };
    match parent.expect("the new pane sits in a split") {
        SplitAxis::Horizontal if beside => {
            check_order(|admits| admits.0, |slot| slot.0, "side by side");
        }
        SplitAxis::Horizontal => {
            // The last resort: only when nothing had room otherwise.
            assert!(
                !any_beside && !any_stacked,
                "{what}: a side by side split of {slot:?} left a view too narrow"
            );
            assert!(narrow, "{what}: a side by side split of {slot:?} went under the minimum");
            check_order(|admits| admits.2, |slot| slot.0, "at the minimum");
        }
        SplitAxis::Vertical => {
            assert!(!any_beside, "{what}: stacked while a pane had room for a column");
            assert!(stacked, "{what}: a stacked split of {slot:?} left a pane too short");
            check_order(|admits| admits.1, |slot| slot.1, "stacked");
        }
    }
}

/// Whether New Tab made a pane where the rule before this one did: when
/// some pane's halves kept the minimum size either way.
fn check_new_tab(before: &PaneTree, space: &Space, what: &str) {
    if before.blank().is_some() || before.leaf_count() >= MAX_PANES {
        return;
    }
    let opened_before = before
        .slots(space)
        .into_iter()
        .any(|(_, slot)| plan_split(slot, space.gap).1);
    let mut tree = copy(before);
    assert_eq!(tree.new_tab(space).is_some(), opened_before, "{what}: New Tab");
}

/// The axis of the split right above leaf `target`.
fn find_parent(node: &Node, target: u32, out: &mut Option<SplitAxis>) {
    if let Node::Split {
        axis, first, second, ..
    } = node
    {
        let holds = |child: &Node| matches!(child, Node::Leaf { id, .. } if *id == target);
        if holds(first) || holds(second) {
            *out = Some(*axis);
        }
        find_parent(first, target, out);
        find_parent(second, target, out);
    }
}

fn copy(tree: &PaneTree) -> PaneTree {
    PaneTree::restore(tree.root().clone(), tree.focused())
}

#[test]
fn a_sweep_of_sizes_and_views_never_leaves_a_pane_under_its_width_when_another_way_existed() {
    // Also, since the merge (2026-12-04): nothing is replaced, and New Tab
    // refuses nothing, that opened by a split before the rule.
    let sequences: [&[PaneKind]; 4] = [
        &[PaneKind::Notes, PaneKind::Browser, PaneKind::Social, PaneKind::Clips, PaneKind::PostEditor, PaneKind::Notes, PaneKind::Browser, PaneKind::Clips, PaneKind::Notes],
        &[PaneKind::Calendar, PaneKind::Notes, PaneKind::Storyboard, PaneKind::Browser, PaneKind::Assets, PaneKind::Clips, PaneKind::Converter, PaneKind::Notes, PaneKind::Calendar],
        &[PaneKind::Storyboard, PaneKind::Calendar, PaneKind::Assets, PaneKind::Converter, PaneKind::Analytics, PaneKind::Storyboard, PaneKind::Calendar, PaneKind::Assets, PaneKind::Converter],
        &[PaneKind::Browser, PaneKind::Calendar, PaneKind::Browser, PaneKind::Calendar, PaneKind::Browser, PaneKind::Calendar, PaneKind::Browser, PaneKind::Calendar, PaneKind::Browser],
    ];
    let mut opens = 0;
    for gap in [0.0, GAP] {
        for width in (400..=2600).step_by(110) {
            for height in (300..=1500).step_by(120) {
                let space = Space {
                    gap,
                    ..Space::even((width as f32, height as f32))
                };
                for (n, kinds) in sequences.iter().enumerate() {
                    let mut tree = PaneTree::new();
                    for (step, kind) in kinds.iter().enumerate() {
                        let before = copy(&tree);
                        tree.open_in(*kind, &space);
                        let what = format!("{width}x{height} gap {gap}, list {n} step {step} {kind:?}");
                        check_step(&before, &tree, *kind, &space, &what);
                        check_new_tab(&before, &space, &what);
                        opens += 1;
                    }
                    // `place` never replaces; when it splits by the rule,
                    // the same holds.
                    let mut tree = PaneTree::new();
                    for (step, kind) in kinds.iter().enumerate() {
                        let before = copy(&tree);
                        let plan = before.plan(*kind, &space);
                        if tree.place(*kind, &space).is_none() {
                            assert_eq!(before.leaf_count(), MAX_PANES);
                            continue;
                        }
                        if plan.is_some() {
                            let what = format!("place {width}x{height} gap {gap}, list {n} step {step}");
                            check_step(&before, &tree, *kind, &space, &what);
                        }
                    }
                }
            }
        }
    }
    assert!(opens > 10_000);
}

#[test]
fn a_pair_turns_side_by_side_after_a_close_only_where_both_read_well() {
    // Calendar over Notes, left when a third pane closes.
    let build = || {
        let mut tree = PaneTree::new();
        let tall = Space::even((1000.0, 1600.0));
        tree.open_in(PaneKind::Calendar, &tall);
        tree.open_in(PaneKind::Notes, &tall);
        let third = tree.open_in(PaneKind::Clips, &tall);
        assert!(tree.close(third));
        let mut found = Vec::new();
        axes(tree.root(), &mut found);
        assert_eq!(found, [SplitAxis::Vertical]);
        tree
    };
    // Side by side in 1000 the Calendar would get 492: it stays stacked.
    assert_eq!(build().settle_pair(&space((1000.0, 800.0))), None);
    assert!(build().settle_pair(&space((1200.0, 800.0))).is_some());
    // A layout loaded from the file stays as it was saved.
    let tree = build();
    let mut loaded = PaneTree::restore(tree.root().clone(), tree.focused());
    assert_eq!(loaded.settle_pair(&space((2400.0, 800.0))), None);
}

#[test]
fn the_default_sections_fit_the_first_window() {
    // Built in the startup window's pane area, so no default view starts
    // under its comfortable width there.
    let sections = crate::sections::Sections::defaults();
    let area = crate::ui::initial_pane_area(false);
    for section in sections.items() {
        for (kind, (width, _)) in cards(&section.panes, &space(area)) {
            assert!(width >= kind.comfortable_width(), "{}: {kind:?} is {width}", section.name);
        }
    }
}
