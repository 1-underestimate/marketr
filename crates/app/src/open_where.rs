//! Where a view goes when the user asks for it, and how many there may be.
//!
//! A view button of the rail (and its key, and the palette's Open command)
//! goes to the view when it is open: in this section the pane used most
//! lately, else another section's. Only when none is open does it open one.
//! Alt+click or a right click on the button, or a drag from it onto a pane,
//! says where instead: here (in place of the pane's view), on one of the
//! pane's sides, or where a new tab would go.
//!
//! Some views are never twice in one section (`is_single`): every way of
//! opening one goes to, or moves, the one there is. A section holds at
//! most `limit` panes (a setting, `DEFAULT_PANE_LIMIT` unless changed);
//! past it a new view is refused with a sentence that says the way out.
//! Panes here show one view each (a Browser pane's tabs are its pages, a
//! Notes pane's its notes), so there is no strip to open a view in
//! instead. Nothing is ever closed for the user: the limits only decide
//! where new things go.
//!
//! Pure data, tested without a window; the shell's side is
//! `shell/open_where.rs`, the tree's `panes/sides.rs`.

use std::collections::{HashMap, HashSet};

use crate::panes::{Blocked, PaneKind, PaneTree, Side, Space};
use crate::sections::Sections;
use crate::tabs::MAX_TABS;

/// Panes a section holds unless the user chose another number.
pub const DEFAULT_PANE_LIMIT: usize = 6;
/// The numbers the Panes per section setting offers.
pub const PANE_LIMITS: [usize; 5] = [4, 5, 6, 7, 8];
/// From this many pages, a Browser pane's strip shows how many it holds.
pub const TAB_COUNT_FROM: usize = 15;

/// The setting as it may be: a number out of range becomes the nearest
/// one in range.
pub fn clamp_limit(limit: usize) -> usize {
    limit.clamp(PANE_LIMITS[0], PANE_LIMITS[PANE_LIMITS.len() - 1])
}

/// Whether a view makes no sense twice in one section: a second would show
/// the same thing. The others (Browser, Notes, Storyboard, Post Draft,
/// Preview, SNS Columns, the empty tab) can be opened again by an explicit
/// choice.
pub fn is_single(kind: PaneKind) -> bool {
    matches!(
        kind,
        PaneKind::Calendar
            | PaneKind::Analytics
            | PaneKind::Clips
            | PaneKind::Assets
            | PaneKind::Guide
            | PaneKind::Converter
    )
}

/// Where a view goes when the user says so, from the rail's menu or the
/// palette, around the focused pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Placement {
    /// In place of the focused pane's view.
    Here,
    /// In a new pane right of the focused one.
    Right,
    /// In a new pane under the focused one.
    Below,
    /// Where a new tab (the empty tab) would go.
    NewTab,
}

impl Placement {
    pub const ALL: [Placement; 4] = [Placement::Here, Placement::Right, Placement::Below, Placement::NewTab];

    /// Stable name, for command ids. Never change one.
    pub fn id(self) -> &'static str {
        match self {
            Placement::Here => "here",
            Placement::Right => "right",
            Placement::Below => "below",
            Placement::NewTab => "new-tab",
        }
    }

    /// The menu's line: what choosing it does. A view that is in this
    /// section already, one of a kind, is moved there rather than opened.
    pub fn label(self, moves: bool) -> &'static str {
        match (self, moves) {
            (Placement::Here, false) => "Open Here",
            (Placement::Here, true) => "Move Here",
            (Placement::Right, false) => "Open to the Right",
            (Placement::Right, true) => "Move to the Right",
            (Placement::Below, false) => "Open Below",
            (Placement::Below, true) => "Move Below",
            (Placement::NewTab, _) => "Open in New Tab",
        }
    }

    /// The palette's line for `title`'s view. Whole sentences, so each can
    /// be put in another language whole.
    pub fn command_title(self, title: &str) -> String {
        match self {
            Placement::Here => format!("Open {title} Here"),
            Placement::Right => format!("Open {title} to the Right"),
            Placement::Below => format!("Open {title} Below"),
            Placement::NewTab => format!("Open {title} in New Tab"),
        }
    }

    /// Where on the focused pane it lands; `None` for a new tab's place.
    pub fn area(self) -> Option<Area> {
        match self {
            Placement::Here => Some(Area::Middle),
            Placement::Right => Some(Area::Side(Side::Right)),
            Placement::Below => Some(Area::Side(Side::Bottom)),
            Placement::NewTab => None,
        }
    }
}

/// Where on a pane a dragged view or tab lands: a side (a new pane there,
/// splitting this one) or the middle (in place of this pane's view).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    Side(Side),
    Middle,
}

/// The area of a pane at `point`, both relative to the pane's card of
/// `size`. Over its tab strip (`strip` tall) is the middle, as a tab
/// dropped among tabs; below it, within `edge` (a share of the body's width
/// or height) of a side is that side, the nearest one where two are near.
pub fn area_at(point: (f32, f32), size: (f32, f32), strip: f32, edge: f32) -> Area {
    let ((x, y), (width, height)) = (point, size);
    let body = height - strip;
    // Written so that NaN and an empty card are the middle.
    if !(width > 0.0 && body > 0.0 && x.is_finite() && y.is_finite()) || y < strip {
        return Area::Middle;
    }
    let (across, down) = (x / width, (y - strip) / body);
    let near = [
        (across, Side::Left),
        (1.0 - across, Side::Right),
        (down, Side::Top),
        (1.0 - down, Side::Bottom),
    ];
    near.into_iter()
        .filter(|(distance, _)| *distance < edge)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Area::Middle, |(_, side)| Area::Side(side))
}

/// Why a view was not put where the user asked. Nothing changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The section is at its limit of this many panes.
    Full(usize),
    /// No room for a pane there that keeps the minimum size.
    TooSmall,
    /// It is there already: the pane shows the view, or a pane would go
    /// beside itself.
    Itself,
    /// One of a kind, and this section has it.
    OnePerSection,
}

impl From<Blocked> for Why {
    fn from(blocked: Blocked) -> Self {
        match blocked {
            Blocked::Full(count) => Why::Full(count),
            Blocked::TooSmall => Why::TooSmall,
            Blocked::Nowhere => Why::Itself,
        }
    }
}

impl Why {
    /// A few words, on a greyed menu line or a drop area that is closed.
    pub fn reason(self) -> String {
        match self {
            Why::Full(limit) => format!("At this section's limit of {limit} panes"),
            Why::TooSmall => "Too small to split".to_string(),
            Why::Itself => "Already here".to_string(),
            Why::OnePerSection => "Open in this section already".to_string(),
        }
    }

    /// What the status bar says for `title`'s view: what is in the way,
    /// then the way out. Whole sentences, short enough for the status bar
    /// (`ui::STATUS_NOTE_MAX_WIDTH`) with the longest title.
    pub fn sentence(self, title: &str) -> String {
        match self {
            Why::Full(limit) => {
                format!("This section is at its limit of {limit} panes. Close one, or use Open Here.")
            }
            Why::TooSmall => format!("No room to split for {title}. Widen the window, or use Open Here."),
            Why::Itself => format!("{title} is here already."),
            Why::OnePerSection => format!("{title} is open in this section already."),
        }
    }
}

/// The sentence when a click went to a view in another section.
pub fn elsewhere_sentence(title: &str, section: &str) -> String {
    format!("{title} is in {section}.")
}

/// The sentence when a pane of a one-of-a-kind view is dropped on a
/// section that has one.
pub fn open_in_sentence(title: &str, section: &str) -> String {
    format!("{title} is open in {section} already.")
}

/// The sentence when New Tab is refused at the limit.
pub fn new_tab_full_sentence(limit: usize) -> String {
    format!("This section is at its limit of {limit} panes. Close one, or raise it in Settings.")
}

/// The question before a Browser pane's pages close because another view
/// takes its place: the title and the line under it.
pub fn replace_question(old: &str, new: &str, pages: usize) -> (String, String) {
    (
        format!("Put {new} in place of {old}?"),
        format!("The pages open in this {old} pane close. Pages: {pages}"),
    )
}

/// When each pane was last focused, to go to the one used most lately.
#[derive(Clone, Debug, Default)]
pub struct Recent {
    clock: u64,
    stamps: HashMap<(u32, u32), u64>,
    last: Option<(u32, u32)>,
}

impl Recent {
    /// The pane (section id, pane id) has the focus now. True when that is
    /// news: another pane had it before.
    pub fn note(&mut self, pane: (u32, u32)) -> bool {
        if self.last == Some(pane) {
            return false;
        }
        self.clock += 1;
        self.stamps.insert(pane, self.clock);
        self.last = Some(pane);
        true
    }

    /// When the pane last had the focus; 0 for never.
    pub fn stamp(&self, pane: (u32, u32)) -> u64 {
        self.stamps.get(&pane).copied().unwrap_or(0)
    }

    /// Forgets the panes for which `keep` says no.
    pub fn retain(&mut self, keep: impl Fn(&(u32, u32)) -> bool) {
        self.stamps.retain(|pane, _| keep(pane));
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.stamps.len()
    }
}

/// Where an open view of a kind is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// The focused pane of this section shows it.
    Focused(u32),
    /// Another pane of this section: the one used most lately.
    Here(u32),
    /// Only another section has it: the position of that section and its
    /// pane, the one used most lately.
    There { index: usize, pane: u32 },
    Nowhere,
}

/// Where a view of `kind` is open. Panes in `closing` (section id, pane
/// id) are on their way out and do not count. Among equals the first in
/// reading order, and the first section, wins.
pub fn find_open(sections: &Sections, kind: PaneKind, recent: &Recent, closing: &HashSet<(u32, u32)>) -> Found {
    let showing = |section: u32, tree: &PaneTree| -> Vec<u32> {
        tree.leaf_ids()
            .into_iter()
            .filter(|pane| tree.kind_of(*pane) == Some(kind) && !closing.contains(&(section, *pane)))
            .collect()
    };
    let active = sections.active();
    let here = showing(active.id, &active.panes);
    if here.contains(&active.panes.focused()) {
        return Found::Focused(active.panes.focused());
    }
    // `max_by_key` keeps the last of equals; reversed, the first.
    if let Some(pane) = here.iter().rev().copied().max_by_key(|pane| recent.stamp((active.id, *pane))) {
        return Found::Here(pane);
    }
    let others: Vec<(usize, u32, u64)> = sections
        .items()
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != sections.active_index())
        .flat_map(|(index, section)| {
            showing(section.id, &section.panes)
                .into_iter()
                .map(move |pane| (index, pane, recent.stamp((section.id, pane))))
        })
        .collect();
    others
        .into_iter()
        .rev()
        .max_by_key(|(_, _, stamp)| *stamp)
        .map_or(Found::Nowhere, |(index, pane, _)| Found::There { index, pane })
}

/// What a plain click on a view's rail button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// The focused pane shows it: nothing changes.
    Stay,
    /// Focus this pane of the section.
    Focus(u32),
    /// Switch to the section at this position and focus its pane.
    Switch { index: usize, pane: u32 },
    /// The focused pane is an empty tab: the view goes in it.
    Fill(u32),
    /// None is open: open one where a new one goes.
    Open,
}

/// What a plain click on `kind`'s rail button does. A focused empty tab
/// was made to pick a view in: the click fills it, unless the view is one
/// of a kind this section has (then it goes to that one).
pub fn on_click(sections: &Sections, kind: PaneKind, recent: &Recent, closing: &HashSet<(u32, u32)>) -> Click {
    let found = find_open(sections, kind, recent, closing);
    let active = sections.active();
    let focused = active.panes.focused();
    let empty_focused =
        active.panes.kind_of(focused) == Some(PaneKind::Welcome) && !closing.contains(&(active.id, focused));
    let single_here = is_single(kind) && matches!(found, Found::Here(_) | Found::Focused(_));
    if empty_focused && !single_here {
        return Click::Fill(focused);
    }
    match found {
        Found::Focused(_) => Click::Stay,
        Found::Here(pane) => Click::Focus(pane),
        Found::There { index, pane } => Click::Switch { index, pane },
        Found::Nowhere => Click::Open,
    }
}

/// What putting a view somewhere does to the section's panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// The two panes trade places (what a tab dropped on a pane does): the
    /// first, the one carried, lands where the second was.
    Swap(u32, u32),
    /// The pane shows the view in place of its own.
    Replace(u32),
    /// A new pane on that side of the pane.
    Insert(u32, Side),
    /// The first pane moves to that side of the second.
    Move(u32, u32, Side),
    /// A new pane where a new tab would go (`PaneTree::open_new`).
    Open,
}

impl Act {
    /// Whether it moves a pane there is rather than opening a view.
    pub fn moves(self) -> bool {
        matches!(self, Act::Swap(..) | Act::Move(..))
    }
}

/// The pane of `tree` other than `except` that shows `kind`, when it is
/// one of a kind: the one a placement moves instead of opening another.
fn single_open(tree: &PaneTree, kind: PaneKind, except: Option<u32>) -> Option<u32> {
    if !is_single(kind) {
        return None;
    }
    tree.leaf_ids()
        .into_iter()
        .find(|pane| Some(*pane) != except && tree.kind_of(*pane) == Some(kind))
}

/// What putting `kind` on `area` of `target` does, with the section at
/// most `limit` panes; a view dragged from the rail and the rail's menu
/// both come here. One of a kind the section has moves there instead (a
/// swap in the middle).
pub fn plan_view(
    tree: &PaneTree,
    kind: PaneKind,
    target: u32,
    area: Area,
    space: &Space,
    limit: usize,
) -> Result<Act, Why> {
    let shown = tree.kind_of(target).ok_or(Why::Itself)?;
    let existing = single_open(tree, kind, Some(target));
    match area {
        Area::Middle if shown == kind => Err(Why::Itself),
        Area::Middle => Ok(existing.map_or(Act::Replace(target), |pane| Act::Swap(pane, target))),
        Area::Side(side) => match existing {
            // One of a kind that this pane shows: beside itself.
            None if is_single(kind) && shown == kind => Err(Why::Itself),
            None => tree
                .room_beside(target, side, space, limit)
                .map(|()| Act::Insert(target, side))
                .map_err(Why::from),
            Some(pane) => tree
                .room_to_move(pane, target, side, space)
                .map(|()| Act::Move(pane, target, side))
                .map_err(Why::from),
        },
    }
}

/// What opening `kind` where a new tab would go does (the menu's Open in
/// New Tab, and a click when none is open).
pub fn plan_new(tree: &PaneTree, kind: PaneKind, space: &Space, limit: usize) -> Result<Act, Why> {
    if single_open(tree, kind, None).is_some() {
        return Err(Why::OnePerSection);
    }
    tree.room_for_new(kind, space, limit).map(|()| Act::Open).map_err(Why::from)
}

/// What dropping the tab of `pane` on `area` of `target` (both of one
/// section) does: in the middle the two trade places, as before; on a side
/// the pane moves there.
pub fn plan_tab(tree: &PaneTree, pane: u32, target: u32, area: Area, space: &Space) -> Result<Act, Why> {
    if pane == target {
        return Err(Why::Itself);
    }
    match area {
        Area::Middle => Ok(Act::Swap(pane, target)),
        Area::Side(side) => tree
            .room_to_move(pane, target, side, space)
            .map(|()| Act::Move(pane, target, side))
            .map_err(Why::from),
    }
}

/// One line of the rail's menu: where, and what it would do or why not.
pub fn menu_line(
    tree: &PaneTree,
    kind: PaneKind,
    placement: Placement,
    space: &Space,
    limit: usize,
) -> Result<Act, Why> {
    match placement.area() {
        Some(area) => plan_view(tree, kind, tree.focused(), area, space, limit),
        None => plan_new(tree, kind, space, limit),
    }
}

/// An address as pages are told apart: cleaned as clips clean it
/// (`app_core::clean_url`: no sign-ins, no tracking, no fragment but an
/// anchor or a time), the scheme and host in lower case, and an empty path
/// as `/` (a browser shows `https://example.com` as `https://example.com/`).
/// Anything but an `http` or `https` address is compared as it is.
fn page_key(url: &str) -> String {
    let (clean, _) = app_core::clean_url(url.trim());
    let Some((scheme, rest)) = clean.split_once("://") else {
        return clean;
    };
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return clean;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, tail) = rest.split_at(end);
    let slash = if tail.starts_with('/') { "" } else { "/" };
    format!("{scheme}://{}{slash}{tail}", host.to_ascii_lowercase())
}

/// Whether two addresses are the same page, as `page_key` tells them.
pub fn same_page(a: &str, b: &str) -> bool {
    let a = page_key(a);
    !a.is_empty() && a == page_key(b)
}

/// What a Browser pane's strip says about how many pages it holds: nothing
/// under `TAB_COUNT_FROM`, then the count against `MAX_TABS`.
pub fn tab_count(pages: usize) -> Option<String> {
    (pages >= TAB_COUNT_FROM).then(|| format!("{pages}/{MAX_TABS}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sections::Sections;
    use crate::ui::GAP;

    const HUGE: (f32, f32) = (16000.0, 12000.0);
    const WIDE: (f32, f32) = (1600.0, 900.0);

    fn space(area: (f32, f32)) -> Space {
        Space {
            gap: GAP,
            ..Space::even(area)
        }
    }

    /// The four default sections (Social, Story, Contents, Research), with
    /// `active` showing.
    fn sections(active: usize) -> Sections {
        let mut sections = Sections::defaults();
        assert!(sections.switch_to(active));
        sections
    }

    fn pane_of(sections: &Sections, index: usize, kind: PaneKind) -> u32 {
        let tree = &sections.items()[index].panes;
        tree.leaf_ids().into_iter().find(|pane| tree.kind_of(*pane) == Some(kind)).unwrap()
    }

    #[test]
    fn go_to_open_finds_none_one_the_latest_or_another_section() {
        let none = HashSet::new();
        let recent = Recent::default();
        // Contents: Asset Library, Post Draft, Content Calendar; the first
        // is focused.
        let sections = sections(2);
        assert_eq!(find_open(&sections, PaneKind::Assets, &recent, &none), Found::Focused(pane_of(&sections, 2, PaneKind::Assets)));
        let calendar = pane_of(&sections, 2, PaneKind::Calendar);
        assert_eq!(find_open(&sections, PaneKind::Calendar, &recent, &none), Found::Here(calendar));
        // None anywhere.
        assert_eq!(find_open(&sections, PaneKind::Clips, &recent, &none), Found::Nowhere);
        // Only in Story (position 1) and Research (3): Notes. Never used, the
        // first section wins; used, the latest.
        assert_eq!(
            find_open(&sections, PaneKind::Notes, &recent, &none),
            Found::There { index: 1, pane: pane_of(&sections, 1, PaneKind::Notes) }
        );
        let mut recent = Recent::default();
        let research = sections.items()[3].id;
        let notes_there = pane_of(&sections, 3, PaneKind::Notes);
        assert!(recent.note((research, notes_there)));
        assert_eq!(
            find_open(&sections, PaneKind::Notes, &recent, &none),
            Found::There { index: 3, pane: notes_there }
        );
        // A closing pane does not count.
        let closing = HashSet::from([(research, notes_there)]);
        assert_eq!(
            find_open(&sections, PaneKind::Notes, &recent, &closing),
            Found::There { index: 1, pane: pane_of(&sections, 1, PaneKind::Notes) }
        );
    }

    #[test]
    fn of_several_in_this_section_the_one_used_last() {
        let room = space(HUGE);
        let mut sections = sections(1);
        let section = sections.active().id;
        let panes = &mut sections.active_mut().panes;
        panes.open_new(PaneKind::Notes, &room, 8).unwrap();
        let board = panes.leaf_ids()[0];
        assert!(panes.focus(board));
        // The two Notes panes in reading order.
        let notes: Vec<u32> = panes.leaf_ids().into_iter().filter(|p| panes.kind_of(*p) == Some(PaneKind::Notes)).collect();
        let (first, second) = (notes[0], notes[1]);
        let none = HashSet::new();
        // Neither used: the first in reading order.
        let mut recent = Recent::default();
        assert_eq!(find_open(&sections, PaneKind::Notes, &recent, &none), Found::Here(first));
        recent.note((section, second));
        recent.note((section, board));
        assert_eq!(find_open(&sections, PaneKind::Notes, &recent, &none), Found::Here(second));
        recent.note((section, first));
        recent.note((section, board));
        assert_eq!(find_open(&sections, PaneKind::Notes, &recent, &none), Found::Here(first));
        // The same pane again is no news.
        assert!(!recent.note((section, board)));
        assert_eq!(recent.len(), 3);
        recent.retain(|pane| pane.1 != first);
        assert_eq!(recent.stamp((section, first)), 0);
    }

    #[test]
    fn a_click_stays_goes_switches_fills_or_opens() {
        let none = HashSet::new();
        let recent = Recent::default();
        let sections = sections(2);
        assert_eq!(on_click(&sections, PaneKind::Assets, &recent, &none), Click::Stay);
        let calendar = pane_of(&sections, 2, PaneKind::Calendar);
        assert_eq!(on_click(&sections, PaneKind::Calendar, &recent, &none), Click::Focus(calendar));
        assert_eq!(
            on_click(&sections, PaneKind::Browser, &recent, &none),
            Click::Switch { index: 3, pane: pane_of(&sections, 3, PaneKind::Browser) }
        );
        assert_eq!(on_click(&sections, PaneKind::Clips, &recent, &none), Click::Open);

        // A focused empty tab takes the view, open elsewhere or not; one of
        // a kind this section has still goes to that one.
        let mut sections = sections;
        let blank = sections.active_mut().panes.new_tab(&space(HUGE)).unwrap();
        assert_eq!(on_click(&sections, PaneKind::Browser, &recent, &none), Click::Fill(blank));
        assert_eq!(on_click(&sections, PaneKind::PostEditor, &recent, &none), Click::Fill(blank));
        assert_eq!(on_click(&sections, PaneKind::Clips, &recent, &none), Click::Fill(blank));
        assert_eq!(on_click(&sections, PaneKind::Calendar, &recent, &none), Click::Focus(calendar));
        // A closing empty tab is not there to fill.
        let section = sections.active().id;
        let closing = HashSet::from([(section, blank)]);
        assert_eq!(on_click(&sections, PaneKind::Clips, &recent, &closing), Click::Open);
    }

    #[test]
    fn the_single_views_are_named() {
        let single: Vec<PaneKind> = PaneKind::ALL.into_iter().filter(|kind| is_single(*kind)).collect();
        assert_eq!(
            single,
            [
                PaneKind::Analytics,
                PaneKind::Assets,
                PaneKind::Calendar,
                PaneKind::Converter,
                PaneKind::Clips,
                PaneKind::Guide,
            ]
        );
    }

    #[test]
    fn one_of_a_kind_is_never_opened_twice_but_moved() {
        let room = space(HUGE);
        // Contents: Asset Library | (Post Draft | Content Calendar).
        let sections = sections(2);
        let tree = &sections.active().panes;
        let assets = pane_of(&sections, 2, PaneKind::Assets);
        let draft = pane_of(&sections, 2, PaneKind::PostEditor);
        let calendar = pane_of(&sections, 2, PaneKind::Calendar);
        // Right of the Asset Library: the Calendar moves there.
        assert_eq!(
            plan_view(tree, PaneKind::Calendar, assets, Area::Side(Side::Right), &room, 6),
            Ok(Act::Move(calendar, assets, Side::Right))
        );
        // In the middle of the Post Draft: the two trade places.
        assert_eq!(plan_view(tree, PaneKind::Calendar, draft, Area::Middle, &room, 6), Ok(Act::Swap(calendar, draft)));
        // On the Calendar itself: nothing to do.
        assert_eq!(plan_view(tree, PaneKind::Calendar, calendar, Area::Middle, &room, 6), Err(Why::Itself));
        assert_eq!(
            plan_view(tree, PaneKind::Calendar, calendar, Area::Side(Side::Left), &room, 6),
            Err(Why::Itself)
        );
        // A new tab's place: never a second one.
        assert_eq!(plan_new(tree, PaneKind::Calendar, &room, 6), Err(Why::OnePerSection));
        // A view used several times opens again where the user says.
        assert_eq!(
            plan_view(tree, PaneKind::PostEditor, assets, Area::Side(Side::Bottom), &room, 6),
            Ok(Act::Insert(assets, Side::Bottom))
        );
        assert_eq!(plan_view(tree, PaneKind::PostEditor, draft, Area::Middle, &room, 6), Err(Why::Itself));
        assert_eq!(plan_view(tree, PaneKind::Notes, draft, Area::Middle, &room, 6), Ok(Act::Replace(draft)));
        assert_eq!(plan_new(tree, PaneKind::PostEditor, &room, 6), Ok(Act::Open));
        assert!(Act::Move(1, 2, Side::Left).moves() && Act::Swap(1, 2).moves());
        assert!(!Act::Replace(1).moves() && !Act::Insert(1, Side::Left).moves() && !Act::Open.moves());
    }

    #[test]
    fn the_soft_limit_refuses_each_new_placement_and_allows_the_rest() {
        let room = space(HUGE);
        let mut tree = PaneTree::new();
        for kind in [PaneKind::Notes, PaneKind::Browser, PaneKind::Storyboard, PaneKind::PostEditor] {
            tree.open_new(kind, &room, 8).unwrap();
        }
        let focused = tree.focused();
        let other = tree.leaf_ids()[0];
        // At four panes with a limit of four.
        for placement in [Placement::Right, Placement::Below, Placement::NewTab] {
            assert_eq!(menu_line(&tree, PaneKind::Clips, placement, &room, 4), Err(Why::Full(4)), "{placement:?}");
        }
        for side in Side::ALL {
            assert_eq!(plan_view(&tree, PaneKind::Clips, other, Area::Side(side), &room, 4), Err(Why::Full(4)));
        }
        // In place of a view: no new pane, so allowed.
        assert_eq!(menu_line(&tree, PaneKind::Clips, Placement::Here, &room, 4), Ok(Act::Replace(focused)));
        // Moving a tab: no new pane either.
        assert_eq!(
            plan_tab(&tree, focused, other, Area::Side(Side::Left), &room),
            Ok(Act::Move(focused, other, Side::Left))
        );
        // At five, each placement is open again.
        for placement in [Placement::Right, Placement::Below, Placement::NewTab] {
            assert!(menu_line(&tree, PaneKind::Clips, placement, &room, 5).is_ok(), "{placement:?}");
        }
        // An empty tab takes a new view at the limit.
        let mut tree = PaneTree::new();
        for kind in [PaneKind::Notes, PaneKind::Browser, PaneKind::Storyboard] {
            tree.open_new(kind, &room, 8).unwrap();
        }
        tree.new_tab(&room).unwrap();
        assert_eq!(plan_new(&tree, PaneKind::Clips, &room, 4), Ok(Act::Open));
    }

    #[test]
    fn the_menu_greys_what_has_no_room() {
        // Notes alone in 640x440: halves would be under the minimum both ways.
        let small = space((640.0, 440.0));
        let mut tree = PaneTree::new();
        tree.open_new(PaneKind::Notes, &small, 6).unwrap();
        assert_eq!(menu_line(&tree, PaneKind::Clips, Placement::Right, &small, 6), Err(Why::TooSmall));
        assert_eq!(menu_line(&tree, PaneKind::Clips, Placement::Below, &small, 6), Err(Why::TooSmall));
        assert_eq!(menu_line(&tree, PaneKind::Clips, Placement::NewTab, &small, 6), Err(Why::TooSmall));
        assert_eq!(menu_line(&tree, PaneKind::Clips, Placement::Here, &small, 6), Ok(Act::Replace(tree.focused())));
        assert_eq!(menu_line(&tree, PaneKind::Notes, Placement::Here, &small, 6), Err(Why::Itself));
        // Every refusal has words for the menu and the status bar, short
        // enough to show whole there with the longest view name.
        let longest = PaneKind::ALL.into_iter().map(PaneKind::title).max_by_key(|title| title.len()).unwrap();
        for why in [Why::Full(6), Why::TooSmall, Why::Itself, Why::OnePerSection] {
            assert!(!why.reason().is_empty());
            let sentence = why.sentence(longest);
            assert!(sentence.ends_with('.'), "{why:?}");
            assert!(sentence.chars().count() <= 80, "{sentence}");
        }
        assert!(new_tab_full_sentence(8).chars().count() <= 90);
        assert!(Why::Full(6).sentence("Notes").starts_with("This section is at its limit of 6 panes."));
        assert!(new_tab_full_sentence(4).contains("limit of 4 panes"));
    }

    #[test]
    fn a_tab_in_the_middle_trades_places_and_on_a_side_moves() {
        let room = space(WIDE);
        let mut tree = PaneTree::new();
        let notes = tree.open_new(PaneKind::Notes, &room, 6).unwrap();
        let browser = tree.open_new(PaneKind::Browser, &room, 6).unwrap();
        assert_eq!(plan_tab(&tree, browser, notes, Area::Middle, &room), Ok(Act::Swap(browser, notes)));
        assert_eq!(plan_tab(&tree, browser, notes, Area::Side(Side::Top), &room), Ok(Act::Move(browser, notes, Side::Top)));
        assert_eq!(plan_tab(&tree, browser, browser, Area::Side(Side::Top), &room), Err(Why::Itself));
        // Too small once moved: 640x440 alone halves under the minimum.
        let small = space((640.0, 440.0));
        assert_eq!(plan_tab(&tree, browser, notes, Area::Side(Side::Left), &small), Err(Why::TooSmall));
    }

    #[test]
    fn each_area_of_a_pane() {
        // A card of 400x334 under a strip of 34: the body is 400x300.
        let size = (400.0, 334.0);
        let at = |x: f32, y: f32| area_at((x, y), size, 34.0, 0.25);
        assert_eq!(at(200.0, 184.0), Area::Middle);
        assert_eq!(at(10.0, 184.0), Area::Side(Side::Left));
        assert_eq!(at(390.0, 184.0), Area::Side(Side::Right));
        assert_eq!(at(200.0, 40.0), Area::Side(Side::Top));
        assert_eq!(at(200.0, 330.0), Area::Side(Side::Bottom));
        // On the strip: the middle, as among the tabs.
        assert_eq!(at(10.0, 10.0), Area::Middle);
        // Near two sides: the nearer, as a share of each.
        assert_eq!(at(20.0, 50.0), Area::Side(Side::Left));
        assert_eq!(at(60.0, 40.0), Area::Side(Side::Top));
        // Just inside the edge share, and just past it.
        assert_eq!(at(99.0, 184.0), Area::Side(Side::Left));
        assert_eq!(at(101.0, 184.0), Area::Middle);
        // Nothing to measure: the middle.
        assert_eq!(area_at((5.0, 5.0), (0.0, 0.0), 34.0, 0.25), Area::Middle);
        assert_eq!(area_at((f32::NAN, 50.0), size, 34.0, 0.25), Area::Middle);
        assert_eq!(area_at((10.0, f32::NAN), size, 34.0, 0.25), Area::Middle);
    }

    #[test]
    fn the_same_page_after_cleaning_is_one_tab() {
        assert!(same_page("https://example.com", "https://example.com/"));
        assert!(same_page("https://Example.COM/a", "HTTPS://example.com/a"));
        assert!(same_page("https://example.com/a?utm_source=x", "https://example.com/a"));
        // A fragment cleaning drops (a text fragment); a plain anchor stays.
        assert!(same_page("https://example.com/a#:~:text=foo", "https://example.com/a"));
        assert!(same_page(" https://example.com/a ", "https://example.com/a"));
        assert!(same_page("https://user:pw@example.com/a", "https://example.com/a"));
        // The page itself still differs.
        assert!(!same_page("https://example.com/a", "https://example.com/b"));
        assert!(!same_page("https://example.com/a?q=1", "https://example.com/a?q=2"));
        assert!(!same_page("https://example.com/A", "https://example.com/a"));
        assert!(!same_page("https://example.com/a#usage", "https://example.com/a#install"));
        assert!(!same_page("http://example.com/", "https://example.com/"));
        // Not a web address: as it is; nothing is no page.
        assert!(same_page("about:blank", "about:blank"));
        assert!(!same_page("", ""));
    }

    #[test]
    fn the_strip_counts_its_pages_only_near_the_cap() {
        assert_eq!(tab_count(1), None);
        assert_eq!(tab_count(TAB_COUNT_FROM - 1), None);
        assert_eq!(tab_count(TAB_COUNT_FROM), Some(format!("{TAB_COUNT_FROM}/{MAX_TABS}")));
        assert_eq!(tab_count(MAX_TABS), Some(format!("{MAX_TABS}/{MAX_TABS}")));
    }

    #[test]
    fn the_limit_setting_stays_in_range() {
        assert_eq!(clamp_limit(0), 4);
        assert_eq!(clamp_limit(6), 6);
        assert_eq!(clamp_limit(99), 8);
        assert!(PANE_LIMITS.contains(&DEFAULT_PANE_LIMIT));
        assert!(PANE_LIMITS.iter().all(|limit| *limit <= crate::panes::MAX_PANES));
    }

    #[test]
    fn every_placement_has_its_words() {
        let ids: HashSet<&str> = Placement::ALL.map(Placement::id).into();
        assert_eq!(ids.len(), Placement::ALL.len());
        assert_eq!(Placement::Right.command_title("Notes"), "Open Notes to the Right");
        assert_eq!(Placement::Here.label(true), "Move Here");
        assert_eq!(Placement::NewTab.area(), None);
        assert_eq!(Placement::Below.area(), Some(Area::Side(Side::Bottom)));
        let (title, line) = replace_question("Browser", "Notes", 3);
        assert_eq!(title, "Put Notes in place of Browser?");
        assert!(line.ends_with("Pages: 3"));
        assert_eq!(elsewhere_sentence("Content Calendar", "Contents"), "Content Calendar is in Contents.");
    }
}
