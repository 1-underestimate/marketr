//! Search Everything: one box, opened by Ctrl+K (or Alt+Space) from
//! anywhere, that finds what is in the open folder and in the app and goes
//! there. Built like the command palette (gpui-kit's command list in an
//! overlay, through `overlays`), wider, with a row of chips under its field
//! that narrows it to one kind; Tab and Shift+Tab step the chips.
//!
//! The search is `crate::search_all`, run off the UI thread. A key typed
//! while one runs makes it stale (`Requests`): it stops, its results are
//! dropped, and the list keeps showing the last ones until the new ones
//! come, so typing never waits. The list draws only the rows in view.
//!
//! It reads only: what was opened lately is kept in memory for this run.

use std::sync::Arc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, IndexPath, Sizable as _, WindowExt as _,
    button::Button,
    command::{Command as CommandList, CommandGroup, CommandItem, CommandState},
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::actions;
use super::index::Index;
use super::overlays;
use crate::commands::{Command, Labels};
use crate::guide::Lang;
use crate::panes::PaneKind;
use crate::search_all::{
    self, CommandEntry, Filter, Found, Hit, OpenEntry, Query, Recent, Requests, Sources, Target,
};
use crate::ui;

/// Key context of the box, for its own keys.
const CONTEXT: &str = "SearchEverything";

actions!(search_everything, [CloseSearch, NextChip, PreviousChip]);

/// Escape closes the box at once, even with text typed; Tab and Shift+Tab
/// step the chips. Bound at the depth of the focused field and after the
/// library's keys, so they win over the field's own (Tab indents there).
pub(super) fn bind_keys(cx: &mut App) {
    let field = Some("SearchEverything > Input");
    cx.bind_keys([
        KeyBinding::new("escape", CloseSearch, field),
        KeyBinding::new("tab", NextChip, field),
        KeyBinding::new("shift-tab", PreviousChip, field),
    ]);
}

/// What the field says while it is empty.
const PLACEHOLDER: &str = "Search notes, clips, posts, files, commands and the guide";

/// The one row shown when nothing matches, besides its quiet line.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Offer {
    /// Search in Notes... with the same words.
    SearchNotes(String),
    /// Open Folder..., when none is open.
    OpenFolder,
}

/// The box's content: the field and the chips over the list.
pub(super) struct SearchBox {
    shell: WeakEntity<Shell>,
    state: Entity<CommandState>,
    input: Entity<InputState>,
    /// The chip chosen with a click or Tab; a leading `>` asks for commands
    /// whatever it is.
    chosen: Filter,
    typed: String,
    /// The newest results, and the query they answer.
    found: Arc<Found>,
    answered: Option<Query>,
    /// What the list was last built from, for the row a confirm names.
    shown: Arc<Found>,
    shown_offer: Option<Offer>,
    requests: Requests,
    /// What a search looks through besides the folder, made when the box
    /// opens.
    commands: Arc<Vec<CommandEntry>>,
    open_things: Arc<Vec<OpenEntry>>,
    lang: Lang,
    /// The notes index, and the change count the results were made at.
    index: Option<Entity<Index>>,
    generation: u64,
    has_folder: bool,
    /// What was opened lately (this run only).
    recent: Recent,
    /// Whether the box is the overlay showing.
    open: bool,
    _index_watch: Option<Subscription>,
    _subscriptions: Vec<Subscription>,
}

impl SearchBox {
    pub(super) fn new(window: &mut Window, shell: WeakEntity<Shell>, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(PLACEHOLDER));
        let subscriptions = vec![cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.typed = input.read(cx).value().to_string();
                this.search(cx);
            }
        })];
        Self {
            shell,
            state: cx.new(|cx| CommandState::new(window, cx)),
            input,
            chosen: Filter::All,
            typed: String::new(),
            found: Arc::default(),
            answered: None,
            shown: Arc::default(),
            shown_offer: None,
            requests: Requests::default(),
            commands: Arc::default(),
            open_things: Arc::default(),
            lang: Lang::En,
            index: None,
            generation: 0,
            has_folder: false,
            recent: Recent::default(),
            open: false,
            _index_watch: None,
            _subscriptions: subscriptions,
        }
    }

    /// Asks for the results of what is typed now, off the UI thread. A
    /// search still running is told to stop; only the newest is shown.
    fn search(&mut self, cx: &mut Context<Self>) {
        let query = Query::new(&self.typed, self.chosen);
        let (serial, cancel) = self.requests.ask();
        let vault = self
            .index
            .as_ref()
            .filter(|_| self.has_folder)
            .map(|index| index.read(cx));
        self.generation = vault.map_or(0, Index::generation);
        let sources = Sources {
            vault: vault.map(Index::shared),
            commands: self.commands.clone(),
            open: self.open_things.clone(),
            recent: self.recent.list(),
            lang: self.lang,
        };
        let task = cx.background_spawn({
            let query = query.clone();
            async move { search_all::run(&sources, &query, &cancel) }
        });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                // A newer key came meanwhile: these are not wanted.
                if !this.requests.is_newest(serial) {
                    return;
                }
                if let Some(found) = found {
                    this.found = Arc::new(found);
                    this.answered = Some(query);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The notes index changed (the folder finished loading, a note was
    /// saved): the search runs again.
    fn index_changed(&mut self, cx: &mut Context<Self>) {
        let now = self.index.as_ref().map_or(0, |index| index.read(cx).generation());
        if self.open && now != self.generation {
            self.search(cx);
        }
    }

    fn choose(&mut self, filter: Filter, window: &mut Window, cx: &mut Context<Self>) {
        // A chip is a choice of its own: a leading `>` gives way to it.
        if let Some(rest) = self.typed.trim_start().strip_prefix('>') {
            let rest = rest.trim_start().to_string();
            self.input.update(cx, |input, cx| input.set_value(rest.clone(), window, cx));
            self.typed = rest;
        }
        self.chosen = filter;
        self.input.update(cx, |input, cx| input.focus(window, cx));
        self.search(cx);
        cx.notify();
    }

    fn step_chip(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let now = Query::new(&self.typed, self.chosen).filter;
        let next = if forward { now.next() } else { now.previous() };
        self.choose(next, window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            self.closed();
            overlays::close_search_box(window, cx);
        }
    }

    /// The box is gone: what runs stops, and the index is not watched.
    fn closed(&mut self) {
        self.open = false;
        self.requests.stop();
        self._index_watch = None;
    }

    /// The row at `path` was chosen (Enter or a click): the box closes and
    /// the shell goes there. A command's row has run its command already.
    fn confirm(&mut self, path: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let hit = self.shown.hit(path.section, path.row).cloned();
        let offer = hit.is_none().then(|| self.shown_offer.clone()).flatten();
        self.close(window, cx);
        let shell = self.shell.clone();
        match (hit, offer) {
            (Some(hit), _) if matches!(hit.target, Target::Command(_)) => {}
            (Some(hit), _) => {
                window.defer(cx, move |window, cx| {
                    let _ = shell.update(cx, |shell, cx| shell.go_to(hit, window, cx));
                });
            }
            (None, Some(Offer::SearchNotes(words))) => {
                window.defer(cx, move |window, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        shell.open_palette_with(overlays::PaletteMode::Search, &words, window, cx)
                    });
                });
            }
            // Its row carries the command.
            (None, Some(Offer::OpenFolder)) | (None, None) => {}
        }
    }

    /// The field, and under it the chips; the chip of `filter` is on.
    fn header(&self, filter: Filter, cx: &mut Context<Self>) -> impl Fn(&CommandState, &mut Window, &mut App) -> AnyElement + 'static {
        let input = self.input.clone();
        let this = cx.weak_entity();
        move |_, _, cx| {
            let theme = cx.theme();
            let (muted, border) = (theme.muted_foreground, theme.border);
            let field = div()
                .flex_none()
                .px(px(ui::SEARCH_PADDING_X))
                .border_b_1()
                .border_color(border)
                .child(
                    Input::new(&input)
                        .prefix(Icon::new(IconName::Search).text_color(muted))
                        .appearance(false)
                        .p_0(),
                );
            let chips = h_flex()
                .flex_none()
                .flex_wrap()
                .gap(px(ui::SEARCH_CHIP_GAP))
                .px(px(ui::SEARCH_PADDING_X))
                .py(px(ui::SEARCH_CHIPS_PADDING_Y))
                .border_b_1()
                .border_color(border)
                .children(Filter::ALL.map(|chip| render_chip(chip, chip == filter, this.clone(), cx)));
            v_flex().child(field).child(chips).into_any_element()
        }
    }
}

/// A chip: its name in a pill. The one that is on has the quiet fill and
/// the normal text colour; the others the muted colour, filled under the
/// pointer.
fn render_chip(filter: Filter, on: bool, this: WeakEntity<SearchBox>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, foreground, border) = (theme.muted_foreground, theme.foreground, theme.border);
    let (fill, pressed) = (theme.secondary, theme.secondary_active);
    div()
        .id(SharedString::from(format!("search-chip-{}", filter.label())))
        .flex_none()
        .px(px(ui::SEARCH_CHIP_PADDING_X))
        .py(px(ui::SEARCH_CHIP_PADDING_Y))
        .rounded(px(ui::PILL_RADIUS))
        .border(px(ui::CARD_BORDER))
        .border_color(border)
        .text_xs()
        .cursor_pointer()
        .map(|chip| if on { chip.bg(fill).text_color(foreground) } else { chip.text_color(muted) })
        .hover(move |style| style.bg(fill).text_color(foreground))
        .active(move |style| style.bg(pressed))
        .on_click(move |_, window, cx| {
            let _ = this.update(cx, |this, cx| this.choose(filter, window, cx));
        })
        .child(filter.label())
        .into_any_element()
}

/// A row: the result's icon, its name and the quieter line under it. A
/// command's row is the palette's: its name and its key.
fn row(hit: &Hit) -> CommandItem {
    if let Target::Command(command) = hit.target {
        return CommandItem::new()
            .label(hit.title.clone())
            .icon(Icon::default().path(command.icon_path()))
            .action(actions::action(command));
    }
    let (title, detail, icon) = (hit.title.clone(), hit.detail.clone(), hit.icon());
    CommandItem::new()
        .label(format!("{title} {detail}"))
        .child(move |_, cx| two_lines(icon, title.clone(), detail.clone(), cx))
}

/// An icon beside a name over a quieter line, each cut short to fit.
fn two_lines(icon: &'static str, title: String, detail: String, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let line = |text: String| div().overflow_hidden().whitespace_nowrap().text_ellipsis().child(text);
    h_flex()
        .w_full()
        .min_w_0()
        .gap(px(ui::SEARCH_ROW_GAP))
        .items_center()
        .child(Icon::default().path(icon).small().flex_none().text_color(muted))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(ui::SEARCH_ROW_LINE_GAP))
                .child(line(title))
                .when(!detail.is_empty(), |lines| lines.child(line(detail).text_xs().text_color(muted))),
        )
        .into_any_element()
}

impl Render for SearchBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = Query::new(&self.typed, self.chosen);
        let found = self.found.clone();
        // Nothing matches what is typed: one quiet line and an offer.
        let settled = self.answered.as_ref() == Some(&query);
        let offer = (settled && !query.is_empty() && found.is_empty()).then(|| {
            if self.has_folder {
                Offer::SearchNotes(query.text.clone())
            } else {
                Offer::OpenFolder
            }
        });
        self.shown = found.clone();
        self.shown_offer = offer.clone();

        let mut list = CommandList::new(&self.state)
            .searchable(false)
            .filterable(false)
            .bordered(false)
            .max_h(px(ui::search_list_height(f32::from(window.viewport_size().height))))
            .header(self.header(query.filter, cx));
        for (group, hits) in &found.groups {
            list = list.group(CommandGroup::new().label(group.label()).items(hits.iter().map(row)));
        }
        match &offer {
            Some(Offer::SearchNotes(words)) => {
                let words = words.clone();
                let line = if query.filter == Filter::All { NO_MATCH } else { NO_MATCH_UNDER_CHIP };
                list = list.group(
                    CommandGroup::new().label(line).item(
                        CommandItem::new()
                            .label(format!("Search in Notes {words}"))
                            .child(move |_, cx| two_lines("icons/search.svg", "Search in Notes...".to_string(), words.clone(), cx)),
                    ),
                );
            }
            Some(Offer::OpenFolder) => {
                list = list.group(
                    CommandGroup::new().label(NO_MATCH_NO_FOLDER).item(
                        CommandItem::new()
                            .label(Command::OpenFolder.title(Labels::default()))
                            .icon(Icon::default().path(Command::OpenFolder.icon_path()))
                            .action(actions::action(Command::OpenFolder)),
                    ),
                );
            }
            None => {}
        }

        // Nothing typed and nothing to show: what can be found, and with no
        // folder, the button that opens one. While a search runs: nothing.
        let (typed, has_folder) = (!query.is_empty(), self.has_folder);
        let this = cx.weak_entity();
        list = list.empty(move |_, _, cx| {
            let muted = cx.theme().muted_foreground;
            let line = if typed {
                ""
            } else if has_folder {
                NOTHING_YET
            } else {
                NO_FOLDER
            };
            let this = this.clone();
            v_flex()
                .items_start()
                .gap(px(ui::SEARCH_CHIPS_PADDING_Y))
                .px(px(ui::SEARCH_PADDING_X))
                .py(px(ui::SEARCH_CHIPS_PADDING_Y))
                .text_sm()
                .text_color(muted)
                .child(line)
                .when(!typed && !has_folder, |empty| {
                    empty.child(
                        Button::new("search-open-folder")
                            .outline()
                            .small()
                            .label(Command::OpenFolder.title(Labels::default()))
                            .on_click(move |_, window, cx| {
                                let _ = this.update(cx, |this, cx| this.close(window, cx));
                                window.dispatch_action(actions::action(Command::OpenFolder), cx);
                            }),
                    )
                })
        });
        let confirmed = cx.weak_entity();
        list = list.on_confirm(move |path, window, cx| {
            let _ = confirmed.update(cx, |this, cx| this.confirm(path, window, cx));
        });

        div()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &CloseSearch, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &NextChip, window, cx| this.step_chip(true, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousChip, window, cx| this.step_chip(false, window, cx)))
            .child(list)
    }
}

/// The quiet line over the offer when nothing matches.
const NO_MATCH: &str = "Nothing in the folder or the app matches this.";
const NO_MATCH_UNDER_CHIP: &str = "Nothing of this kind matches. Tab shows the other kinds.";
const NO_MATCH_NO_FOLDER: &str = "Nothing in the app matches this. Open a folder to search its notes and files too.";
/// The line while nothing is typed and nothing was opened yet.
const NOTHING_YET: &str = "Type to find a note, a clip, a post, a file, a command or a guide page.";
const NO_FOLDER: &str = "Type to find a command or a guide page. Open a folder to search its notes and files too.";

impl Shell {
    /// Ctrl+K: opens Search Everything, empty, over whatever shows; closes
    /// it when it shows already.
    pub(super) fn open_search_everything(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = self.search_box.clone();
        if search.read(cx).open && window.has_active_dialog(cx) {
            search.update(cx, |search, cx| search.close(window, cx));
            return;
        }
        // One box at a time.
        self.close_palette(window, cx);

        // What it looks through besides the folder, as things are now.
        let names: Vec<String> = self.sections.items().iter().map(|section| section.name.clone()).collect();
        let labels = Labels {
            nav_expanded: self.nav.is_expanded(),
            section_names: &names,
        };
        let commands: Vec<CommandEntry> = Command::palette(names.len())
            .into_iter()
            .filter(|command| *command != Command::SearchEverything)
            .map(|command| CommandEntry::new(command, command.palette_label(labels)))
            .collect();
        let open_things = self.open_things(cx);
        let (index, lang) = (self.index.clone(), self.guide_language.unwrap_or_else(crate::guide::system_lang));
        let has_folder = self.file_tree.read(cx).folder().is_some();
        let input = search.read(cx).input.clone();
        search.update(cx, |search, cx| {
            search.open = true;
            search.chosen = Filter::All;
            search.typed.clear();
            // Not the last opening's results, even for the moment before
            // the first search answers.
            search.found = Arc::default();
            search.answered = None;
            search.commands = Arc::new(commands);
            search.open_things = Arc::new(open_things);
            search.lang = lang;
            search.has_folder = has_folder;
            search._index_watch = Some(cx.observe(&index, |search, _, cx| search.index_changed(cx)));
            search.index = Some(index);
            search.input.update(cx, |input, cx| input.set_value("", window, cx));
            search.search(cx);
        });
        let closed = search.downgrade();
        overlays::open_search_box(
            search.into(),
            move |window, cx| input.update(cx, |input, cx| input.focus(window, cx)),
            move |cx| {
                let _ = closed.update(cx, |search, _| search.closed());
            },
            window,
            cx,
        );
    }

    /// Closes Search Everything if it shows.
    pub(super) fn close_search_everything(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_box.update(cx, |search, cx| {
            if search.open && window.has_active_dialog(cx) {
                search.close(window, cx);
            }
        });
    }

    /// The sections, and the pages open in Browser tabs, as they are now.
    fn open_things(&self, cx: &App) -> Vec<OpenEntry> {
        let mut things = Vec::new();
        for section in self.sections.items() {
            things.push(OpenEntry::Section {
                id: section.id,
                name: section.name.clone(),
            });
        }
        for section in self.sections.items() {
            for pane in section.panes.leaf_ids() {
                if section.panes.kind_of(pane) != Some(PaneKind::Browser) {
                    continue;
                }
                for tab in self.browser_tabs(section.id, pane, cx).unwrap_or_default() {
                    let url = self.page_url(section.id, pane, tab.id, cx);
                    things.push(OpenEntry::Page {
                        section: section.id,
                        pane,
                        tab: tab.id,
                        title: tab.title.to_string(),
                        url,
                    });
                }
            }
        }
        things
    }

    #[cfg(windows)]
    fn page_url(&self, section: u32, pane: u32, tab: usize, cx: &App) -> String {
        self.web
            .page((section, pane, tab))
            .map(|page| page.read(cx).url().to_string())
            .unwrap_or_default()
    }

    #[cfg(not(windows))]
    fn page_url(&self, _section: u32, _pane: u32, _tab: usize, _cx: &App) -> String {
        String::new()
    }

    /// A file of the folder was opened (from the tree, a link, the box):
    /// Search Everything lists it among the things opened lately.
    pub(super) fn remember_opened(&mut self, rel: &str, cx: &mut Context<Self>) {
        let hit = search_all::opened_file(self.index.read(cx).vault(), rel);
        if let Some(hit) = hit {
            self.search_box.update(cx, |search, _| search.recent.opened(hit));
        }
    }

    /// Whether what `target` leads to is still there now: a file still in
    /// the index (which follows renames, the trash and the disk), a section
    /// still open, a page still in its tab.
    fn still_there(&self, target: &Target, cx: &App) -> bool {
        match *target {
            Target::Section { id } => self.sections.index_of(id).is_some(),
            Target::Page { section, pane, tab } => {
                self.sections.index_of(section).is_some()
                    && self
                        .browser_tabs(section, pane, cx)
                        .is_some_and(|tabs| tabs.iter().any(|open| open.id == tab))
            }
            _ => search_all::in_folder(self.index.read(cx).vault(), target),
        }
    }

    /// Goes where a result of Search Everything leads, where a view would
    /// open it today. One that has gone since the search says so in the
    /// status bar and opens nothing (no empty note, no new board).
    fn go_to(&mut self, hit: Hit, window: &mut Window, cx: &mut Context<Self>) {
        if !self.still_there(&hit.target, cx) {
            let line = search_all::gone_sentence(&hit.target);
            self.show_status(line, cx);
            self.log_info(line, cx);
            return;
        }
        match hit.target.clone() {
            Target::Note { path, line } => {
                self.open_file(path.clone(), window, cx);
                if let Some(line) = line {
                    self.reveal_note_line(&path, line, window, cx);
                }
            }
            // As a row of the Clips view opens it: its note.
            Target::Clip { path } | Target::File { path } => self.open_file(path, window, cx),
            Target::Post { path } => {
                self.open_post(&path, window, cx);
                self.search_box.update(cx, |search, _| search.recent.opened(hit));
            }
            Target::Board { name } => {
                self.show_board_named(name, window, cx);
                self.search_box.update(cx, |search, _| search.recent.opened(hit));
            }
            Target::Command(command) => self.run(command, window, cx),
            Target::Guide { page, lang, heading } => {
                self.open_guide_page(page, lang, heading, cx);
                self.search_box.update(cx, |search, _| search.recent.opened(hit));
            }
            Target::Section { id } => {
                if let Some(index) = self.sections.index_of(id) {
                    self.switch_section(index, cx);
                }
            }
            Target::Page { section, pane, tab } => {
                let Some(index) = self.sections.index_of(section) else {
                    return;
                };
                self.switch_section(index, cx);
                self.sections.active_mut().panes.focus(pane);
                self.activate_browser_tab(section, pane, tab, cx);
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` also exports GPUI's `test` attribute; keep the built-in one.
    use core::prelude::v1::test;

    #[test]
    fn the_box_fits_the_smallest_window_and_grows_in_a_tall_one() {
        let smallest = ui::search_list_height(ui::WINDOW_MIN_HEIGHT);
        assert!(ui::palette_top() + ui::SEARCH_HEADER_HEIGHT + smallest < ui::WINDOW_MIN_HEIGHT);
        assert!(smallest >= ui::SEARCH_LIST_MIN_HEIGHT);
        assert_eq!(ui::search_list_height(ui::WINDOW_HEIGHT), ui::SEARCH_LIST_MAX_HEIGHT);
        assert_eq!(ui::search_list_height(0.), ui::SEARCH_LIST_MIN_HEIGHT);
        assert!(ui::SEARCH_WIDTH < ui::WINDOW_MIN_WIDTH);
        assert!(ui::SEARCH_WIDTH > ui::PALETTE_WIDTH);
    }

    #[test]
    fn its_keys_and_context_parse() {
        assert!(KeyBindingContextPredicate::parse("SearchEverything > Input").is_ok());
        for key in ["escape", "tab", "shift-tab"] {
            assert!(Keystroke::parse(key).is_ok());
        }
        assert!(!PLACEHOLDER.is_empty() && !NO_MATCH.is_empty() && !NO_FOLDER.is_empty());
    }
}
