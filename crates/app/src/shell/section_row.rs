//! The section row: one filled chip per section above the pane cards, and a
//! "+" to add one. Pane tabs dropped on a chip move to that section; a chip
//! dropped on another chip takes its place.

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    tooltip::Tooltip,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::actions;
use super::tiles::{DraggedTab, drop_veil};
use crate::commands::Command;
use crate::sections::MAX_SECTIONS;
use crate::ui;

/// One tab in the section row.
struct SectionTab {
    /// Shown position, from 1 (Alt+number reaches it).
    number: usize,
    /// The section's stable id.
    section: u32,
    name: String,
    active: bool,
    /// Whether a tab dropped here would find room.
    accepts_tabs: bool,
}

/// What the cursor carries while a section chip is dragged. Its own type,
/// so only chips answer it and a pane's tab drop is left alone.
struct DraggedSection {
    section: u32,
    number: usize,
    name: SharedString,
}

/// The chip under the cursor while a section is dragged: the current
/// section's look (a press switches to the chip before the drag starts),
/// see-through like a dragged pane tab.
struct SectionPreview {
    number: usize,
    name: SharedString,
}

impl Render for SectionPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .h(px(ui::SECTION_TAB_HEIGHT))
            .max_w(px(ui::SECTION_TAB_MAX_WIDTH))
            .pl(ui::section_tab_padding_left())
            .pr(px(ui::SECTION_TAB_PADDING_RIGHT))
            .gap(px(ui::SECTION_TAB_LABEL_GAP))
            .items_center()
            .rounded(px(ui::PILL_RADIUS))
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .opacity(ui::PREVIEW_OPACITY)
            .child(section_badge(self.number, theme.primary_foreground, theme.primary))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(self.name.clone()),
            )
    }
}

/// The round number badge at the start of a chip.
fn section_badge(number: usize, bg: Hsla, fg: Hsla) -> Div {
    div()
        .flex_none()
        .size(px(ui::SECTION_BADGE_SIZE))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(bg)
        .text_color(fg)
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .child(number.to_string())
}

impl Shell {
    /// One filled chip per section, then a "+" to add one. When the row is
    /// full, chips shrink to their minimum and the rest is clipped, so the
    /// row never widens the window; the "+" sits outside the clip and stays
    /// in reach.
    pub(super) fn render_section_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.sections.active_index();
        let mut tabs = h_flex()
            .min_w_0()
            .when(self.sections_fill, |this| this.flex_1())
            .h_full()
            // Room for the outer chips' drop rings inside the clip.
            .px(ui::section_drop_ring_reach())
            .gap(px(ui::SECTION_TAB_GAP))
            .items_center()
            .overflow_hidden();
        for (index, section) in self.sections.items().iter().enumerate() {
            tabs = tabs.child(self.render_section_tab(
                SectionTab {
                    number: index + 1,
                    section: section.id,
                    name: section.name.clone(),
                    active: index == active,
                    accepts_tabs: self.sections.can_receive(index),
                },
                cx,
            ));
        }

        let full = self.sections.len() >= MAX_SECTIONS;
        let muted = cx.theme().muted_foreground;
        let add = Button::new("add-section")
            .ghost()
            .xsmall()
            .rounded(px(ui::PILL_RADIUS))
            .icon(Icon::default().path("icons/plus.svg"))
            .tooltip("New section")
            .disabled(full)
            // The least of the row at rest; the ghost hover brightens it.
            .when(!full, |this| this.text_color(muted))
            .on_click(cx.listener(|this, _, _, cx| this.new_section(cx)));

        // A band from one window edge to the other, under the title bar and
        // above the rail, the file tree and the panes, so the sections read
        // as a level above the pane tabs.
        h_flex()
            .flex_none()
            .w_full()
            .min_w_0()
            .h(px(ui::SECTION_ROW_HEIGHT))
            .px(ui::section_row_padding())
            .bg(ui::strip(cx))
            .border_b_1()
            .border_color(cx.theme().border)
            .items_center()
            .child(tabs)
            .child(div().flex_none().flex().items_center().child(add))
    }

    /// A section chip: number badge and name in a filled pill. The current
    /// section is orange with the accent's own text colour (dark on the dark
    /// theme, white on the light one) and an inverted badge; the others take
    /// the theme's quiet fill, with muted text that strengthens under the
    /// pointer.
    fn render_section_tab(&self, tab: SectionTab, cx: &mut Context<Self>) -> impl IntoElement {
        let SectionTab {
            number,
            section,
            name,
            active,
            accepts_tabs,
        } = tab;
        let fill = self.sections_fill;
        let theme = cx.theme();
        let group = SharedString::from(format!("section-tab-{section}"));
        let (bg, fg, weight, badge_bg, badge_fg) = if active {
            (
                theme.primary,
                theme.primary_foreground,
                FontWeight::SEMIBOLD,
                theme.primary_foreground,
                theme.primary,
            )
        } else {
            (
                theme.secondary,
                theme.muted_foreground,
                FontWeight::MEDIUM,
                ui::card(cx),
                theme.muted_foreground,
            )
        };
        let (hover_bg, press_bg, hover_fg) = (
            theme.secondary_hover,
            theme.secondary_active,
            theme.foreground,
        );
        let tip = SharedString::from(name.clone());
        let dragged = DraggedSection {
            section,
            number,
            name: tip.clone(),
        };

        let badge = section_badge(number, badge_bg, badge_fg).when(!active, |this| {
            this.group_hover(group.clone(), move |style| style.text_color(hover_fg))
        });

        let label = h_flex()
            .min_w_0()
            .when(fill, |this| this.w_full().justify_center())
            .h_full()
            .pl(ui::section_tab_padding_left())
            .pr(px(ui::SECTION_TAB_PADDING_RIGHT))
            .gap(px(ui::SECTION_TAB_LABEL_GAP))
            .items_center()
            .child(badge)
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(name),
            );

        let reach = ui::section_drop_ring_reach();
        div()
            .id(("section", section))
            .group(group)
            .relative()
            .flex()
            .flex_shrink_1()
            .min_w(px(ui::SECTION_TAB_MIN_WIDTH))
            // Stretched, the chips share the row evenly; otherwise each
            // keeps its natural width up to the maximum.
            .map(|this| {
                if fill {
                    this.flex_1()
                } else {
                    this.max_w(px(ui::SECTION_TAB_MAX_WIDTH))
                }
            })
            .h(px(ui::SECTION_TAB_HEIGHT))
            .rounded(px(ui::PILL_RADIUS))
            .bg(bg)
            .text_sm()
            .font_weight(weight)
            .text_color(fg)
            .when(!active, |this| {
                this.hover(move |style| style.bg(hover_bg).text_color(hover_fg))
                    .active(move |style| style.bg(press_bg))
            })
            .child(label)
            // Lit only where a drop would land: not the tab's own section,
            // not a full one. A ring just outside the chip, so it reads on
            // the orange chip as well as the grey ones.
            .child(
                drop_veil(
                    move |drag| drag.section != section && accepts_tabs,
                    |cx| cx.theme().drop_target.into(),
                )
                .top(-reach)
                .bottom(-reach)
                .left(-reach)
                .right(-reach)
                .rounded(px(ui::PILL_RADIUS))
                .border(px(ui::SECTION_DROP_RING_WIDTH)),
            )
            // Names the section even when its chip has shrunk to the number.
            .tooltip(move |window, cx| {
                let switch = Command::SwitchToSection(number - 1);
                Tooltip::new(tip.clone())
                    .when(switch.key().is_some(), |tooltip| {
                        tooltip.action(actions::action(switch).as_ref(), None)
                    })
                    .build(window, cx)
            })
            // Switch on press, like a browser tab. Found by id at press time,
            // since positions shift when a section closes. Only the left
            // button: a middle click closes pane tabs, never sections.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if let Some(index) = this.sections.index_of(section) {
                        this.switch_section(index, cx);
                    }
                }),
            )
            .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                this.drop_on_section(drag, section, cx)
            }))
            // Any chip can be dragged, the Welcome-only or last one too; it
            // has a place to go once there is another chip.
            .on_drag(dragged, |drag, _, _, cx| {
                cx.new(|_| SectionPreview {
                    number: drag.number,
                    name: drag.name.clone(),
                })
            })
            // Another chip dropped here takes this place, lit as a strip
            // tab is for a reorder. Text in the foreground colour, so it
            // reads on the fill whatever the chip's own colours.
            .drag_over::<DraggedSection>(move |style, drag, _, cx| {
                if drag.section != section {
                    style
                        .bg(cx.theme().drop_target)
                        .text_color(cx.theme().foreground)
                } else {
                    style
                }
            })
            .on_drop(cx.listener(move |this, drag: &DraggedSection, _, cx| {
                if this.sections.move_section(drag.section, section) {
                    cx.notify();
                }
            }))
    }
}
