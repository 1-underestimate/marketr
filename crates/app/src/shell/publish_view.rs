//! What posting through Postiz looks like (`publish` holds the state and
//! the actions): the row of a Post Draft, the confirmation's list, the
//! schedule form and the Posting group of Settings.
//!
//! Without a saved connection the row is absent and a post looks and works
//! as before.

use app_core::posts::{Day, PostStatus};
use chrono::{Local, NaiveTime, Timelike as _};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    calendar::Date as PickerDate,
    date_picker::{DatePicker, DatePickerState},
    h_flex,
    input::{Input, InputState},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::overlays;
use super::post_doc::{PostDoc, from_picker, to_picker};
use super::publish::{Channels, Connection, Line, Publishing, lines, sent_time};
use super::settings;
use crate::publish::{self, CLOUD_ADDRESS, Confirmation, LOCAL_ADDRESS};
use crate::social;
use crate::ui;

// --- The row of a post ------------------------------------------------------------

/// The Postiz row of an open post, above the hand-posting buttons: the
/// channels it goes to, Post now and Schedule..., or where it went. `None`
/// without a saved connection.
pub(super) fn row(doc: &PostDoc, cx: &mut Context<PostDoc>) -> Option<AnyElement> {
    let publishing = cx.try_global::<Publishing>()?;
    if !publishing.is_connected() {
        return None;
    }
    let theme = cx.theme();
    let (muted, border) = (theme.muted_foreground, theme.border);
    let busy = publishing.busy;
    let rel = doc.rel().map(str::to_string);
    let results = rel
        .as_ref()
        .and_then(|rel| publishing.results.get(rel))
        .cloned()
        .unwrap_or_default();
    let label = || div().flex_none().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(muted).child("Postiz");
    let frame = |content: AnyElement| -> AnyElement {
        v_flex()
            .id("post-postiz")
            .flex_none()
            .gap(px(ui::PUBLISH_GAP))
            .p(px(ui::PUBLISH_PADDING))
            .rounded(px(ui::ROW_RADIUS))
            .border_1()
            .border_color(border)
            .child(content)
            .into_any_element()
    };

    let Some(rel) = rel else {
        let note = div().text_xs().text_color(muted).child("Give the post a title or a text; then it can go to Postiz.");
        return Some(frame(h_flex().gap(px(ui::PUBLISH_GAP)).child(label()).child(note).into_any_element()));
    };

    if !matches!(publishing.channels, Channels::Loaded(_)) {
        let failed = match &publishing.channels {
            Channels::Failed(why) => Some(why.clone()),
            _ => None,
        };
        let head = h_flex()
            .gap(px(ui::PUBLISH_GAP))
            .items_center()
            .child(label())
            .child(div().flex_1().min_w_0().text_xs().text_color(muted).child("Your channels are not listed yet."))
            .child(
                Button::new("postiz-load")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path("icons/refresh-cw.svg"))
                    .label("Load channels")
                    .disabled(busy.is_some())
                    .on_click(cx.listener(|_, _, window, cx| {
                        Publishing::ask(window, cx, |shell, window, cx| shell.postiz_channels(window, cx));
                    })),
            );
        let mut body = v_flex().gap(px(ui::PUBLISH_GAP)).child(head);
        if let Some(why) = failed {
            body = body.child(lines(&[Line { text: why, bad: true }], cx));
        }
        return Some(frame(body.into_any_element()));
    }

    let sent = doc.sent();
    let post = doc.post();
    let mut body = v_flex().gap(px(ui::PUBLISH_GAP));

    // Where it went.
    if sent.is_sent() {
        let when = sent_time(&sent).unwrap_or_else(|| "an unknown time".to_string());
        let n = sent.postiz.len();
        let channels = if n == 1 { "1 channel".to_string() } else { format!("{n} channels") };
        let scheduled = post.status == PostStatus::Scheduled;
        let text = if scheduled {
            format!("Scheduled for {when} on {channels}")
        } else {
            format!("Went to Postiz for {when}, on {channels}")
        };
        let mut head = h_flex()
            .gap(px(ui::PUBLISH_GAP))
            .items_center()
            .child(label())
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .items_center()
                    .text_xs()
                    .when(scheduled, |line| line.child(Icon::default().path("icons/clock.svg").xsmall()))
                    .child(text),
            )
            .child(
                Button::new("postiz-refresh")
                    .ghost()
                    .xsmall()
                    .icon(Icon::default().path("icons/refresh-cw.svg"))
                    .label("Refresh")
                    .tooltip("Ask Postiz whether it is out")
                    .disabled(busy.is_some())
                    .on_click(cx.listener(|_, _, window, cx| {
                        let doc = cx.entity();
                        Publishing::ask(window, cx, move |shell, window, cx| shell.postiz_refresh(&doc, window, cx));
                    })),
            );
        if scheduled {
            head = head.child(
                Button::new("postiz-unschedule")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path("icons/calendar-x.svg"))
                    .label("Unschedule")
                    .disabled(busy.is_some())
                    .on_click(cx.listener(|_, _, window, cx| {
                        let doc = cx.entity();
                        Publishing::ask(window, cx, move |shell, window, cx| shell.postiz_unschedule(&doc, window, cx));
                    })),
            );
        }
        body = body.child(head);
        if !results.is_empty() {
            body = body.child(lines(&results, cx));
        }
        if scheduled {
            return Some(frame(body.into_any_element()));
        }
    }

    // What goes where.
    let channels = publishing.channel_list();
    let picks = publishing.picks(&rel);
    let plan = publish::plan(post, &[], None, channels, &picks);
    let card = ui::card(cx);
    let fg = cx.theme().foreground;
    let mut chips = h_flex().flex_1().min_w_0().flex_wrap().gap(px(ui::PUBLISH_GAP)).items_center();
    if !sent.is_sent() {
        chips = chips.child(label());
    }
    // The post's platforms; the other channels are switches further on.
    for target in plan.targets.iter().filter(|target| target.platform.is_some()) {
        let options = target.platform.map_or(0, |platform| publish::channels_for(channels, platform).len());
        let site = target.platform.and_then(social::site);
        let text = format!("{}: {}", target.channel.platform_name(), target.channel.label());
        let mut chip = channel_chip(
            SharedString::from(format!("postiz-to-{}", target.channel.id)),
            site.map(|site| mark(site, card, fg)),
            text,
            true,
            cx,
        );
        if options > 1
            && let Some(platform) = target.platform
        {
            let rel = rel.clone();
            chip = chip
                .child(Icon::default().path("icons/chevrons-up-down.svg").xsmall())
                .cursor_pointer()
                .tooltip(move |window, cx| {
                    Tooltip::new(format!("{options} accounts in Postiz: click for the next")).build(window, cx)
                })
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.global_mut::<Publishing>().next_channel(&rel, platform);
                }));
        }
        chips = chips.child(chip);
    }
    for left in &plan.left_out {
        let reason = left.reason.clone();
        let short = if reason.starts_with("Needs options") {
            "needs options set in Postiz"
        } else if reason.starts_with("No channel") {
            "no channel in Postiz"
        } else if reason.starts_with("Needs a picture") {
            "needs a picture or a video"
        } else {
            "not included"
        };
        let name = left.name.split(':').next().unwrap_or_default().to_string();
        let chip = channel_chip(
            SharedString::from(format!("postiz-left-{name}")),
            None,
            format!("{name}: {short}"),
            false,
            cx,
        )
        .tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx));
        chips = chips.child(chip);
    }
    // Channels of platforms the app does not know: chosen per post.
    for other in publish::other_channels(channels) {
        let on = picks.extra.iter().any(|id| *id == other.id);
        let id = other.id.clone();
        let rel = rel.clone();
        let chip = channel_chip(
            SharedString::from(format!("postiz-extra-{}", other.id)),
            Some(Icon::default().path(if on { "icons/check.svg" } else { "icons/plus.svg" }).xsmall()),
            format!("{}: {}", other.platform_name(), other.label()),
            on,
            cx,
        )
        .cursor_pointer()
        .tooltip(move |window, cx| {
            Tooltip::new(if on { "Click to leave it out" } else { "Click to send there too" }).build(window, cx)
        })
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.global_mut::<Publishing>().toggle_extra(&rel, &id);
        }));
        chips = chips.child(chip);
    }
    let none = plan.targets.is_empty();
    let buttons = h_flex()
        .flex_none()
        .gap(px(ui::PUBLISH_GAP))
        .items_center()
        .children(busy.map(|what| div().text_xs().text_color(muted).child(what)))
        .child(
            Button::new("postiz-now")
                .outline()
                .xsmall()
                .icon(Icon::default().path("icons/send.svg"))
                .label("Post now")
                .disabled(none || busy.is_some())
                .on_click(cx.listener(|doc, _, window, cx| {
                    // The same yes first as Open all, when posts need one.
                    doc.asking_first(
                        "Post now",
                        |_, window, cx| {
                            let doc = cx.entity();
                            Publishing::ask(window, cx, move |shell, window, cx| shell.postiz_post_now(&doc, window, cx));
                        },
                        window,
                        cx,
                    );
                })),
        )
        .child(
            Button::new("postiz-schedule")
                .outline()
                .xsmall()
                .icon(Icon::default().path("icons/calendar-clock.svg"))
                .label("Schedule...")
                .disabled(none || busy.is_some())
                .on_click(cx.listener(|doc, _, window, cx| {
                    doc.asking_first(
                        "Schedule...",
                        |_, window, cx| {
                            let doc = cx.entity();
                            Publishing::ask(window, cx, move |shell, window, cx| shell.postiz_schedule(&doc, window, cx));
                        },
                        window,
                        cx,
                    );
                })),
        );
    body = body.child(h_flex().w_full().flex_wrap().gap(px(ui::PUBLISH_GAP)).items_center().child(chips).child(buttons));
    if !sent.is_sent() && !results.is_empty() {
        body = body.child(lines(&results, cx));
    }
    Some(frame(body.into_any_element()))
}

/// A channel in the row: its mark, its name; filled quietly when it is
/// sent to, muted when not.
fn channel_chip(id: SharedString, icon: Option<Icon>, text: String, on: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (fill, border, fg, muted) = (theme.secondary, theme.border, theme.foreground, theme.muted_foreground);
    h_flex()
        .id(id)
        .flex_none()
        .h(px(ui::POST_TOGGLE_HEIGHT))
        .px_2()
        .gap_1()
        .items_center()
        .rounded(px(ui::PILL_RADIUS))
        .border_1()
        .border_color(border)
        .text_xs()
        .map(|chip| if on { chip.bg(fill).text_color(fg) } else { chip.text_color(muted) })
        .children(icon)
        .child(text)
}

/// A site's mark in its own colour, or the text colour where its own would
/// not show.
fn mark(site: &social::Site, behind: Hsla, fallback: Hsla) -> Icon {
    Icon::default()
        .path(site.icon)
        .size(px(ui::POST_MARK_SIZE))
        .flex_none()
        .text_color(ui::mark_colour(site.accent, behind, fallback))
}

// --- The confirmation -------------------------------------------------------------

/// The confirmation's body: each channel with what goes there, when, and
/// what is not included.
pub(super) fn confirmation_body(confirmation: &Confirmation, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (muted, warning) = (theme.muted_foreground, theme.warning);
    let channels = v_flex().gap_1().children(confirmation.lines.iter().map(|(name, detail, over)| {
        v_flex()
            .child(div().text_sm().child(name.clone()))
            .child(div().text_xs().text_color(if *over { warning } else { muted }).child(detail.clone()))
    }));
    // What "Before it goes out" finds, said at the moment of sending.
    let findings = (!confirmation.findings.is_empty()).then(|| {
        v_flex()
            .gap_0p5()
            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(warning).child(format!(
                "Things to look at before it goes out: {}",
                confirmation.findings.len()
            )))
            .children(confirmation.findings.iter().map(|line| div().text_xs().child(line.clone())))
    });
    let left = (!confirmation.left_out.is_empty()).then(|| {
        v_flex()
            .gap_0p5()
            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Not included"))
            .children(
                confirmation
                    .left_out
                    .iter()
                    .map(|line| div().text_xs().text_color(muted).child(line.clone())),
            )
    });
    v_flex()
        .id("postiz-confirmation")
        .max_h(px(ui::PUBLISH_CONFIRM_MAX_HEIGHT))
        .overflow_y_scroll()
        .gap_3()
        .child(channels)
        .children(findings)
        .child(
            v_flex()
                .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("When"))
                .child(div().text_xs().text_color(muted).child(confirmation.when.clone())),
        )
        .children(left)
        .into_any_element()
}

// --- The schedule form --------------------------------------------------------------

/// The day and the time a post is scheduled for.
pub(super) struct ScheduleForm {
    doc: Entity<PostDoc>,
    date: Entity<DatePickerState>,
    time: Entity<InputState>,
    error: Option<String>,
}

/// Opens the schedule form for `doc`, on its day (or today) at the next
/// whole hour.
pub(super) fn open_schedule_form(doc: Entity<PostDoc>, day: Option<Day>, window: &mut Window, cx: &mut App) {
    let today = crate::post_plan::today();
    let day = day.filter(|day| *day >= today).unwrap_or(today);
    let next_hour = (Local::now().hour() + 1) % 24;
    let form = cx.new(|cx| {
        let date = cx.new(|cx| {
            DatePickerState::new(window, cx)
                .date_format("%Y-%m-%d")
                .first_day_of_week(jiff::civil::Weekday::Monday)
        });
        date.update(cx, |date, cx| date.set_date(PickerDate::Single(to_picker(day)), window, cx));
        let time = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("10:00")
                .default_value(format!("{next_hour}:00"))
        });
        ScheduleForm {
            doc,
            date,
            time,
            error: None,
        }
    });
    overlays::open_form("Schedule this post", ui::PUBLISH_FORM_WIDTH, form.into(), window, cx);
}

impl ScheduleForm {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let day = self.date.read(cx).date().start().and_then(from_picker);
        let time = publish::parse_clock(&self.time.read(cx).value());
        let (day, time): (Day, NaiveTime) = match (day, time) {
            (None, _) => return self.fail("Choose a day.", cx),
            (_, None) => return self.fail("Type a time as hours and minutes, like 10:00 or 21:30.", cx),
            (Some(day), Some(time)) => (day, time),
        };
        let doc = self.doc.clone();
        let form = cx.weak_entity();
        Publishing::ask(window, cx, move |shell, window, cx| {
            if let Err(why) = shell.postiz_schedule_at(&doc, day, time, window, cx) {
                let _ = form.update(cx, |form, cx| form.fail(why, cx));
            }
        });
    }

    fn fail(&mut self, why: impl Into<String>, cx: &mut Context<Self>) {
        self.error = Some(why.into());
        cx.notify();
    }
}

impl Render for ScheduleForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .items_end()
                    .child(
                        v_flex()
                            .flex_1()
                            .gap_1()
                            .child(div().text_xs().text_color(muted).child("Day"))
                            .child(DatePicker::new(&self.date).small()),
                    )
                    .child(
                        v_flex()
                            .w(px(ui::PUBLISH_TIME_WIDTH))
                            .gap_1()
                            .child(div().text_xs().text_color(muted).child("Time"))
                            .child(Input::new(&self.time).small()),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child("Your clock. Postiz posts it then; the app does not need to be open."),
            )
            .children(self.error.clone().map(|error| div().text_xs().text_color(danger).child(error)))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("postiz-form-cancel")
                            .ghost()
                            .small()
                            .label("Cancel")
                            .on_click(|_, window, cx| overlays::close_form(window, cx)),
                    )
                    .child(
                        Button::new("postiz-form-continue")
                            .primary()
                            .small()
                            .label("Continue")
                            .on_click(cx.listener(|form, _, window, cx| form.submit(window, cx))),
                    ),
            )
    }
}

// --- Settings -----------------------------------------------------------------------

/// The Posting group of Settings: the Postiz address, the key, Test
/// connection and what it found.
pub(super) struct PostingSettings {
    address: Entity<InputState>,
    key: Entity<InputState>,
    _observe: Subscription,
}

impl PostingSettings {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved = cx
            .try_global::<Publishing>()
            .and_then(|publishing| publishing.address().map(str::to_string))
            .unwrap_or_default();
        let address = cx.new(|cx| InputState::new(window, cx).placeholder(CLOUD_ADDRESS).default_value(saved));
        let key = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("Paste the API key"));
        Self {
            address,
            key,
            _observe: cx.observe_global::<Publishing>(|_, cx| cx.notify()),
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let address = self.address.read(cx).value().to_string();
        let key = publish::ApiKey::new(self.key.read(cx).value().to_string());
        // The field lets go of the key at once.
        self.key.update(cx, |key, cx| key.set_value("", window, cx));
        Publishing::ask(window, cx, move |shell, window, cx| shell.postiz_save(address, key, window, cx));
    }
}

impl Render for PostingSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(publishing) = cx.try_global::<Publishing>() else {
            return div().into_any_element();
        };
        let connected = publishing.is_connected();
        let busy = publishing.busy.is_some();
        let state = match &publishing.connection {
            Connection::Reading => "Reading...".to_string(),
            Connection::None => "Not set".to_string(),
            Connection::Saved(_) => "Set".to_string(),
            Connection::Failed(why) => why.clone(),
        };
        let test = publishing.test.clone();
        let found: Vec<String> = match &publishing.channels {
            Channels::Loaded(channels) => channels
                .iter()
                .map(|channel| {
                    let mut line = format!("{}: {}", channel.platform_name(), channel.label());
                    if channel.disabled {
                        line.push_str(" (disabled in Postiz)");
                    } else if channel.platform().is_none() {
                        line.push_str(" (chosen per post)");
                    }
                    line
                })
                .collect(),
            _ => Vec::new(),
        };
        let muted = cx.theme().muted_foreground;
        let field = |input: &Entity<InputState>| div().w(px(ui::PUBLISH_FIELD_WIDTH)).child(Input::new(input).small());
        let key_control = h_flex()
            .gap_2()
            .items_center()
            .child(div().text_xs().text_color(muted).child(state))
            .when(connected, |row| {
                row.child(
                    Button::new("postiz-remove")
                        .ghost()
                        .xsmall()
                        .label("Remove")
                        .tooltip("Delete the key from the Credential Manager")
                        .on_click(cx.listener(|_, _, window, cx| {
                            Publishing::ask(window, cx, |shell, _, cx| shell.postiz_remove(cx));
                        })),
                )
            });
        let buttons = h_flex()
            .gap_2()
            .child(
                Button::new("postiz-save")
                    .outline()
                    .small()
                    .label(if connected { "Save" } else { "Connect..." })
                    .on_click(cx.listener(|view, _, window, cx| view.save(window, cx))),
            )
            .child(
                Button::new("postiz-test")
                    .outline()
                    .small()
                    .icon(Icon::default().path("icons/plug-zap.svg"))
                    .label("Test connection")
                    .disabled(!connected || busy)
                    .on_click(cx.listener(|_, _, window, cx| {
                        Publishing::ask(window, cx, |shell, window, cx| shell.postiz_channels(window, cx));
                    })),
            );
        v_flex()
            .gap(px(ui::SETTINGS_ROW_GAP))
            .child(settings::row(
                "Postiz address",
                "Cloud: https://api.postiz.com/public/v1. Your own: http://localhost:5000/api/public/v1 or its https address.",
                field(&self.address).into_any_element(),
                cx,
            ))
            .child(settings::row(
                "API key",
                "From Postiz: Settings, Public API. Kept in Windows' Credential Manager, nowhere else.",
                v_flex()
                    .items_end()
                    .gap_1()
                    .child(field(&self.key))
                    .child(key_control)
                    .into_any_element(),
                cx,
            ))
            .child(buttons)
            .children(test.map(|line| lines(&[line], cx)))
            .when(!found.is_empty(), |group| {
                group.child(
                    v_flex()
                        .id("postiz-found")
                        .max_h(px(ui::PUBLISH_FOUND_MAX_HEIGHT))
                        .overflow_y_scroll()
                        .gap_0p5()
                        .children(found.into_iter().map(|line| div().text_xs().child(line))),
                )
            })
            .child(div().text_xs().text_color(muted).child(format!(
                "Nothing is sent until you press Post now or Schedule in a post. Self-hosted on this computer: {LOCAL_ADDRESS}."
            )))
            .into_any_element()
    }
}

