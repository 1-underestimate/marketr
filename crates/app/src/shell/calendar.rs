//! Content Calendar panes: a month of posts, Monday first, with the posts
//! that have no day beside it (or under it in a narrow pane).
//!
//! A chip is a post: a click opens it in a Post Draft pane, a drag moves it
//! to another day (or to the undated posts) and saves it. A click on a day
//! starts a new draft for that day. When a day is too small for chips, its
//! posts are dots, and what does not fit is a count. Nothing here posts or
//! reminds: the calendar is a plan the user carries out by hand.

use app_core::posts::{Day, PostEntry};
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::posts::status_colour;
use crate::commands::Command;
use crate::post_flow;
use crate::post_plan::{self, DayShows};
use crate::social;
use crate::ui;

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// What the cursor carries while a post's chip is dragged.
#[derive(Clone, Debug)]
pub(super) struct DraggedPost {
    rel: String,
    title: SharedString,
    colour: Hsla,
}

/// The chip under the cursor while it is dragged.
struct PostDragPreview {
    title: SharedString,
    colour: Hsla,
}

impl Render for PostDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .h(px(ui::CALENDAR_CHIP_HEIGHT))
            .px(px(ui::CALENDAR_CHIP_PADDING_X))
            .gap_1()
            .items_center()
            .rounded(px(ui::CALENDAR_CHIP_RADIUS))
            .bg(ui::card(cx))
            .border_1()
            .border_color(cx.theme().primary)
            .text_xs()
            .text_color(cx.theme().foreground)
            .child(div().size(px(ui::POST_STATUS_DOT)).rounded_full().bg(self.colour))
            .child(self.title.clone())
    }
}

impl Shell {
    /// The body of a Content Calendar pane.
    pub(super) fn render_calendar(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
        let key = (section, pane);
        if self.posts.folder.is_none() {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .p_4()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Open a folder to plan its posts on a calendar."),
                )
                .child(
                    Button::new(SharedString::from(format!("calendar-open-folder-{section}-{pane}")))
                        .outline()
                        .small()
                        .icon(Icon::default().path("icons/folder-open.svg"))
                        .label("Open Folder")
                        .on_click(cx.listener(|this, _, window, cx| this.run(Command::OpenFolder, window, cx))),
                )
                .into_any_element();
        }
        let Some(state) = self.posts.calendars.get(&key) else {
            return div().into_any_element();
        };
        let (month, wide, cell) = (state.month, state.wide, state.cell);
        let campaign = state.campaign.clone();
        let today = post_plan::today();
        let weeks = month.weeks();
        let first = weeks.iter().flatten().flatten().next().copied().unwrap_or(month.first());
        let last = weeks.iter().flatten().flatten().last().copied().unwrap_or(month.last());
        let shown = self
            .posts
            .entries
            .iter()
            .filter(|entry| post_flow::in_campaign(&entry.post, campaign.as_deref()));
        let days = app_core::posts::by_day(shown, first, last);
        let filter = self.campaign_filter(
            SharedString::from(format!("calendar-campaign-{section}-{pane}")),
            campaign.as_deref(),
            move |shell: &mut Shell, campaign, cx: &mut Context<Shell>| {
                if let Some(state) = shell.posts.calendars.get_mut(&key) {
                    state.campaign = campaign;
                    cx.notify();
                }
            },
            cx,
        );
        let theme = cx.theme();
        let muted = theme.muted_foreground;

        let step = |label: &'static str, icon: Option<&'static str>, delta: i32, tip: &'static str| {
            let button = Button::new(SharedString::from(format!("calendar-{label}-{section}-{pane}")))
                .ghost()
                .xsmall()
                .tooltip(tip)
                .on_click(cx.listener(move |this, _, _, cx| this.step_month(key, delta, cx)));
            match icon {
                Some(icon) => button.icon(Icon::default().path(icon)),
                None => button.label(label),
            }
        };
        let header = h_flex()
            .flex_none()
            .gap_1()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(post_plan::month_label(month)),
            )
            .children(filter)
            .child(step("previous", Some("icons/chevron-left.svg"), -1, "Previous month"))
            .child(step("Today", None, 0, "This month"))
            .child(step("next", Some("icons/chevron-right.svg"), 1, "Next month"));

        let names = h_flex().flex_none().gap(px(ui::CALENDAR_CELL_GAP)).children(WEEKDAYS.map(|name| {
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .px(px(ui::CALENDAR_CELL_PADDING))
                .text_xs()
                .text_color(muted)
                .child(name)
        }));

        let room = (
            cell.0 - 2. * ui::CALENDAR_CELL_PADDING,
            cell.1 - ui::CALENDAR_DAY_NUMBER_HEIGHT - 2. * ui::CALENDAR_CELL_PADDING,
        );
        let mut grid = v_flex().size_full().gap(px(ui::CALENDAR_CELL_GAP));
        for week in &weeks {
            let mut row = h_flex().flex_1().min_h_0().gap(px(ui::CALENDAR_CELL_GAP));
            for day in week {
                let posts = day.and_then(|day| days.get(&day)).map(Vec::as_slice).unwrap_or(&[]);
                row = row.child(match day {
                    Some(day) => self.render_day(key, *day, month.contains(*day), *day == today, posts, room, cx),
                    None => div().flex_1().min_w_0().into_any_element(),
                });
            }
            grid = grid.child(row);
        }
        let rows = weeks.len().max(1) as f32;
        let shell = cx.entity().downgrade();
        let measured_grid = div()
            .flex_1()
            .min_h_0()
            .w_full()
            // Measures a day, to show chips or dots.
            .on_prepaint(move |bounds, _, cx| {
                let width = (f32::from(bounds.size.width) - 6. * ui::CALENDAR_CELL_GAP) / 7.;
                let height = (f32::from(bounds.size.height) - (rows - 1.) * ui::CALENDAR_CELL_GAP) / rows;
                let shell = shell.clone();
                cx.defer(move |cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        if let Some(state) = shell.posts.calendars.get_mut(&key)
                            && ((state.cell.0 - width).abs() > 0.5 || (state.cell.1 - height).abs() > 0.5)
                        {
                            state.cell = (width, height);
                            cx.notify();
                        }
                    });
                });
            })
            .child(grid);
        let month_view = v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap(px(ui::CALENDAR_CELL_GAP))
            .child(names)
            .child(measured_grid);

        // The least height that keeps each day's number and a row of dots;
        // a lower pane scrolls instead of squeezing the weeks flat
        // (design.md section 6). The weekday names get a day number's room.
        let month_min = ui::CALENDAR_DAY_NUMBER_HEIGHT
            + ui::CALENDAR_CELL_GAP
            + rows * ui::CALENDAR_WEEK_MIN_HEIGHT
            + (rows - 1.) * ui::CALENDAR_CELL_GAP;
        let undated = self.render_undated(key, wide, campaign.as_deref(), cx);
        let body = if wide {
            // A plain row: its parts take its full height.
            div()
                .flex()
                .flex_row()
                .flex_1()
                .min_h(px(month_min))
                .gap(px(ui::POST_GAP))
                .child(month_view)
                .child(undated)
                .into_any_element()
        } else {
            v_flex()
                .flex_1()
                .min_h(px(month_min + ui::POST_GAP + ui::CALENDAR_NO_DATE_HEIGHT))
                .gap(px(ui::POST_GAP))
                .child(month_view)
                .child(undated)
                .into_any_element()
        };
        let shell = cx.entity().downgrade();
        v_flex()
            .id(SharedString::from(format!("calendar-{}-{}", key.0, key.1)))
            .size_full()
            .overflow_y_scroll()
            .p(px(ui::POST_PADDING))
            .gap(px(ui::POST_GAP))
            // Measures the pane, to keep the undated posts beside the grid
            // or put them under it.
            .on_prepaint(move |bounds, _, cx| {
                let wide = f32::from(bounds.size.width) >= ui::CALENDAR_SIDE_MIN_WIDTH;
                let shell = shell.clone();
                cx.defer(move |cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        if let Some(state) = shell.posts.calendars.get_mut(&key)
                            && state.wide != wide
                        {
                            state.wide = wide;
                            cx.notify();
                        }
                    });
                });
            })
            .child(header)
            .child(body)
            .into_any_element()
    }

    /// A day of the grid: its number (today on a disc), its posts as chips
    /// or dots. A click starts a new draft for it; a chip dropped on it
    /// moves there.
    #[allow(clippy::too_many_arguments)]
    fn render_day(
        &self,
        key: (u32, u32),
        day: Day,
        in_month: bool,
        is_today: bool,
        posts: &[&PostEntry],
        room: (f32, f32),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (fg, muted, border, primary, on_primary, hover) = (
            theme.foreground,
            theme.muted_foreground,
            theme.border,
            theme.primary,
            theme.primary_foreground,
            theme.secondary,
        );
        let number = div()
            .flex_none()
            .h(px(ui::CALENDAR_DAY_NUMBER_HEIGHT))
            .flex()
            .items_center()
            .text_xs()
            .child(if is_today {
                div()
                    .size(px(ui::CALENDAR_TODAY_SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(primary)
                    .text_color(on_primary)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(day.day().to_string())
            } else {
                div()
                    .px_1()
                    .text_color(if in_month { fg } else { muted })
                    .child(day.day().to_string())
            });
        let shows = post_plan::day_shows(
            posts.len(),
            room.0,
            room.1,
            ui::CALENDAR_CHIP_MIN_WIDTH,
            ui::CALENDAR_CHIP_ROW,
            ui::CALENDAR_MAX_DOTS,
        );
        let content = match shows {
            DayShows::Chips { shown, more } => v_flex()
                .gap(px(ui::CALENDAR_CHIP_ROW - ui::CALENDAR_CHIP_HEIGHT))
                .children(posts.iter().take(shown).map(|entry| {
                    let marks = room.0 >= ui::CALENDAR_CHIP_MARKS_MIN_WIDTH;
                    self.render_chip(key, entry, marks, cx)
                }))
                .children((more > 0).then(|| more_line(day, format!("+{more} more"), muted)))
                .into_any_element(),
            DayShows::Dots { shown, more } => h_flex()
                .flex_wrap()
                .gap_1()
                .items_center()
                .children(posts.iter().take(shown).map(|entry| self.render_dot(key, entry, cx)))
                .children((more > 0).then(|| more_line(day, format!("+{more}"), muted)))
                .into_any_element(),
        };
        v_flex()
            .id(SharedString::from(format!("calendar-day-{}-{}-{day}", key.0, key.1)))
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(ui::CALENDAR_CELL_PADDING))
            .rounded(px(ui::CALENDAR_CELL_RADIUS))
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .cursor_pointer()
            .when(!in_month, |cell| cell.opacity(ui::CALENDAR_OTHER_MONTH_OPACITY))
            .hover(move |style| style.bg(hover))
            .drag_over::<DraggedPost>(|style, _, _, cx| {
                style.bg(cx.theme().drop_target).border_color(cx.theme().drag_border)
            })
            .on_drop(cx.listener(move |this, drag: &DraggedPost, window, cx| {
                this.move_post(&drag.rel, Some(day), window, cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.new_draft_on(day, window, cx)))
            .child(number)
            .child(content)
            .into_any_element()
    }

    /// A post as a chip: its status colour, its title and (with `marks`)
    /// the marks of its platforms. A click opens it; a drag moves it.
    fn render_chip(&self, key: (u32, u32), entry: &PostEntry, marks: bool, cx: &mut Context<Self>) -> AnyElement {
        let colour = status_colour(entry.post.status, cx);
        let theme = cx.theme();
        let (fg, card) = (theme.foreground, ui::card(cx));
        let fill = card.blend(colour.opacity(ui::POST_CHIP_FILL_ALPHA));
        let marks: Vec<Icon> = social::SITES
            .iter()
            .filter(|site| marks && entry.post.has_platform(site.id))
            .map(|site| {
                Icon::default()
                    .path(site.icon)
                    .size(px(ui::POST_MARK_SIZE))
                    .flex_none()
                    .text_color(ui::mark_colour(site.accent, fill, fg))
            })
            .collect();
        self.post_handle(key, entry, "chip", h_flex(), cx)
            .w_full()
            .h(px(ui::CALENDAR_CHIP_HEIGHT))
            .px(px(ui::CALENDAR_CHIP_PADDING_X))
            .gap_1()
            .items_center()
            .rounded(px(ui::CALENDAR_CHIP_RADIUS))
            .bg(fill)
            .text_xs()
            .text_color(fg)
            .child(div().flex_none().size(px(ui::POST_STATUS_DOT)).rounded_full().bg(colour))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(post_plan::display_title(entry)),
            )
            // Scheduled in Postiz: a small clock.
            .when(entry.post.status == app_core::posts::PostStatus::Scheduled, |chip| {
                chip.child(
                    Icon::default()
                        .path("icons/clock.svg")
                        .size(px(ui::PUBLISH_CLOCK_SIZE))
                        .flex_none()
                        .text_color(fg),
                )
            })
            .children(marks)
            .into_any_element()
    }

    /// A post as a dot, where a day has no room for chips.
    fn render_dot(&self, key: (u32, u32), entry: &PostEntry, cx: &mut Context<Self>) -> AnyElement {
        let colour = status_colour(entry.post.status, cx);
        self.post_handle(key, entry, "dot", div(), cx)
            .flex_none()
            .size(px(ui::CALENDAR_DOT))
            .rounded_full()
            .bg(colour)
            .into_any_element()
    }

    /// `element` made into a handle on the post: a click opens it (and does
    /// not reach the day under it), a drag carries it.
    fn post_handle(
        &self,
        key: (u32, u32),
        entry: &PostEntry,
        kind: &str,
        element: Div,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let rel = entry.path.as_str().to_string();
        let drag = DraggedPost {
            rel: rel.clone(),
            title: post_plan::display_title(entry).into(),
            colour: status_colour(entry.post.status, cx),
        };
        element
            .id(SharedString::from(format!("calendar-{kind}-{}-{}-{rel}", key.0, key.1)))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.open_post(&rel, window, cx);
            }))
            .on_drag(drag, |drag, _, _, cx| {
                cx.new(|_| PostDragPreview {
                    title: drag.title.clone(),
                    colour: drag.colour,
                })
            })
    }

    /// The posts without a day: beside the grid in a wide pane, under it in
    /// a narrow one. A chip dropped here loses its day.
    fn render_undated(&self, key: (u32, u32), wide: bool, campaign: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let undated = app_core::posts::undated(
            self.posts
                .entries
                .iter()
                .filter(|entry| post_flow::in_campaign(&entry.post, campaign)),
        );
        let heading = h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .text_xs()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("No date"))
            .child(div().text_color(muted).child(undated.len().to_string()));
        let list = if undated.is_empty() {
            div()
                .text_xs()
                .text_color(muted)
                .child("Drag a post here to take its day away.")
                .into_any_element()
        } else if wide {
            v_flex()
                .gap(px(ui::CALENDAR_CHIP_ROW - ui::CALENDAR_CHIP_HEIGHT))
                .children(undated.iter().map(|entry| self.render_chip(key, entry, true, cx)))
                .into_any_element()
        } else {
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(undated.iter().map(|entry| {
                    div()
                        .w(px(ui::CALENDAR_NO_DATE_WIDTH))
                        .child(self.render_chip(key, entry, true, cx))
                }))
                .into_any_element()
        };
        v_flex()
            .id(SharedString::from(format!("calendar-undated-{}-{}", key.0, key.1)))
            .flex_none()
            .map(|column| {
                if wide {
                    column.w(px(ui::CALENDAR_NO_DATE_WIDTH)).h_full()
                } else {
                    column.w_full().h(px(ui::CALENDAR_NO_DATE_HEIGHT))
                }
            })
            .p(px(ui::CALENDAR_CELL_PADDING * 2.))
            .gap_2()
            .rounded(px(ui::CALENDAR_CELL_RADIUS))
            .border_1()
            .border_color(border)
            .overflow_y_scroll()
            .drag_over::<DraggedPost>(|style, _, _, cx| {
                style.bg(cx.theme().drop_target).border_color(cx.theme().drag_border)
            })
            .on_drop(cx.listener(move |this, drag: &DraggedPost, window, cx| {
                this.move_post(&drag.rel, None, window, cx);
            }))
            .child(heading)
            .child(list)
            .into_any_element()
    }

    /// The month before (`-1`) or after (`1`) the shown one, or this month
    /// (`0`).
    fn step_month(&mut self, key: (u32, u32), delta: i32, cx: &mut Context<Self>) {
        if let Some(state) = self.posts.calendars.get_mut(&key) {
            state.month = match delta {
                0 => app_core::posts::Month::of(post_plan::today()),
                d if d < 0 => state.month.previous(),
                _ => state.month.next(),
            };
            cx.notify();
        }
    }
}

/// The `+n` line of a day that has more posts than it shows. A click on it
/// does not start a new draft.
fn more_line(day: Day, text: String, colour: Hsla) -> AnyElement {
    div()
        .id(SharedString::from(format!("calendar-more-{day}")))
        .flex_none()
        .text_xs()
        .text_color(colour)
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(text)
        .into_any_element()
}
