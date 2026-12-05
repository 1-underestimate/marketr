//! Analytics panes: the folder's posted posts with the numbers the user
//! wrote down for them (what shows is worked out in `crate::analytics`).
//! Over the list: the filters, the totals of what is shown and a small
//! chart of one number per week. A click on a row opens the post in a Post
//! Draft pane, as the calendar does; a click on a column's name sorts by
//! it. Export CSV writes the list as it shows to `exports/`; nothing else
//! here writes.
//!
//! Also here: Add Results from the palette, which opens the Add results row
//! of the post open in a Post Draft pane (`post_doc::results`).

use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use app_core::posts::results::Number;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::overlays;
use crate::analytics::{self, Filter, METRIC_LABELS, Period, Row, Sort};
use crate::commands::Command;
use crate::panes::PaneKind;
use crate::post_flow;
use crate::post_plan;
use crate::social;
use crate::tree_model;
use crate::ui;

/// What an Analytics pane shows, and its size as last measured.
#[derive(Clone, Debug, Default)]
pub(super) struct AnalyticsPane {
    filter: Filter,
    sort: Sort,
    /// Width and height; zero until measured.
    size: (f32, f32),
}

impl Shell {
    /// The body of an Analytics pane.
    pub(super) fn render_analytics(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
        let key = (section, pane);
        if self.posts.folder.is_none() {
            let button = Button::new(SharedString::from(format!("analytics-open-folder-{section}-{pane}")))
                .outline()
                .small()
                .icon(Icon::default().path("icons/folder-open.svg"))
                .label("Open Folder")
                .on_click(cx.listener(|this, _, window, cx| this.run(Command::OpenFolder, window, cx)));
            return empty_state("Open a folder to see how its posts did.", Some(button), cx);
        }
        if !self.posts.listed {
            return empty_state("Reading the posts...", None, cx);
        }
        if let Some(error) = &self.posts.list_error {
            return empty_state(format!("Could not read the posts folder: {error}"), None, cx);
        }
        let today = post_plan::today();
        if analytics::rows(&self.posts.entries, &Filter::default(), today).is_empty() {
            let button = Button::new(SharedString::from(format!("analytics-calendar-{section}-{pane}")))
                .outline()
                .small()
                .icon(Icon::default().path(PaneKind::Calendar.icon_path()))
                .label("Open Calendar")
                .on_click(cx.listener(|this, _, _, cx| this.open(PaneKind::Calendar, cx)));
            return empty_state(
                "Posted posts show up here, with the numbers you write down for them.",
                Some(button),
                cx,
            );
        }
        let state = self.posts.analytics.get(&key).cloned().unwrap_or_default();
        let (width, height) = state.size;
        let mut rows = analytics::rows(&self.posts.entries, &state.filter, today);
        analytics::sort(&mut rows, state.sort);

        let mut body = v_flex()
            .id(SharedString::from(format!("analytics-{section}-{pane}")))
            .size_full()
            .overflow_y_scroll()
            .p(px(ui::ANALYTICS_PADDING))
            .gap(px(ui::ANALYTICS_GAP))
            .child(self.render_analytics_filters(key, &state, cx))
            .child(render_totals(&rows, cx));
        // Shown while the pane is tall enough (and before it is measured).
        if height == 0. || height >= ui::ANALYTICS_CHART_MIN_PANE_HEIGHT {
            let weeks = analytics::weekly(&rows, state.sort.metric(), state.filter.period, today);
            let room = if width == 0. { f32::MAX } else { width - 2. * ui::ANALYTICS_PADDING };
            body = body.children(render_chart(&weeks, state.sort.metric(), room, today, cx));
        }
        body = if rows.is_empty() {
            let button = Button::new(SharedString::from(format!("analytics-show-all-{section}-{pane}")))
                .outline()
                .small()
                .label("Show All Posts")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change_analytics(key, |state| state.filter = Filter::default(), cx);
                }));
            body.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("No posted post matches these filters."),
                    )
                    .child(button),
            )
        } else {
            // Before the pane is measured, as if wide: it is drawn again
            // at once with its size.
            let columns = analytics::columns(if width == 0. { f32::MAX } else { width });
            body.child(self.render_analytics_list(key, rows, state.sort, columns, today, cx))
        };
        let shell = cx.entity().downgrade();
        div()
            .size_full()
            // Measures the pane: the columns that fit, and the chart.
            .on_prepaint(move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let shell = shell.clone();
                // After the frame: this one is being drawn.
                cx.defer(move |cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        let state = shell.posts.analytics.entry(key).or_default();
                        if (state.size.0 - size.0).abs() > 0.5 || (state.size.1 - size.1).abs() > 0.5 {
                            state.size = size;
                            cx.notify();
                        }
                    });
                });
            })
            .child(body)
            .into_any_element()
    }

    /// Changes what the Analytics pane `key` shows.
    fn change_analytics(&mut self, key: (u32, u32), change: impl FnOnce(&mut AnalyticsPane), cx: &mut Context<Self>) {
        change(self.posts.analytics.entry(key).or_default());
        cx.notify();
    }

    /// The filters (platform, period, campaign) and Export CSV.
    fn render_analytics_filters(&self, key: (u32, u32), state: &AnalyticsPane, cx: &mut Context<Self>) -> AnyElement {
        let (section, pane) = key;
        let shell = cx.entity().downgrade();
        let platform = state.filter.platform.clone();
        let platform_label = platform
            .as_deref()
            .map_or("All platforms", post_flow::platform_name)
            .to_string();
        let platforms = Button::new(SharedString::from(format!("analytics-platform-{section}-{pane}")))
            .ghost()
            .xsmall()
            .icon(Icon::default().path(post_flow::ICON_MENU))
            .label(platform_label)
            .tooltip("Show one platform's posts and numbers")
            .dropdown_menu({
                let shell = shell.clone();
                move |menu, _, _| {
                    let item = |id: Option<&'static str>| {
                        let shell = shell.clone();
                        let label = id.map_or("All platforms", post_flow::platform_name);
                        PopupMenuItem::new(label.to_string())
                            .checked(platform.as_deref() == id)
                            .on_click(move |_, _, cx| {
                                let _ = shell.update(cx, |shell, cx| {
                                    shell.change_analytics(key, |state| state.filter.platform = id.map(str::to_string), cx);
                                });
                            })
                    };
                    social::SITES
                        .iter()
                        .fold(menu.item(item(None)), |menu, site| menu.item(item(Some(site.id))))
                }
            });
        let period = state.filter.period;
        let periods = Button::new(SharedString::from(format!("analytics-period-{section}-{pane}")))
            .ghost()
            .xsmall()
            .icon(Icon::default().path(post_flow::ICON_MENU))
            .label(period.label())
            .tooltip("Show the posts that went out in this time")
            .dropdown_menu({
                let shell = shell.clone();
                move |menu, _, _| {
                    Period::ALL.into_iter().fold(menu, |menu, choice| {
                        let shell = shell.clone();
                        menu.item(
                            PopupMenuItem::new(choice.label())
                                .checked(choice == period)
                                .on_click(move |_, _, cx| {
                                    let _ = shell.update(cx, |shell, cx| {
                                        shell.change_analytics(key, |state| state.filter.period = choice, cx);
                                    });
                                }),
                        )
                    })
                }
            });
        let campaign = self.campaign_filter(
            SharedString::from(format!("analytics-campaign-{section}-{pane}")),
            state.filter.campaign.as_deref(),
            move |shell: &mut Shell, campaign, cx: &mut Context<Shell>| {
                shell.change_analytics(key, |state| state.filter.campaign = campaign, cx);
            },
            cx,
        );
        let export = Button::new(SharedString::from(format!("analytics-export-{section}-{pane}")))
            .outline()
            .xsmall()
            .icon(Icon::default().path(ui::ANALYTICS_EXPORT_ICON))
            .label("Export CSV")
            .tooltip("Write the list as it shows to a new CSV file in the exports folder")
            .on_click(cx.listener(move |this, _, window, cx| this.export_analytics(key, window, cx)));
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(div().flex_none().max_w(px(ui::ANALYTICS_FILTER_MAX_WIDTH)).overflow_hidden().child(platforms))
            .child(periods)
            .children(campaign)
            .child(div().flex_1())
            .child(export)
            .into_any_element()
    }

    /// The column names (a click sorts by one) and the rows, only those in
    /// sight drawn.
    fn render_analytics_list(
        &self,
        key: (u32, u32),
        rows: Vec<Row>,
        sort: Sort,
        columns: analytics::Columns,
        today: app_core::posts::Day,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (section, pane) = key;
        let theme = cx.theme();
        let (fg, muted) = (theme.foreground, theme.muted_foreground);
        let metrics = analytics::shown_metrics(sort, columns.numbers);
        let header_cell = |id: String, label: &'static str, on: bool, by: Sort, width: Option<f32>, cx: &mut Context<Self>| {
            h_flex()
                .id(SharedString::from(id))
                .gap_1()
                .items_center()
                .map(|cell| match width {
                    Some(width) => cell.flex_none().w(px(width)).justify_end(),
                    None => cell.flex_none().w(px(ui::ANALYTICS_DATE_WIDTH)),
                })
                .cursor_pointer()
                .text_color(if on { fg } else { muted })
                .hover(move |style| style.text_color(fg))
                .when(on, |cell| {
                    cell.child(
                        Icon::default()
                            .path(post_flow::ICON_MENU)
                            .size(px(ui::POST_MARK_SIZE))
                            .flex_none(),
                    )
                })
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.change_analytics(key, |state| state.sort = by, cx)))
        };
        let mut header = h_flex()
            .flex_none()
            .h(px(ui::ANALYTICS_ROW_HEIGHT))
            .px(px(ui::ANALYTICS_ROW_PADDING_X))
            .gap(px(ui::ANALYTICS_COLUMN_GAP))
            .items_center()
            .text_xs()
            .border_b(px(ui::HAIRLINE))
            .border_color(theme.border);
        if columns.date {
            header = header.child(header_cell(
                format!("analytics-sort-date-{section}-{pane}"),
                "Date",
                sort == Sort::Date,
                Sort::Date,
                None,
                cx,
            ));
        }
        header = header.child(div().flex_1().min_w_0().text_color(muted).child("Post"));
        if columns.platforms {
            header = header.child(
                div()
                    .flex_none()
                    .w(px(ui::ANALYTICS_PLATFORMS_WIDTH))
                    .text_color(muted)
                    .child("Platforms"),
            );
        }
        for at in &metrics {
            let at = *at;
            header = header.child(header_cell(
                format!("analytics-sort-{at}-{section}-{pane}"),
                METRIC_LABELS[at],
                sort == Sort::Metric(at),
                Sort::Metric(at),
                Some(ui::ANALYTICS_NUMBER_WIDTH),
                cx,
            ));
        }
        let count = rows.len();
        let rows = Rc::new(rows);
        let metrics = Rc::new(metrics);
        let list = uniform_list(
            SharedString::from(format!("analytics-list-{section}-{pane}")),
            count,
            cx.processor(move |this, range: Range<usize>, _window, cx| {
                range
                    .filter_map(|at| {
                        let row = rows.get(at)?;
                        Some(this.render_analytics_row(key, at, row, &metrics, columns, today, cx))
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .w_full();
        v_flex()
            .flex_1()
            .min_h(px(ui::ANALYTICS_ROW_HEIGHT * 4.))
            .child(header)
            .child(list)
            .into_any_element()
    }

    /// A post of the list: its day, its first line, its platforms, its
    /// numbers (or that it has none yet). A click opens it.
    #[allow(clippy::too_many_arguments)]
    fn render_analytics_row(
        &self,
        key: (u32, u32),
        at: usize,
        row: &Row,
        metrics: &[usize],
        columns: analytics::Columns,
        today: app_core::posts::Day,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (fg, muted, hover, card) = (theme.foreground, theme.muted_foreground, theme.list_hover, ui::card(cx));
        let path = row.path.clone();
        let mut out = h_flex()
            .id(SharedString::from(format!("analytics-row-{}-{}-{at}", key.0, key.1)))
            .flex_none()
            .w_full()
            .h(px(ui::ANALYTICS_ROW_HEIGHT))
            .px(px(ui::ANALYTICS_ROW_PADDING_X))
            .gap(px(ui::ANALYTICS_COLUMN_GAP))
            .items_center()
            .rounded(px(ui::ROW_RADIUS))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| this.open_post(&path, window, cx)));
        if columns.date {
            out = out.child(
                div()
                    .flex_none()
                    .w(px(ui::ANALYTICS_DATE_WIDTH))
                    .text_xs()
                    .text_color(muted)
                    .child(row.date.map(|day| post_plan::short_date(day, today)).unwrap_or_default()),
            );
        }
        out = out.child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_sm()
                .text_color(fg)
                .child(row.title.clone()),
        );
        if columns.platforms {
            out = out.child(
                h_flex()
                    .flex_none()
                    .w(px(ui::ANALYTICS_PLATFORMS_WIDTH))
                    .gap_1()
                    .items_center()
                    .children(row.platforms.iter().filter_map(|id| social::site(id)).map(|site| {
                        Icon::default()
                            .path(site.icon)
                            .size(px(ui::POST_MARK_SIZE))
                            .flex_none()
                            .text_color(ui::mark_colour(site.accent, card, fg))
                    })),
            );
        }
        if row.has_results {
            for at in metrics {
                let value = row.values[*at];
                out = out.child(
                    div()
                        .flex_none()
                        .w(px(ui::ANALYTICS_NUMBER_WIDTH))
                        .flex()
                        .justify_end()
                        .text_sm()
                        .text_color(if value.is_some() { fg } else { muted })
                        .child(value.map_or_else(|| "\u{2013}".to_string(), Number::grouped)),
                );
            }
        } else {
            let n = metrics.len() as f32;
            let width = n * ui::ANALYTICS_NUMBER_WIDTH + (n - 1.) * ui::ANALYTICS_COLUMN_GAP;
            out = out.child(
                div()
                    .flex_none()
                    .min_w(px(width))
                    .flex()
                    .justify_end()
                    .whitespace_nowrap()
                    .text_xs()
                    .text_color(muted)
                    .child("No results yet"),
            );
        }
        out.into_any_element()
    }

    /// Writes the list as it shows to `exports/analytics-<today>.csv` (`-2`,
    /// `-3` when taken: nothing is written over). The status bar names the
    /// file; a click on it shows the file in the tree.
    fn export_analytics(&mut self, key: (u32, u32), window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.posts.folder.clone() else {
            return;
        };
        let state = self.posts.analytics.get(&key).cloned().unwrap_or_default();
        let today = post_plan::today();
        let mut rows = analytics::rows(&self.posts.entries, &state.filter, today);
        analytics::sort(&mut rows, state.sort);
        if rows.is_empty() {
            let text = "The list is empty, so there is nothing to export. Show all posts first.";
            self.log_info(text, cx);
            self.show_status(text, cx);
            return;
        }
        let csv = analytics::csv(&rows);
        let answer = self
            .notes
            .writer()
            .with_folder(PathBuf::from(folder), move |workspace| workspace.create_results_csv(today, &csv));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(made) = answer.await else {
                return;
            };
            let _ = this.update_in(cx, |shell, window, cx| match made {
                Ok(rel) => {
                    let text = format!("Exported the list to {rel}.");
                    shell.log_info(text.clone(), cx);
                    shell.show_status_file(text, rel, cx);
                }
                Err(error) => {
                    let what = format!(
                        "Could not export the list: {}. Nothing was written; try again.",
                        tree_model::error_text(&error)
                    );
                    shell.log_error(&what, cx);
                    overlays::notify_error(what, window, cx);
                }
            });
        })
        .detach();
    }

    /// Add Results (palette): opens the Add results row of the post in the
    /// focused Post Draft pane, else in the section's first that shows one.
    pub(super) fn add_results_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let active = self.sections.active();
        let section = active.id;
        let focused = active.panes.focused();
        let mut panes: Vec<u32> = active
            .panes
            .leaf_ids()
            .into_iter()
            .filter(|pane| active.panes.kind_of(*pane) == Some(PaneKind::PostEditor))
            .collect();
        panes.sort_by_key(|pane| *pane != focused);
        let found = panes.into_iter().find_map(|pane| {
            let open = self.posts.drafts.get(&(section, pane))?.open.as_ref()?;
            Some((pane, open.doc.clone()))
        });
        let Some((pane, doc)) = found else {
            let text = "No post is open to add results to. Open a posted post in Post Draft first.";
            self.log_info(text, cx);
            self.show_status(text, cx);
            return;
        };
        match doc.update(cx, |doc, cx| doc.open_results(window, cx)) {
            Ok(()) => {
                if let Some(state) = self.posts.drafts.get_mut(&(section, pane)) {
                    state.show_list = false;
                }
                cx.notify();
            }
            Err(reason) => {
                self.log_info(reason, cx);
                self.show_status(reason, cx);
            }
        }
    }
}

/// The totals of what is shown: how many posts, and each number summed.
fn render_totals(rows: &[Row], cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (fg, muted) = (theme.foreground, theme.muted_foreground);
    let totals = analytics::totals(rows);
    let part = |label: &'static str, value: String| {
        h_flex()
            .flex_none()
            .gap_1()
            .child(div().text_color(muted).child(label))
            .child(div().text_color(fg).font_weight(FontWeight::MEDIUM).child(value))
    };
    h_flex()
        .flex_none()
        .flex_wrap()
        .gap_x_3()
        .gap_y_1()
        .text_xs()
        .child(part("Posts", post_plan::thousands(rows.len())))
        .children(METRIC_LABELS.iter().zip(totals).map(|(label, total)| {
            part(label, total.map_or_else(|| "\u{2013}".to_string(), Number::grouped))
        }))
        .into_any_element()
}

/// The chart: number `metric` per week of the day the posts went out, as
/// many of the newest weeks as fit in `room`. `None` without numbers.
fn render_chart(weeks: &[analytics::Week], metric: usize, room: f32, today: app_core::posts::Day, cx: &App) -> Option<AnyElement> {
    let fit = analytics::weeks_that_fit(room).max(1);
    let shown = &weeks[weeks.len().saturating_sub(fit)..];
    let most = shown.iter().filter_map(|week| week.total).max()?;
    let (first, last) = (shown.first()?.start, shown.last()?.start);
    let values: Vec<Option<f32>> = shown
        .iter()
        .map(|week| week.total.map(|total| (total.as_f64() / most.as_f64().max(f64::MIN_POSITIVE)) as f32))
        .collect();
    let theme = cx.theme();
    let (muted, colour) = (theme.muted_foreground, analytics::bar_colour(theme));
    let bars = canvas(|_, _, _| (), move |bounds, _, window, _| {
        let count = values.len();
        if count == 0 {
            return;
        }
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        let slot = width / count as f32;
        let bar = (slot - ui::ANALYTICS_BAR_GAP).clamp(1., ui::ANALYTICS_BAR_MAX_WIDTH);
        for (at, value) in values.iter().enumerate() {
            let Some(value) = value else {
                continue;
            };
            let tall = (value * height).max(1.);
            let origin = point(
                bounds.origin.x + px(at as f32 * slot + (slot - bar) / 2.),
                bounds.origin.y + px(height - tall),
            );
            window.paint_quad(fill(Bounds::new(origin, size(px(bar), px(tall))), colour).corner_radii(px(ui::ANALYTICS_BAR_RADIUS)));
        }
    })
    .w_full()
    .h(px(ui::ANALYTICS_BARS_HEIGHT));
    Some(
        v_flex()
            .flex_none()
            .h(px(ui::ANALYTICS_CHART_HEIGHT))
            .gap_1()
            .overflow_hidden()
            .text_xs()
            .text_color(muted)
            .child(
                h_flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().child(chart_title(metric)))
                    .child(div().flex_none().child(format!("Most in a week: {}", most.grouped()))),
            )
            .child(bars)
            .child(
                h_flex()
                    .justify_between()
                    .child(post_plan::short_date(first, today))
                    .child(post_plan::short_date(last, today)),
            )
            .into_any_element(),
    )
}

/// The line over the chart.
fn chart_title(metric: usize) -> String {
    format!("{} per week", METRIC_LABELS[metric.min(METRIC_LABELS.len() - 1)])
}

/// One sentence, and a button for the next step when there is one.
fn empty_state(text: impl Into<SharedString>, button: Option<Button>, cx: &App) -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .p(px(ui::ANALYTICS_PADDING))
        .child(
            div()
                .max_w(px(ui::POST_EMPTY_MAX_WIDTH))
                .text_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text.into()),
        )
        .children(button)
        .into_any_element()
}
