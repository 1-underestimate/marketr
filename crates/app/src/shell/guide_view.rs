//! Guide panes: the pages of the guide compiled into the app
//! (`crate::guide`), listed beside the page that shows (in a chooser over it
//! when the pane is narrow), rendered with the Markdown renderer a note's
//! preview uses.
//!
//! A link to another page opens it here, with Back; a link to a heading
//! scrolls to it; a web address opens in a Browser pane when it is pressed,
//! and nothing loads before that. A link to some other file of the
//! repository is drawn as plain text. The view reads and writes nothing of
//! the user's folder and works with none open.

use std::collections::{HashMap, HashSet};

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    scroll::ScrollableElement as _,
    text::{TextView, TextViewState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use crate::guide::{self, Lang, PAGES, Place};
use crate::panes::PaneKind;
use crate::ui;

/// What a Guide pane asks of the shell.
pub(super) enum GuideEvent {
    /// Open this web address in a Browser pane (the reader pressed it).
    OpenUrl(String),
    /// The reader chose this language; it is remembered.
    Language(Lang),
}

/// A page as one Guide pane shows it, with its place in the page.
struct Entry {
    /// Its position in `PAGES`.
    page: usize,
    /// The language it was asked in; `shown` may be in the other.
    wanted: Lang,
    shown: guide::Shown,
    /// The rendered page. A page keeps its own, so Back finds it as it was
    /// left.
    state: Entity<TextViewState>,
    scroll: ScrollHandle,
    /// A heading to scroll to once the text is laid out.
    heading: Option<String>,
    _observe: Subscription,
}

impl Entry {
    fn new(page: usize, wanted: Lang, heading: Option<String>, cx: &mut Context<GuideView>) -> Entry {
        let shown = guide::shown(&PAGES[page], wanted);
        let state = cx.new(|cx| TextViewState::markdown(&shown.text, cx));
        // The text is parsed off the UI thread; a heading waits for it.
        let observe = cx.observe(&state, |view, _, cx| view.reveal_pending(cx));
        Entry {
            page,
            wanted,
            shown,
            state,
            scroll: ScrollHandle::new(),
            heading,
            _observe: observe,
        }
    }
}

/// One Guide pane: the pages it went through (the last shows), the
/// language it shows them in, and whether it is narrow.
pub(super) struct GuideView {
    lang: Lang,
    history: Vec<Entry>,
    narrow: bool,
}

impl EventEmitter<GuideEvent> for GuideView {}

impl GuideView {
    fn new(lang: Lang, place: Option<Place>, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            lang,
            history: Vec::new(),
            narrow: false,
        };
        match place {
            Some(place) => view.open_place(place, cx),
            None => view.go(0, None, cx),
        }
        view
    }

    /// Opens the page the app sends the reader to from `place`.
    fn open_place(&mut self, place: Place, cx: &mut Context<Self>) {
        let page = place.page();
        let shown = guide::shown(&PAGES[page], self.lang).lang;
        self.go(page, place.heading(shown).map(str::to_string), cx);
    }

    /// Shows `page` in the view's language, at `heading` if one is given.
    /// The page that shows already scrolls there (or to its top) instead.
    fn go(&mut self, page: usize, heading: Option<String>, cx: &mut Context<Self>) {
        if let Some(top) = self.history.last()
            && top.page == page
            && top.wanted == self.lang
        {
            match heading {
                Some(heading) => self.reveal(heading, cx),
                None => top.scroll.set_offset(Point::default()),
            }
            cx.notify();
            return;
        }
        let entry = Entry::new(page, self.lang, heading, cx);
        self.history.push(entry);
        if self.history.len() > guide::HISTORY {
            self.history.remove(0);
        }
        self.reveal_pending(cx);
        cx.notify();
    }

    /// Shows `page` at the heading `heading` names when the view shows the
    /// page in `lang` (the language the heading was found in), else at its
    /// top (Search Everything).
    pub(super) fn show_found(&mut self, page: usize, lang: Lang, heading: Option<String>, cx: &mut Context<Self>) {
        let heading = heading.filter(|_| page < PAGES.len() && guide::shown(&PAGES[page], self.lang).lang == lang);
        if page < PAGES.len() {
            self.go(page, heading, cx);
        }
    }

    /// Back to the page before. One left in the other language comes back
    /// in the one chosen since.
    fn back(&mut self, cx: &mut Context<Self>) {
        if self.history.len() < 2 {
            return;
        }
        self.history.pop();
        let lang = self.lang;
        if let Some(page) = self.history.last().filter(|top| top.wanted != lang).map(|top| top.page) {
            let entry = Entry::new(page, lang, None, cx);
            if let Some(top) = self.history.last_mut() {
                *top = entry;
            }
        }
        cx.notify();
    }

    /// The switch: the page that shows, again in `lang`. The choice is
    /// remembered even when it is the language already showing.
    fn choose(&mut self, lang: Lang, cx: &mut Context<Self>) {
        cx.emit(GuideEvent::Language(lang));
        if self.lang == lang {
            return;
        }
        self.lang = lang;
        if let Some(page) = self.history.last().map(|top| top.page) {
            let entry = Entry::new(page, lang, None, cx);
            if let Some(top) = self.history.last_mut() {
                *top = entry;
            }
        }
        cx.notify();
    }

    /// A link in the page was pressed.
    fn follow(&mut self, url: &str, cx: &mut Context<Self>) {
        match guide::link(url) {
            guide::Link::Page { page, lang, heading } => {
                // A link to the page in the other language is a choice of
                // language, as the switch is.
                if lang != self.lang {
                    self.lang = lang;
                    cx.emit(GuideEvent::Language(lang));
                }
                self.go(page, heading, cx);
            }
            guide::Link::Heading(heading) => self.reveal(heading, cx),
            guide::Link::Web(url) => cx.emit(GuideEvent::OpenUrl(url)),
            guide::Link::Plain => {}
        }
    }

    /// Scrolls the page that shows to `heading`.
    fn reveal(&mut self, heading: String, cx: &mut Context<Self>) {
        if let Some(top) = self.history.last_mut() {
            top.heading = Some(heading);
        }
        self.reveal_pending(cx);
    }

    /// Asks the page that shows to scroll to its waiting heading, once its
    /// text has been parsed. The renderer then scrolls the page through
    /// `on_reveal` until the heading is in sight.
    fn reveal_pending(&mut self, cx: &mut Context<Self>) {
        let Some(top) = self.history.last_mut() else {
            return;
        };
        let Some(heading) = top.heading.clone() else {
            return;
        };
        if top.state.read(cx).rendered_text().source() != top.shown.text {
            return;
        }
        top.heading = None;
        let Some(range) = guide::heading_range(&top.shown.text, &heading) else {
            return;
        };
        top.state.update(cx, |state, cx| {
            if let Some(range) = state.rendered_text().range_for_source(range) {
                let _ = state.reveal_range(range, cx);
            }
        });
    }

    /// The list of pages beside the page.
    fn render_list(&self, current: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, hover, fill, fg) = (theme.muted_foreground, theme.list_hover, theme.secondary, theme.foreground);
        let id = cx.entity_id().as_u64();
        let mut list = v_flex()
            .flex_none()
            .w(px(ui::GUIDE_LIST_WIDTH))
            .h_full()
            .p(px(ui::GUIDE_LIST_PADDING))
            .gap(px(ui::GUIDE_ROW_GAP))
            .border_r(px(ui::HAIRLINE))
            .border_color(theme.border)
            .child(
                div()
                    .px(px(ui::GUIDE_ROW_PADDING_X))
                    .pb(px(ui::GUIDE_LIST_HEADING_GAP))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(PaneKind::Guide.title()),
            );
        for (index, page) in PAGES.iter().enumerate() {
            let on = index == current;
            list = list.child(
                div()
                    .id(SharedString::from(format!("guide-row-{id}-{index}")))
                    .flex_none()
                    .h(px(ui::GUIDE_ROW_HEIGHT))
                    .px(px(ui::GUIDE_ROW_PADDING_X))
                    .flex()
                    .items_center()
                    .rounded(px(ui::ROW_RADIUS))
                    .cursor_pointer()
                    .text_sm()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .map(|row| {
                        if on {
                            row.bg(fill).text_color(fg).font_weight(FontWeight::MEDIUM)
                        } else {
                            row.hover(move |style| style.bg(hover))
                        }
                    })
                    .on_click(cx.listener(move |view, _, _, cx| view.go(index, None, cx)))
                    .child(page.title(self.lang)),
            );
        }
        list.into_any_element()
    }

    /// The bar over the page: in a narrow pane the chooser of pages, then
    /// Back while there is a page to go back to, and the language switch.
    fn render_bar(&self, current: usize, cx: &mut Context<Self>) -> AnyElement {
        let id = cx.entity_id().as_u64() as usize;
        let narrow = self.narrow;
        let chooser = narrow.then(|| {
            let view = cx.entity().downgrade();
            let lang = self.lang;
            // A row, so the button keeps its own width at the left.
            h_flex().flex_1().min_w_0().overflow_hidden().child(
                Button::new(("guide-chooser", id))
                    .ghost()
                    .xsmall()
                    .icon(Icon::default().path("icons/chevrons-up-down.svg"))
                    .label(PAGES[current].title(lang))
                    .tooltip("Choose a page")
                    .dropdown_menu(move |menu, _, _| {
                        PAGES.iter().enumerate().fold(menu, |menu, (index, page)| {
                            let view = view.clone();
                            menu.item(PopupMenuItem::new(page.title(lang)).checked(index == current).on_click(
                                move |_, _, cx| {
                                    let _ = view.update(cx, |view, cx| view.go(index, None, cx));
                                },
                            ))
                        })
                    }),
            )
        });
        let back = (self.history.len() > 1).then(|| {
            let button = Button::new(("guide-back", id))
                .ghost()
                .xsmall()
                .icon(Icon::default().path("icons/chevron-left.svg"))
                .tooltip("Back to the page before")
                .on_click(cx.listener(|view, _, _, cx| view.back(cx)));
            if narrow { button } else { button.label("Back") }
        });
        let lang = self.lang;
        let switch = ButtonGroup::new(("guide-language", id))
            .outline()
            .xsmall()
            .child(Button::new(("guide-language-en", id)).label(Lang::En.label()).selected(lang == Lang::En))
            .child(Button::new(("guide-language-ja", id)).label(Lang::Ja.label()).selected(lang == Lang::Ja))
            .on_click(cx.listener(|view, clicked: &Vec<usize>, _, cx| {
                let lang = if clicked.contains(&1) { Lang::Ja } else { Lang::En };
                view.choose(lang, cx);
            }));
        h_flex()
            .flex_none()
            .w_full()
            .px(px(ui::GUIDE_BAR_PADDING_X))
            .py(px(ui::GUIDE_BAR_PADDING_Y))
            .gap(px(ui::GUIDE_BAR_GAP))
            .items_center()
            .children(chooser)
            .children(back)
            .when(!narrow, |bar| bar.child(div().flex_1()))
            .child(div().flex_none().child(switch))
            .into_any_element()
    }

    /// The page that shows, scrolling, no wider than a note.
    fn render_page(&self, top: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let view = cx.entity().downgrade();
        let handle = top.scroll.clone();
        let reveal = top.scroll.clone();
        let text = TextView::new(&top.state)
            .selectable(true)
            // Only what the view opens looks like a link.
            .link(|link, _| match guide::link(&link.url) {
                guide::Link::Plain => None,
                _ => Some(link.clone()),
            })
            .on_link_click(move |url, _, _, cx| {
                let url = url.to_string();
                let _ = view.update(cx, |view, cx| view.follow(&url, cx));
            })
            // Brings the heading a link names up to the top of the page.
            .on_reveal(move |line, window, _| {
                let (shown, offset, room) = (reveal.bounds(), reveal.offset(), reveal.max_offset());
                let wanted = f32::from(offset.y) - (f32::from(line.top()) - f32::from(shown.top())) + ui::GUIDE_REVEAL_MARGIN;
                let y = wanted.min(0.).max(-f32::from(room.y));
                reveal.set_offset(point(offset.x, px(y)));
                window.refresh();
            });
        let padding = if self.narrow { ui::GUIDE_PAGE_PADDING_X_NARROW } else { ui::GUIDE_PAGE_PADDING_X };
        let note = top.shown.fallback.then(|| {
            div()
                .pb(px(ui::GUIDE_NOTE_GAP))
                .text_xs()
                .text_color(muted)
                .child(guide::fallback_line(top.wanted))
        });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                div()
                    .id(SharedString::from(format!("guide-page-{}", top.state.entity_id())))
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&handle)
                    .child(
                        div()
                            .w_full()
                            .max_w(px(ui::NOTE_MAX_WIDTH))
                            .mx_auto()
                            .px(px(padding))
                            .pb(px(ui::GUIDE_PAGE_PADDING_BOTTOM))
                            .children(note)
                            .child(text),
                    ),
            )
            .vertical_scrollbar(&handle)
            .into_any_element()
    }
}

impl Render for GuideView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(top) = self.history.last() else {
            return div().into_any_element();
        };
        let current = top.page;
        let page = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.render_bar(current, cx))
            .child(self.render_page(top, cx));
        let body = if self.narrow {
            page.into_any_element()
        } else {
            h_flex()
                .size_full()
                .child(self.render_list(current, cx))
                .child(page)
                .into_any_element()
        };
        let view = cx.entity().downgrade();
        div()
            .size_full()
            // Measures the pane, to fit the list beside the page or not.
            .on_prepaint(move |bounds, _, cx| {
                let narrow = f32::from(bounds.size.width) < ui::GUIDE_SIDE_MIN_WIDTH;
                // After the frame: this one is being drawn.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |view, cx| {
                        if view.narrow != narrow {
                            view.narrow = narrow;
                            cx.notify();
                        }
                    });
                });
            })
            .child(body)
            .into_any_element()
    }
}

/// The Guide panes that have been shown, by (section id, pane id).
#[derive(Default)]
pub(super) struct Guides {
    panes: HashMap<(u32, u32), GuidePane>,
    /// Where a Guide pane opens that has no view yet.
    pending: HashMap<(u32, u32), Place>,
}

struct GuidePane {
    view: Entity<GuideView>,
    _events: Subscription,
}

impl Shell {
    /// The guide's language: the reader's choice, else the system's.
    fn guide_lang(&self) -> Lang {
        self.guide_language.unwrap_or_else(guide::system_lang)
    }

    /// Keeps a view in every Guide pane of the active section and drops the
    /// views of panes that are gone. Called at the start of a frame.
    pub(super) fn sync_guides(&mut self, cx: &mut Context<Self>) {
        let live: HashSet<(u32, u32)> = self
            .sections
            .items()
            .iter()
            .flat_map(|section| {
                let id = section.id;
                section
                    .panes
                    .leaf_ids()
                    .into_iter()
                    .filter(move |pane| section.panes.kind_of(*pane) == Some(PaneKind::Guide))
                    .map(move |pane| (id, pane))
            })
            .collect();
        self.guides.panes.retain(|key, _| live.contains(key));
        self.guides.pending.retain(|key, _| live.contains(key));
        let active = self.sections.active();
        let new: Vec<(u32, u32)> = active
            .panes
            .leaf_ids()
            .into_iter()
            .filter(|pane| active.panes.kind_of(*pane) == Some(PaneKind::Guide))
            .map(|pane| (active.id, pane))
            .filter(|key| !self.guides.panes.contains_key(key))
            .collect();
        for key in new {
            let place = self.guides.pending.remove(&key);
            let lang = self.guide_lang();
            let view = cx.new(|cx| GuideView::new(lang, place, cx));
            let events = cx.subscribe(&view, |shell, _, event: &GuideEvent, cx| match event {
                GuideEvent::OpenUrl(url) => shell.open_url(url.clone(), cx),
                GuideEvent::Language(lang) => {
                    shell.guide_language = Some(*lang);
                    cx.notify();
                }
            });
            self.guides.panes.insert(key, GuidePane { view, _events: events });
        }
    }

    /// The body of a Guide pane; `None` before its view exists.
    pub(super) fn guide_view(&self, section: u32, pane: u32) -> Option<AnyElement> {
        let open = self.guides.panes.get(&(section, pane))?;
        Some(open.view.clone().into_any_element())
    }

    /// Two panes swapped what they show: a Guide view goes with its pane,
    /// so its page and its way back stay.
    pub(super) fn swap_guides(&mut self, section: u32, a: u32, b: u32) {
        let first = self.guides.panes.remove(&(section, a));
        let second = self.guides.panes.remove(&(section, b));
        if let Some(pane) = first {
            self.guides.panes.insert((section, b), pane);
        }
        if let Some(pane) = second {
            self.guides.panes.insert((section, a), pane);
        }
    }

    /// Shows the page `page` of the guide at `heading`, a heading found in
    /// `lang`: in the pane `open_guide` shows it in (Search Everything).
    pub(super) fn open_guide_page(&mut self, page: usize, lang: Lang, heading: Option<String>, cx: &mut Context<Self>) {
        self.open_guide(None, cx);
        // A Guide pane opened just now gets its view at once.
        self.sync_guides(cx);
        let active = self.sections.active();
        let key = (active.id, active.panes.focused());
        if let Some(open) = self.guides.panes.get(&key) {
            open.view.update(cx, |view, cx| view.show_found(page, lang, heading, cx));
        }
    }

    /// A pane moved to another section and has a new id there: its Guide
    /// view goes with it, and where a view not made yet is to open.
    pub(super) fn move_guides(&mut self, from: crate::pane_state::PaneKey, to: crate::pane_state::PaneKey) {
        crate::pane_state::move_pane(&mut self.guides.panes, from, to);
        crate::pane_state::move_pane(&mut self.guides.pending, from, to);
    }

    /// Shows the guide: in the active section's Guide pane if it has one,
    /// else in a new pane, placed where a view opens (`Shell::open`). With
    /// a `place`, at the page for it.
    pub(super) fn open_guide(&mut self, place: Option<Place>, cx: &mut Context<Self>) {
        let active = self.sections.active();
        let section = active.id;
        let existing = active
            .panes
            .leaf_ids()
            .into_iter()
            .find(|pane| active.panes.kind_of(*pane) == Some(PaneKind::Guide));
        let pane = match existing {
            Some(pane) => {
                self.sections.active_mut().panes.focus(pane);
                pane
            }
            None => {
                self.open(PaneKind::Guide, cx);
                self.sections.active().panes.focused()
            }
        };
        if let Some(place) = place {
            match self.guides.panes.get(&(section, pane)) {
                Some(open) => open.view.update(cx, |view, cx| view.open_place(place, cx)),
                None => {
                    self.guides.pending.insert((section, pane), place);
                }
            }
        }
        cx.notify();
    }
}
