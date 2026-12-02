//! The body of an empty tab: a chooser with one tile per view that works,
//! and under them a quiet chip per view that is still a sketch
//! (`PaneKind::is_built`). A click on either turns the empty tab into that
//! view (`PaneTree::show_in`). Drawn by the shell, since its tiles act on
//! it; sizes live in `ui`.

use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, h_flex, kbd::Kbd, scroll::ScrollableElement as _, v_flex,
};
use gpui_kit::*;

use super::Shell;
use crate::commands::Command;
use crate::panes::PaneKind;
use crate::ui;

impl Shell {
    /// The chooser of the empty tab `pane` of `section`: a heading, then the
    /// views a user can open in two groups, the ones that work and the ones
    /// still a sketch. A group with no views is left out. It scrolls when it
    /// does not fit.
    pub(super) fn render_new_tab(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let (built, sketches): (Vec<PaneKind>, Vec<PaneKind>) =
            PaneKind::OPENABLE.into_iter().partition(|kind| kind.is_built());

        let heading = v_flex()
            .gap(px(ui::NEW_TAB_TITLE_GAP))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("New tab"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child("Choose what to open here."),
            );

        let mut groups = v_flex().w_full().gap(px(ui::NEW_TAB_GROUP_GAP));
        if !built.is_empty() {
            groups = groups.child(self.render_new_tab_tiles(section, pane, &built, cx));
        }
        if !sketches.is_empty() {
            groups = groups.child(self.render_new_tab_sketches(section, pane, &sketches, cx));
        }

        // Centred while it fits; from the top, scrolling, when it does not.
        div()
            .id(SharedString::from(format!("new-tab-{section}-{pane}")))
            .size_full()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .min_h_full()
                    .items_center()
                    .justify_center()
                    .p(px(ui::NEW_TAB_PADDING))
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(ui::NEW_TAB_MAX_WIDTH))
                            .gap(px(ui::NEW_TAB_HEADING_GAP))
                            .child(heading)
                            .child(groups),
                    ),
            )
            .into_any_element()
    }

    /// The views that work: a tile each, in a grid as wide as the pane
    /// allows (up to `ui::NEW_TAB_MAX_COLUMNS`), its rows balanced.
    fn render_new_tab_tiles(
        &self,
        section: u32,
        pane: u32,
        kinds: &[PaneKind],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tiles = kinds.len();
        // From the room last measured; for the widest chooser until then.
        let columns = self
            .chooser_columns
            .get(&(section, pane))
            .copied()
            .unwrap_or_else(|| ui::new_tab_columns(ui::NEW_TAB_MAX_WIDTH, tiles));
        let shell = cx.entity().downgrade();
        let mut grid = div()
            .w_full()
            .grid()
            .grid_cols(columns as u16)
            .gap(px(ui::NEW_TAB_TILE_GAP))
            // Measures the room the tiles have, to fit the columns to it.
            .on_prepaint(move |bounds, _, cx| {
                let fit = ui::new_tab_columns(f32::from(bounds.size.width), tiles);
                let shell = shell.clone();
                // After the frame: this one is being drawn.
                cx.defer(move |cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        if shell.chooser_columns.insert((section, pane), fit) != Some(fit) {
                            cx.notify();
                        }
                    });
                });
            });
        for kind in kinds {
            grid = grid.child(self.render_new_tab_tile(section, pane, *kind, cx));
        }
        grid
    }

    /// The views that do not work yet: a label and a line that say so, then
    /// a chip each in a row that wraps.
    fn render_new_tab_sketches(
        &self,
        section: u32,
        pane: u32,
        kinds: &[PaneKind],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let mut chips = h_flex()
            .w_full()
            .flex_wrap()
            .gap(px(ui::NEW_TAB_CHIP_GAP));
        for kind in kinds {
            chips = chips.child(self.render_new_tab_chip(section, pane, *kind, cx));
        }
        v_flex()
            .w_full()
            .gap(px(ui::NEW_TAB_CHIPS_GAP))
            .child(
                v_flex()
                    .gap(px(ui::NEW_TAB_TITLE_GAP))
                    .text_xs()
                    .text_color(muted)
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Coming later"))
                    .child("Not built yet. Each opens a sketch of the plan."),
            )
            .child(chips)
    }

    /// One chip: the sketch's icon and title in the muted colour. Under the
    /// pointer it takes the hover fill and the normal text colour.
    fn render_new_tab_chip(
        &self,
        section: u32,
        pane: u32,
        kind: PaneKind,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, foreground, border) = (theme.muted_foreground, theme.foreground, theme.border);
        let (hover, pressed) = (theme.secondary, theme.secondary_active);
        h_flex()
            .id(SharedString::from(format!("new-tab-chip-{}", kind.id())))
            .flex_none()
            .gap(px(ui::NEW_TAB_CHIP_ICON_GAP))
            .px(px(ui::NEW_TAB_CHIP_PADDING_X))
            .py(px(ui::NEW_TAB_CHIP_PADDING_Y))
            .rounded(px(ui::PILL_RADIUS))
            .border(px(ui::CARD_BORDER))
            .border_color(border)
            .text_xs()
            .text_color(muted)
            .cursor_pointer()
            .hover(move |style| style.bg(hover).text_color(foreground))
            .active(move |style| style.bg(pressed))
            .on_click(cx.listener(move |this, _, _, cx| this.show_in(section, pane, kind, cx)))
            // No colour of its own: the icon takes the chip's.
            .child(
                Icon::default()
                    .path(kind.icon_path())
                    .flex_none()
                    .w(px(ui::NEW_TAB_CHIP_ICON_SIZE))
                    .h(px(ui::NEW_TAB_CHIP_ICON_SIZE)),
            )
            .child(div().whitespace_nowrap().child(kind.title()))
    }

    /// One tile: the view's icon and the key that opens it, its title, and
    /// a line on what it is for. Quiet at rest (the card with its border);
    /// under the pointer it takes the hover fill and the icon the accent.
    fn render_new_tab_tile(
        &self,
        section: u32,
        pane: u32,
        kind: PaneKind,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, primary, border) = (theme.muted_foreground, theme.primary, theme.border);
        let (hover, pressed) = (theme.secondary, theme.secondary_active);
        let group = SharedString::from(format!("new-tab-tile-{}", kind.id()));
        // Shown as the palette and the tooltips show keys.
        let key = Command::Open(kind)
            .key()
            .and_then(|key| Keystroke::parse(key).ok())
            .map(|stroke| Kbd::new(stroke).outline());

        let top = h_flex()
            .w_full()
            .justify_between()
            .items_start()
            .gap(px(ui::NEW_TAB_TILE_LINE_GAP))
            .child(
                div()
                    .flex_none()
                    .text_color(muted)
                    .group_hover(group.clone(), move |style| style.text_color(primary))
                    .child(
                        Icon::default()
                            .path(kind.icon_path())
                            .w(px(ui::NEW_TAB_ICON_SIZE))
                            .h(px(ui::NEW_TAB_ICON_SIZE)),
                    ),
            )
            .children(key);

        v_flex()
            .id(group.clone())
            .group(group)
            .min_w_0()
            .gap(px(ui::NEW_TAB_TILE_LINE_GAP))
            .p(px(ui::NEW_TAB_TILE_PADDING))
            .rounded(px(ui::NEW_TAB_TILE_RADIUS))
            .border(px(ui::CARD_BORDER))
            .border_color(border)
            .bg(ui::card(cx))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .active(move |style| style.bg(pressed))
            .on_click(cx.listener(move |this, _, _, cx| this.show_in(section, pane, kind, cx)))
            .child(top.pb(px(ui::NEW_TAB_ICON_GAP)))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(kind.title()),
            )
            .child(div().text_xs().text_color(muted).child(kind.summary()))
    }
}
