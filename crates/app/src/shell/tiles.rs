//! The active section's tiling panes: split groups, pane cards, their
//! browser-like tabs, and dragging a tab to another pane or section.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    resizable::{h_resizable, resizable_panel, v_resizable},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::actions;
use crate::commands::Command;
use crate::panes::{Node, PaneKind, SplitAxis};
use crate::ui;
use crate::views;

/// What the cursor carries while a pane's tab is dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DraggedTab {
    pub(super) section: u32,
    pub(super) pane: u32,
    pub(super) kind: PaneKind,
}

impl DraggedTab {
    /// Whether the drag comes from anywhere but `pane` of `section`.
    pub(super) fn is_other_pane(&self, section: u32, pane: u32) -> bool {
        self.section != section || self.pane != pane
    }
}

/// The chip under the cursor while a tab is dragged.
struct TabPreview {
    kind: PaneKind,
}

impl Render for TabPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let primary = cx.theme().primary;
        let card = ui::card(cx);
        // The focused tab's glow, on opaque stops so the fade stays even.
        let glow = linear_gradient(
            180.,
            linear_color_stop(card.blend(primary.opacity(ui::TAB_GLOW_ALPHA)), 0.),
            linear_color_stop(card, ui::GLOW_END),
        );
        // GPUI paints it where the tab was grabbed, so it looks picked up.
        h_flex()
            .h(px(ui::PREVIEW_HEIGHT))
            .px(px(ui::PREVIEW_PADDING_X))
            .gap(px(ui::TAB_GAP))
            .items_center()
            .rounded(px(ui::PREVIEW_RADIUS))
            .bg(glow)
            .border(px(ui::CARD_BORDER))
            .border_color(primary)
            .opacity(ui::PREVIEW_OPACITY)
            .text_size(px(ui::TAB_TEXT_SIZE))
            .text_color(cx.theme().foreground)
            .child(
                Icon::default()
                    .path(self.kind.icon_path())
                    .small()
                    .text_color(primary),
            )
            .child(self.kind.title())
    }
}

impl Shell {
    pub(super) fn render_node(
        &self,
        section: u32,
        node: &Node,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match node {
            Node::Leaf { id, kind } => self.render_pane(section, *id, *kind, scale, cx),
            Node::Split {
                id,
                axis,
                first,
                second,
            } => {
                // Ids carry the section, so split state never leaks between sections.
                let group_id = SharedString::from(format!("split-{section}-{id}"));
                let group = match axis {
                    SplitAxis::Horizontal => h_resizable(group_id),
                    SplitAxis::Vertical => v_resizable(group_id),
                }
                .with_handle_appearance(ui::gap_handle())
                .when_some(self.split_states.get(&(section, *id)), |group, state| {
                    group.with_state(state)
                });
                group
                    .child(resizable_panel().child(self.render_node(section, first, scale, cx)))
                    .child(resizable_panel().child(self.render_node(section, second, scale, cx)))
                    .into_any_element()
            }
        }
    }

    /// A pane: a rounded card with a browser-like tab on top.
    fn render_pane(
        &self,
        section: u32,
        id: u32,
        kind: PaneKind,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let focused = self.sections.active().panes.focused() == id;
        let border = if focused {
            cx.theme().primary.opacity(ui::FOCUS_BORDER_ALPHA)
        } else {
            cx.theme().border
        };

        // Browser and SNS Columns panes show their browsers; until those
        // exist (and where there is no embedded browser) the placeholder.
        let content = match kind {
            PaneKind::Browser => self.browser_view(section, id),
            PaneKind::Social => self.social_columns(section, id, cx),
            _ => None,
        }
        .unwrap_or_else(|| {
            views::render(
                kind,
                views::ViewState {
                    notes_graph: self.notes_graph,
                    note: self.opened.note.as_ref(),
                    preview: self.opened.preview.as_ref(),
                },
                cx,
            )
        });
        let body = div()
            .flex_1()
            .min_h_0()
            // Children clip to a rectangle, so anything flush with the card's
            // corners has to round them itself.
            .rounded_b(ui::card_inner_radius())
            .overflow_hidden()
            .child(content);

        let card = v_flex()
            .size_full()
            .rounded(px(ui::CARD_RADIUS))
            .border(px(ui::CARD_BORDER))
            .border_color(border)
            .bg(ui::card(cx))
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.focus_pane(section, id, cx)),
            )
            .drag_over::<DraggedTab>(move |style, drag, _, cx| {
                if drag.is_other_pane(section, id) {
                    style.border_color(cx.theme().drag_border)
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                this.drop_on_pane(drag, section, id, cx)
            }))
            .child(self.render_tab_strip(section, id, kind, focused, scale, cx))
            .child(body)
            // Lights the card from the top where a drop would land; the
            // content below stays clear.
            .child(
                drop_veil(
                    move |drag| drag.is_other_pane(section, id),
                    ui::pane_drop_glow,
                )
                .rounded(ui::card_inner_radius()),
            );

        div()
            .size_full()
            .p(ui::half_gap())
            .child(card)
            .into_any_element()
    }

    fn render_tab_strip(
        &self,
        section: u32,
        id: u32,
        kind: PaneKind,
        focused: bool,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .flex_none()
            .h(px(ui::TAB_STRIP_HEIGHT))
            .px(px(ui::TAB_STRIP_PADDING_X))
            .items_end()
            .rounded_t(ui::card_inner_radius())
            .bg(ui::strip(cx))
            .child(self.render_tab(section, id, kind, focused, scale, cx))
            .when(kind == PaneKind::Notes, |strip| {
                strip
                    .child(div().flex_1())
                    .child(self.render_graph_toggle(section, id, cx))
            })
    }

    /// The Notes pane's switch between the editor and the graph.
    fn render_graph_toggle(&self, section: u32, id: u32, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.notes_graph;
        let button = Button::new(SharedString::from(format!("graph-{section}-{id}")))
            .xsmall()
            .icon(Icon::default().path(Command::ToggleNotesGraph.icon_path()))
            .tooltip(if on { "Show editor (Ctrl+G)" } else { "Show graph (Ctrl+G)" })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_notes_graph(cx)));
        // Filled while the graph shows, so the state reads at a glance.
        let button = if on { button.primary() } else { button.ghost() };
        div()
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            // The strip's press focuses the pane; the button only toggles.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(button)
    }

    /// The pane's tab: icon, title and close button. Every pane's tab flows
    /// into its card, like the current tab in a browser; the focused pane's
    /// is lit orange, the others stay plain with muted text until the
    /// pointer is on them.
    fn render_tab(
        &self,
        section: u32,
        id: u32,
        kind: PaneKind,
        focused: bool,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let card = ui::card(cx);
        let group = SharedString::from(format!("tab-{section}-{id}"));
        let (fg, finish) = if focused {
            (theme.foreground, ui::TabFinish::focused(cx))
        } else {
            (theme.muted_foreground, ui::TabFinish::plain())
        };
        let hover_fg = theme.foreground;
        let primary = theme.primary;
        // A browser's tab names its page, like a browser's own tab.
        let title: SharedString = match kind {
            PaneKind::Browser => self.browser_title(section, id, cx),
            _ => None,
        }
        .map_or_else(|| kind.title().into(), SharedString::from);
        let close_opacity = if focused {
            ui::CLOSE_FOCUSED_OPACITY
        } else {
            ui::CLOSE_IDLE_OPACITY
        };

        let close = div()
            .flex_none()
            .opacity(close_opacity)
            .group_hover(group.clone(), |style| {
                style.opacity(ui::CLOSE_HOVER_OPACITY)
            })
            // A press on the close button neither starts a drag nor focuses
            // the pane first.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new(SharedString::from(format!("close-{section}-{id}")))
                    .ghost()
                    .xsmall()
                    .rounded(px(ui::PILL_RADIUS))
                    .icon(Icon::default().path("icons/x.svg"))
                    // Ctrl+W closes the focused pane; this button, its own.
                    .tooltip_with_action(
                        "Close pane",
                        actions::action(Command::ClosePane).as_ref(),
                        None,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.close_pane(section, id, cx))),
            );

        let label = h_flex()
            .min_w_0()
            .h_full()
            .pl(px(ui::TAB_PADDING_LEFT))
            .pr(px(ui::TAB_PADDING_RIGHT))
            .gap(px(ui::TAB_GAP))
            .items_center()
            .child(
                Icon::default()
                    .path(kind.icon_path())
                    .small()
                    .flex_none()
                    // Unfocused, it takes the tab's text colour and
                    // brightens with it under the pointer.
                    .when(focused, |icon| icon.text_color(primary)),
            )
            .child(
                div()
                    .flex_shrink_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .when(focused, |this| this.font_weight(FontWeight::MEDIUM))
                    .child(title),
            )
            .child(close);

        div()
            .id(group.clone())
            .group(group)
            .relative()
            .flex()
            // Shrinks with a narrow pane: the title ellipsizes and the close
            // button stays in view.
            .flex_shrink_1()
            .min_w_0()
            .max_w(px(ui::TAB_MAX_WIDTH))
            .h(px(ui::TAB_HEIGHT))
            .rounded_t(px(ui::TAB_RADIUS))
            .text_size(px(ui::TAB_TEXT_SIZE))
            .text_color(fg)
            .bg(card)
            .children(ui::current_tab_layers(
                card,
                ui::TAB_RADIUS,
                ui::TAB_FOOT,
                finish,
                scale,
            ))
            .when(!focused, |this| {
                this.hover(move |style| style.text_color(hover_fg))
            })
            .child(label)
            // Welcome is a placeholder; it has nowhere to go and nothing to
            // close.
            .when(kind != PaneKind::Welcome, |this| {
                this.on_drag(
                    DraggedTab {
                        section,
                        pane: id,
                        kind,
                    },
                    |drag, _, _, cx| cx.new(|_| TabPreview { kind: drag.kind }),
                )
                // A middle click closes this pane, like its close button.
                // GPUI drags and the card's focus only follow the left
                // button, so neither happens first, and the pane is found
                // by its id, not by focus.
                .on_aux_click(cx.listener(
                    move |this, event: &ClickEvent, _, cx| {
                        if event.is_middle_click() {
                            this.close_pane(section, id, cx);
                        }
                    },
                ))
            })
    }
}

/// A see-through cover over a drop zone. While a dragged tab for which `lit`
/// holds is over it, it fills with `fill` and takes the drag border colour;
/// it lets every press through. Absolute, so its border never moves the
/// layout; round it to fit the zone.
pub(super) fn drop_veil(
    lit: impl Fn(&DraggedTab) -> bool + 'static,
    fill: impl Fn(&App) -> Background + 'static,
) -> Div {
    div()
        .absolute()
        .inset_0()
        .drag_over::<DraggedTab>(move |style, drag, _, cx| {
            if lit(drag) {
                style.bg(fill(cx)).border_color(cx.theme().drag_border)
            } else {
                style
            }
        })
}
