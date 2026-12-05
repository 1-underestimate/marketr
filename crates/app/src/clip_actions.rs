//! What can be done to clips in the Clips view: the actions of its row
//! menu (also commands of the registry, so they are in the palette), which
//! of them act on several selected clips, the selection that Ctrl+Click
//! and Shift+Click make, and how a choice of labels changes a note's
//! labels. Pure, tested without a window; `shell/clips` draws and runs
//! them.

/// One thing to do to the selected clips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClipAction {
    OpenNote,
    OpenPage,
    /// The note in Notes, as Markdown source, the cursor where its
    /// frontmatter closes.
    Edit,
    CopyLink,
    CopyAddress,
    /// The quote: a post's text, or what was selected on a page.
    CopyText,
    /// A card of each clip's note on the board open in this section.
    PutOnBoard,
    ShowInFileTree,
    Rename,
    Labels,
    /// To the Recycle Bin, asking first.
    Delete,
}

impl ClipAction {
    /// Every action, in palette order.
    pub const ALL: [ClipAction; 11] = [
        ClipAction::OpenNote,
        ClipAction::OpenPage,
        ClipAction::Edit,
        ClipAction::CopyLink,
        ClipAction::CopyAddress,
        ClipAction::CopyText,
        ClipAction::PutOnBoard,
        ClipAction::ShowInFileTree,
        ClipAction::Rename,
        ClipAction::Labels,
        ClipAction::Delete,
    ];

    /// Stable id, as the registry's: never change one.
    pub fn id(self) -> &'static str {
        match self {
            ClipAction::OpenNote => "clips.open-note",
            ClipAction::OpenPage => "clips.open-page",
            ClipAction::Edit => "clips.edit",
            ClipAction::CopyLink => "clips.copy-link",
            ClipAction::CopyAddress => "clips.copy-address",
            ClipAction::CopyText => "clips.copy-text",
            ClipAction::PutOnBoard => "clips.put-on-board",
            ClipAction::ShowInFileTree => "clips.show-in-file-tree",
            ClipAction::Rename => "clips.rename",
            ClipAction::Labels => "clips.labels",
            ClipAction::Delete => "clips.delete",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            ClipAction::OpenNote => "Open Note",
            ClipAction::OpenPage => "Open Page in Browser",
            ClipAction::Edit => "Edit",
            ClipAction::CopyLink => "Copy Link as Markdown",
            ClipAction::CopyAddress => "Copy Address",
            ClipAction::CopyText => "Copy Text",
            ClipAction::PutOnBoard => "Put on Board",
            ClipAction::ShowInFileTree => "Show in File Tree",
            ClipAction::Rename => "Rename...",
            ClipAction::Labels => "Labels...",
            ClipAction::Delete => "Delete",
        }
    }

    /// Its icon, in the bundled Lucide set.
    pub fn icon(self) -> &'static str {
        match self {
            ClipAction::OpenNote => "icons/file-text.svg",
            ClipAction::OpenPage => "icons/external-link.svg",
            ClipAction::Edit => "icons/pencil-line.svg",
            ClipAction::CopyLink => "icons/link.svg",
            ClipAction::CopyAddress => "icons/clipboard-copy.svg",
            ClipAction::CopyText => "icons/copy.svg",
            ClipAction::PutOnBoard => "icons/layout-dashboard.svg",
            ClipAction::ShowInFileTree => "icons/folder-search.svg",
            ClipAction::Rename => "icons/pencil.svg",
            ClipAction::Labels => "icons/tag.svg",
            ClipAction::Delete => "icons/trash.svg",
        }
    }

    /// The key the Clips list takes for it, as its menu shows it. Only
    /// there (the file tree has F2 and Delete for its own).
    pub fn key_hint(self) -> Option<&'static str> {
        match self {
            ClipAction::OpenNote => Some("Enter"),
            ClipAction::Rename => Some("F2"),
            ClipAction::Delete => Some("Delete"),
            _ => None,
        }
    }

    /// Acts on one clip only (with several selected, it waits).
    pub fn one_only(self) -> bool {
        matches!(
            self,
            ClipAction::OpenNote | ClipAction::OpenPage | ClipAction::Edit | ClipAction::ShowInFileTree | ClipAction::Rename
        )
    }

    /// Why it can not run now, as the menu says it; `None` when it can.
    /// `selected`: how many clips are selected; `board`: a board is open
    /// in this section.
    pub fn unavailable(self, selected: usize, board: bool) -> Option<&'static str> {
        if selected == 0 {
            return Some("Select a clip first.");
        }
        if self.one_only() && selected > 1 {
            return Some("Select one clip for this.");
        }
        if self == ClipAction::PutOnBoard && !board {
            return Some("Open a board in this section first.");
        }
        None
    }
}

/// The row menu, top to bottom; `None` is a separator.
pub const CLIP_MENU: [Option<ClipAction>; 15] = [
    Some(ClipAction::OpenNote),
    Some(ClipAction::OpenPage),
    Some(ClipAction::Edit),
    None,
    Some(ClipAction::CopyLink),
    Some(ClipAction::CopyAddress),
    Some(ClipAction::CopyText),
    None,
    Some(ClipAction::PutOnBoard),
    Some(ClipAction::Labels),
    None,
    Some(ClipAction::ShowInFileTree),
    Some(ClipAction::Rename),
    None,
    Some(ClipAction::Delete),
];

/// The clips selected in a Clips view, by path, and the one a
/// Shift+Click counts from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipSelection {
    paths: Vec<String>,
    anchor: Option<String>,
}

impl ClipSelection {
    #[cfg(test)]
    pub fn paths(&self) -> &[String] {
        &self.paths
    }

    pub fn contains(&self, path: &str) -> bool {
        self.paths.iter().any(|p| p == path)
    }

    pub fn len(&self) -> usize {
        self.paths.len()
    }

    /// The selected clip, when there is exactly one.
    pub fn single(&self) -> Option<&str> {
        match self.paths.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }

    /// `path` alone.
    pub fn only(&mut self, path: &str) {
        self.paths = vec![path.to_owned()];
        self.anchor = Some(path.to_owned());
    }

    /// A click on `path` with Ctrl (`toggle`: in or out of the selection)
    /// or Shift (`range`: every row from the anchor to it, in the order
    /// `shown`), or neither (it alone).
    pub fn click(&mut self, path: &str, shown: &[String], toggle: bool, range: bool) {
        if range {
            let from = self.anchor.as_deref().and_then(|a| shown.iter().position(|p| p == a));
            let to = shown.iter().position(|p| p == path);
            if let (Some(from), Some(to)) = (from, to) {
                let (lo, hi) = (from.min(to), from.max(to));
                self.paths = shown[lo..=hi].to_vec();
                return;
            }
        }
        if toggle {
            if let Some(at) = self.paths.iter().position(|p| p == path) {
                self.paths.remove(at);
            } else {
                self.paths.push(path.to_owned());
            }
            self.anchor = Some(path.to_owned());
            return;
        }
        self.only(path);
    }

    /// The row above or below the last one chosen (arrow keys), alone.
    pub fn step(&mut self, shown: &[String], down: bool) {
        let at = self.anchor.as_deref().and_then(|a| shown.iter().position(|p| p == a));
        let next = match at {
            Some(at) if down => (at + 1).min(shown.len().saturating_sub(1)),
            Some(at) => at.saturating_sub(1),
            None if down => 0,
            None => shown.len().saturating_sub(1),
        };
        if let Some(path) = shown.get(next) {
            let path = path.clone();
            self.only(&path);
        }
    }

    /// Keeps only the clips still listed (after a search, a filter or a
    /// change on disk), in the order `shown`.
    pub fn keep(&mut self, shown: &[String]) {
        self.paths = shown.iter().filter(|p| self.paths.contains(p)).cloned().collect();
        if self.anchor.as_ref().is_some_and(|a| !shown.contains(a)) {
            self.anchor = None;
        }
    }

    /// A clip renamed from `from` to `to` stays selected.
    pub fn renamed(&mut self, from: &str, to: &str) {
        for path in &mut self.paths {
            if path == from {
                *path = to.to_owned();
            }
        }
        if self.anchor.as_deref() == Some(from) {
            self.anchor = Some(to.to_owned());
        }
    }

    pub fn clear(&mut self) {
        self.paths.clear();
        self.anchor = None;
    }
}

/// How a label stands on the selected clips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// Every selected clip has it.
    All,
    /// Some have it: left as it is unless clicked.
    Some,
    None,
}

impl Check {
    /// A click on its box: a mixed one becomes all, all becomes none.
    pub fn next(self) -> Check {
        match self {
            Check::All => Check::None,
            Check::Some | Check::None => Check::All,
        }
    }
}

/// The labels to offer for clips that have `selected` (the labels of each
/// selected clip): every label in use in the folder, then any of theirs
/// not in it, each with how it stands on them.
pub fn label_checks(in_use: &[String], selected: &[Vec<String>]) -> Vec<(String, Check)> {
    let mut labels: Vec<String> = Vec::new();
    for label in in_use.iter().chain(selected.iter().flatten()) {
        if !labels.iter().any(|known| known.eq_ignore_ascii_case(label)) {
            labels.push(label.clone());
        }
    }
    labels
        .into_iter()
        .map(|label| {
            let have = selected.iter().filter(|tags| tags.iter().any(|t| t.eq_ignore_ascii_case(&label))).count();
            let check = if selected.is_empty() || have == 0 {
                Check::None
            } else if have == selected.len() {
                Check::All
            } else {
                Check::Some
            };
            (label, check)
        })
        .collect()
}

/// A note's labels after a choice: `now`, without each label checked off
/// (None), with each checked (All) it lacks added at the end; a mixed one
/// (Some) stays as it is on each note.
pub fn apply_checks(now: &[String], checks: &[(String, Check)]) -> Vec<String> {
    let mut out: Vec<String> = now
        .iter()
        .filter(|tag| {
            !checks.iter().any(|(label, check)| *check == Check::None && label.eq_ignore_ascii_case(tag))
        })
        .cloned()
        .collect();
    for (label, check) in checks {
        if *check == Check::All && !out.iter().any(|tag| tag.eq_ignore_ascii_case(label)) {
            out.push(label.clone());
        }
    }
    out
}

/// What Delete asks: the title, what it means and the button's words.
pub fn delete_question(names: &[String]) -> (String, String, &'static str) {
    let place = crate::tree_model::trash_place();
    match names {
        [one] => (
            "Delete this clip?".to_owned(),
            format!("\u{201c}{one}\u{201d} goes to the {place}, where it can be restored."),
            "Delete",
        ),
        _ => (
            format!("Delete {} clips?", names.len()),
            format!("Their notes go to the {place}, where they can be restored."),
            "Delete All",
        ),
    }
}

/// What several copied texts become on the clipboard: one per line for
/// links and addresses, a blank line between texts.
pub fn joined(parts: &[String], blank_line: bool) -> String {
    parts.join(if blank_line { "\n\n" } else { "\n" })
}

/// The status line after a copy of `count` clips' `what`.
pub fn copied_message(what: &str, count: usize) -> String {
    if count == 1 {
        format!("Copied the {what}.")
    } else {
        format!("Copied the {what} of {count} clips.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|p| p.to_string()).collect()
    }

    #[test]
    fn ids_are_unique_and_every_action_is_in_the_menu_once() {
        let mut ids: Vec<&str> = ClipAction::ALL.iter().map(|a| a.id()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), ClipAction::ALL.len());
        for action in ClipAction::ALL {
            assert_eq!(CLIP_MENU.iter().filter(|e| **e == Some(action)).count(), 1, "{action:?}");
            assert!(action.id().starts_with("clips."));
        }
        assert!(CLIP_MENU.first().unwrap().is_some() && CLIP_MENU.last().unwrap().is_some());
        assert!(CLIP_MENU.windows(2).all(|w| w[0].is_some() || w[1].is_some()));
    }

    #[test]
    fn open_and_rename_wait_for_one_clip_and_the_rest_act_on_all() {
        for action in ClipAction::ALL {
            assert_eq!(action.unavailable(0, true), Some("Select a clip first."));
            let several = action.unavailable(3, true);
            assert_eq!(several.is_some(), action.one_only(), "{action:?}");
        }
        assert!(ClipAction::Rename.one_only() && ClipAction::OpenNote.one_only());
        assert!(!ClipAction::Delete.one_only() && !ClipAction::Labels.one_only());
        assert_eq!(ClipAction::PutOnBoard.unavailable(2, false), Some("Open a board in this section first."));
        assert_eq!(ClipAction::PutOnBoard.unavailable(2, true), None);
    }

    #[test]
    fn ctrl_and_shift_select_several_rows() {
        let shown = paths(&["a", "b", "c", "d", "e"]);
        let mut sel = ClipSelection::default();
        sel.click("b", &shown, false, false);
        assert_eq!(sel.paths(), paths(&["b"]));
        sel.click("d", &shown, false, true);
        assert_eq!(sel.paths(), paths(&["b", "c", "d"]));
        // Shift again counts from the same anchor.
        sel.click("a", &shown, false, true);
        assert_eq!(sel.paths(), paths(&["a", "b"]));
        sel.click("e", &shown, true, false);
        assert_eq!(sel.paths(), paths(&["a", "b", "e"]));
        sel.click("a", &shown, true, false);
        assert_eq!(sel.paths(), paths(&["b", "e"]));
        assert_eq!(sel.single(), None);
        sel.click("c", &shown, false, false);
        assert_eq!(sel.single(), Some("c"));
        sel.step(&shown, true);
        assert_eq!(sel.single(), Some("d"));
        sel.step(&shown, false);
        sel.step(&shown, false);
        assert_eq!(sel.single(), Some("b"));
        // A search that hides a row drops it from the selection.
        sel.click("e", &shown, true, false);
        sel.keep(&paths(&["a", "e"]));
        assert_eq!(sel.paths(), paths(&["e"]));
        sel.renamed("e", "f");
        assert_eq!(sel.paths(), paths(&["f"]));
    }

    #[test]
    fn labels_are_offered_as_they_stand_and_applied_to_each_note() {
        let in_use = paths(&["idea", "competitor"]);
        let selected = vec![paths(&["idea"]), paths(&["idea", "later"])];
        let checks = label_checks(&in_use, &selected);
        assert_eq!(
            checks,
            vec![
                ("idea".to_string(), Check::All),
                ("competitor".to_string(), Check::None),
                ("later".to_string(), Check::Some),
            ]
        );
        assert_eq!(Check::Some.next(), Check::All);
        assert_eq!(Check::All.next(), Check::None);
        // Checked off, a mixed one left, a new one added.
        let chosen = vec![
            ("idea".to_string(), Check::None),
            ("competitor".to_string(), Check::All),
            ("later".to_string(), Check::Some),
        ];
        assert_eq!(apply_checks(&selected[0], &chosen), paths(&["competitor"]));
        assert_eq!(apply_checks(&selected[1], &chosen), paths(&["later", "competitor"]));
    }

    #[test]
    fn the_icons_of_the_view_are_in_the_bundled_set() {
        use gpui_kit::AssetSource as _;
        for path in [
            crate::ui::CLIPS_CHECK_ALL,
            crate::ui::CLIPS_CHECK_SOME,
            crate::ui::CLIPS_CHECK_NONE,
            "icons/arrow-down-wide-narrow.svg",
        ] {
            assert!(crate::assets::Assets.load(path).ok().flatten().is_some(), "no icon at {path}");
        }
    }

    #[test]
    fn delete_asks_with_the_count() {
        let (title, _, ok) = delete_question(&paths(&["2026-12-04 A.md"]));
        assert_eq!((title.as_str(), ok), ("Delete this clip?", "Delete"));
        let (title, text, ok) = delete_question(&paths(&["a", "b", "c"]));
        assert_eq!((title.as_str(), ok), ("Delete 3 clips?", "Delete All"));
        assert!(text.contains(crate::tree_model::trash_place()));
        assert_eq!(joined(&paths(&["x", "y"]), false), "x\ny");
        assert_eq!(copied_message("address", 2), "Copied the address of 2 clips.");
    }
}
