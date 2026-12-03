//! The docks on screen: a rounded card per shown dock, with its panel tabs,
//! a hide button and the active panel's placeholder, and the drag on its
//! inner edge that resizes it. The model is `crate::docks`.

use gpui_kit::base::resize_handle;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::actions;
use crate::commands::Command;
use crate::docks::{self, DockSide, PanelSpec};
use crate::ui;
use crate::views;

/// What the pointer carries while a dock's edge is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DockDrag(pub(super) DockSide);

/// Nothing follows the pointer while a dock edge is dragged: the edge itself
/// moves.
struct DockDragGhost;

impl Render for DockDragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl Shell {
    /// The length a dock can use in a window whose content is `viewport`,
    /// and what it has to leave the panes.
    fn dock_space(&self, side: DockSide, viewport: Size<Pixels>, cx: &App) -> (f32, f32) {
        let viewport = (f32::from(viewport.width), f32::from(viewport.height));
        let (width, height) = ui::workspace_area(viewport, self.nav.is_expanded());
        match side {
            DockSide::Right => {
                let tree = if self.file_tree_visible {
                    self.file_tree_width(cx)
                } else {
                    0.
                };
                (width - tree, ui::DOCK_KEEP_PANE_WIDTH)
            }
            DockSide::Bottom => (height, ui::bottom_dock_keep()),
        }
    }

    /// How big a dock is drawn now: its size, fitted to the window.
    pub(super) fn dock_extent(&self, side: DockSide, window: &Window, cx: &App) -> f32 {
        let (available, keep) = self.dock_space(side, window.viewport_size(), cx);
        docks::fit(
            self.docks.dock(side).size(),
            available,
            keep,
            side.min_size(),
        )
    }

    /// Follows a dock edge drag: the dock reaches from the pointer to the
    /// workspace edge it hugs, held to what the window can give so the edge
    /// stays under the pointer.
    pub(super) fn drag_dock(
        &mut self,
        event: &DragMoveEvent<DockDrag>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let side = event.drag(cx).0;
        let (bounds, pointer) = (event.bounds, event.event.position);
        let wanted = f32::from(match side {
            DockSide::Right => bounds.right() - pointer.x,
            DockSide::Bottom => bounds.bottom() - pointer.y,
        });
        let (available, keep) = self.dock_space(side, window.viewport_size(), cx);
        let room = docks::fit(f32::MAX, available, keep, side.min_size());
        if self.docks.dock_mut(side).set_size(wanted.min(room)) {
            cx.notify();
        }
    }

    /// A dock: its slot (half a gap around the card, like the file tree's)
    /// with the card, and the resize handle straddling the slot's inner edge,
    /// in the middle of the gap.
    pub(super) fn render_dock(
        &self,
        side: DockSide,
        extent: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let border = cx.theme().border;
        let dock = self.docks.dock(side);
        let active = dock.active();

        let mut tabs = h_flex()
            .flex_1()
            .min_w_0()
            .gap(px(ui::DOCK_TAB_GAP))
            .items_center()
            .overflow_hidden();
        for panel in docks::panels(side) {
            let on = active.is_some_and(|active| active.id == panel.id);
            tabs = tabs.child(self.render_dock_tab(panel, on, cx));
        }
        let hide = Button::new(SharedString::from(format!("hide-dock-{}", side.id())))
            .ghost()
            .xsmall()
            .rounded(px(ui::PILL_RADIUS))
            .icon(Icon::default().path("icons/x.svg"))
            .tooltip_with_action(
                format!("Hide {}", side.title()),
                actions::action(Command::ToggleDock(side)).as_ref(),
                None,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.hide_dock(side, cx)));
        let header = h_flex()
            .flex_none()
            .h(px(ui::DOCK_HEADER_HEIGHT))
            .px(px(ui::DOCK_HEADER_PADDING_X))
            .gap(px(ui::DOCK_TAB_GAP))
            .items_center()
            .child(tabs)
            .child(div().flex_none().child(hide));

        let body = div()
            .flex_1()
            .min_h_0()
            .rounded_b(ui::card_inner_radius())
            .overflow_hidden()
            .when_some(active, |this, panel| {
                if panel.id == crate::developer::PANEL_ID {
                    this.child(self.render_developer_panel(cx))
                } else if panel.id == super::log_view::PANEL_ID {
                    this.child(self.render_log_panel(cx))
                } else if panel.id == crate::convert::PANEL_ID {
                    this.child(self.render_convert_queue_panel(cx))
                } else {
                    this.child(views::render_panel(panel, cx))
                }
            });

        let card = v_flex()
            .size_full()
            .rounded(px(ui::CARD_RADIUS))
            .border(px(ui::CARD_BORDER))
            .border_color(border)
            .bg(ui::card(cx))
            .overflow_hidden()
            .child(header)
            .child(body);

        let (axis, id) = match side {
            DockSide::Right => (Axis::Horizontal, "dock-edge-right"),
            DockSide::Bottom => (Axis::Vertical, "dock-edge-bottom"),
        };
        // No `inside`: the band straddles the slot's edge, half in the gap
        // on each side, like the handles between panes.
        let handle = resize_handle(id, axis)
            .with_appearance(ui::gap_handle())
            .on_drag(DockDrag(side), |_, _, _, cx| cx.new(|_| DockDragGhost));

        div()
            .relative()
            .flex_none()
            .map(|slot| match side {
                DockSide::Right => slot.w(px(extent)).h_full(),
                DockSide::Bottom => slot.h(px(extent)).w_full(),
            })
            .p(ui::half_gap())
            .child(card)
            .child(handle)
    }

    /// A panel tab in a dock header: a compact pill with icon and title. The
    /// shown panel is filled grey; orange stays for the focused pane.
    fn render_dock_tab(
        &self,
        panel: &'static PanelSpec,
        on: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (fill, hover_fill, fg, muted) = (
            theme.secondary,
            theme.list_hover,
            theme.foreground,
            theme.muted_foreground,
        );
        div()
            .id(SharedString::from(format!("dock-tab-{}", panel.id)))
            .flex()
            .flex_shrink_1()
            .min_w_0()
            .h(px(ui::DOCK_TAB_HEIGHT))
            .px(px(ui::DOCK_TAB_PADDING_X))
            .gap(px(ui::DOCK_TAB_ICON_GAP))
            .items_center()
            .rounded(px(ui::PILL_RADIUS))
            .text_size(px(ui::DOCK_TAB_TEXT_SIZE))
            .font_weight(FontWeight::MEDIUM)
            .map(|tab| {
                if on {
                    tab.bg(fill).text_color(fg)
                } else {
                    tab.text_color(muted)
                        .hover(move |style| style.bg(hover_fill).text_color(fg))
                }
            })
            .child(Icon::default().path(panel.icon).xsmall().flex_none())
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(panel.title),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.show_panel(panel.id, cx)))
    }
}
