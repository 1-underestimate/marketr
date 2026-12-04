//! What the shell keeps per pane, by (section id, pane id), follows a pane
//! that moves to another section: a pane gets a new id there, so each map
//! that holds its pages, notes or views is given the new key before the
//! next frame drops what no pane has any more. Pure, tested without a
//! window; the shell's parts call these from their own `move_*`.

use std::collections::HashMap;
use std::hash::Hash;

/// A pane's place: section id and pane id.
pub type PaneKey = (u32, u32);

/// Moves what `map` keeps for the pane `from` to the pane `to`. Something
/// kept for `to` before is replaced: a pane that has just taken the view
/// held nothing of its own.
pub fn move_pane<T>(map: &mut HashMap<PaneKey, T>, from: PaneKey, to: PaneKey) {
    if from == to {
        return;
    }
    if let Some(value) = map.remove(&from) {
        map.insert(to, value);
    }
}

/// Moves what `map` keeps for each tab (or column) of the pane `from` to the
/// same tab of the pane `to`.
pub fn move_pane_tabs<T, K: Copy + Eq + Hash>(map: &mut HashMap<(u32, u32, K), T>, from: PaneKey, to: PaneKey) {
    if from == to {
        return;
    }
    let keys: Vec<(u32, u32, K)> = map
        .keys()
        .filter(|key| (key.0, key.1) == from)
        .copied()
        .collect();
    let moved: Vec<_> = keys
        .into_iter()
        .filter_map(|key| Some((key.2, map.remove(&key)?)))
        .collect();
    for (tab, value) in moved {
        map.insert((to.0, to.1, tab), value);
    }
}

/// Where `key` is after the pane `from` moved to `to`: the same tab of the
/// new pane, or itself when it belongs to another pane.
pub fn moved_tab<K>(key: (u32, u32, K), from: PaneKey, to: PaneKey) -> (u32, u32, K) {
    if (key.0, key.1) == from {
        (to.0, to.1, key.2)
    } else {
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_s_value_follows_it_to_its_new_place() {
        let mut map = HashMap::from([((1, 2), "notes"), ((1, 3), "board"), ((4, 2), "other")]);
        move_pane(&mut map, (1, 2), (4, 7));
        assert_eq!(map.get(&(4, 7)), Some(&"notes"));
        assert!(!map.contains_key(&(1, 2)));
        // The others stay where they are, also a pane of the same id in
        // another section.
        assert_eq!(map.get(&(1, 3)), Some(&"board"));
        assert_eq!(map.get(&(4, 2)), Some(&"other"));
        assert_eq!(map.len(), 3);

        // Nothing kept: nothing changes. Onto itself: nothing changes.
        move_pane(&mut map, (9, 9), (1, 3));
        assert_eq!(map.get(&(1, 3)), Some(&"board"));
        move_pane(&mut map, (1, 3), (1, 3));
        assert_eq!(map.get(&(1, 3)), Some(&"board"));
    }

    #[test]
    fn what_a_new_place_held_is_replaced() {
        // The empty tab that took the view had a measured width.
        let mut map = HashMap::from([((1, 2), 300.0), ((4, 1), 80.0)]);
        move_pane(&mut map, (1, 2), (4, 1));
        assert_eq!(map, HashMap::from([((4, 1), 300.0)]));
    }

    #[test]
    fn every_tab_of_a_pane_follows_it_and_keeps_its_id() {
        let mut pages = HashMap::from([
            ((1, 2, 0), "a.example"),
            ((1, 2, 3), "b.example"),
            ((1, 2, 5), "c.example"),
            ((1, 4, 0), "other pane"),
            ((2, 2, 0), "other section"),
        ]);
        move_pane_tabs(&mut pages, (1, 2), (2, 9));
        assert_eq!(pages.get(&(2, 9, 0)), Some(&"a.example"));
        assert_eq!(pages.get(&(2, 9, 3)), Some(&"b.example"));
        assert_eq!(pages.get(&(2, 9, 5)), Some(&"c.example"));
        assert!(pages.keys().all(|key| (key.0, key.1) != (1, 2)));
        assert_eq!(pages.get(&(1, 4, 0)), Some(&"other pane"));
        assert_eq!(pages.get(&(2, 2, 0)), Some(&"other section"));
        assert_eq!(pages.len(), 5);
    }

    #[test]
    fn a_single_tab_key_is_found_at_its_new_place() {
        assert_eq!(moved_tab((1, 2, 7), (1, 2), (3, 4)), (3, 4, 7));
        assert_eq!(moved_tab((1, 5, 7), (1, 2), (3, 4)), (1, 5, 7));
    }
}
