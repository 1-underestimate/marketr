//! A posted post's numbers, in its Post Draft pane: the newest numbers per
//! platform as quiet text, and a row in place (no dialog) to write down the
//! numbers of one platform on one day.
//!
//! Adding a row is a change to the post like any other: the row goes into
//! the file's text the post holds (`PostFile::with_result`: one line of the
//! table, nothing else), and that text is written by the post's own save,
//! through the notes' writer with the file's stamp (never over a change made
//! elsewhere; the file keeps its line ends). What the user had not saved yet
//! goes out in the same write. Nothing here asks a platform anything: the
//! user reads each platform's own screen and types a few numbers.

use app_core::posts::results::{NewResult, Number};
use app_core::posts::{Day, PostFile, PostStatus};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    calendar::Date as PickerDate,
    date_picker::{DatePicker, DatePickerEvent, DatePickerState},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::*;

use super::{LoadState, PostDoc, PostEvent, from_picker, to_picker};
use crate::post_flow;
use crate::post_plan::{self, platforms};
use crate::social;
use crate::ui;

/// Key context of the Add results row: Esc closes it.
const RESULTS_CONTEXT: &str = "PostResults";

actions!(post_results, [CancelResults]);

/// Esc closes the Add results row, even from a number field with text in
/// it: that binding sits at the depth of the field, as the palette's does.
pub(in crate::shell) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", CancelResults, Some(RESULTS_CONTEXT)),
        KeyBinding::new("escape", CancelResults, Some("PostResults > Input")),
    ]);
}

/// The Add results row, and the note waiting for the row to be on disk.
pub(super) struct ResultsState {
    /// Whether the row to add a result shows.
    open: bool,
    /// The day the numbers are from; the picker shows it.
    day: Option<Day>,
    date: Entity<DatePickerState>,
    /// The platform the numbers are from; one of `results_platforms`.
    platform: String,
    /// One field per number column the row offers.
    fields: Vec<(String, Entity<InputState>)>,
    /// Why the last Add did not go, or nothing.
    error: Option<String>,
    /// Goes up each time a row is added. A save queued before it carries a
    /// text without the row: when it finishes, that text must not become
    /// the file the post goes on from.
    pub(super) generation: u64,
    /// Said once the change that holds the row is written: its revision,
    /// and the platform's name.
    pending: Option<(u64, String)>,
    _date: Subscription,
    /// The fields' subscriptions, dropped with the fields.
    field_subscriptions: Vec<Subscription>,
}

impl ResultsState {
    /// The row closed, with a date picker.
    pub(super) fn new(window: &mut Window, cx: &mut Context<PostDoc>) -> Self {
        let date = cx.new(|cx| {
            DatePickerState::new(window, cx)
                .date_format("%Y-%m-%d")
                .first_day_of_week(jiff::civil::Weekday::Monday)
        });
        let subscription = cx.subscribe_in(&date, window, |doc, _, event: &DatePickerEvent, _, cx| {
            let DatePickerEvent::Change(value) = event;
            // The row's own day, not the post's.
            doc.results.day = value.start().and_then(|value| from_picker(value.date()));
            cx.notify();
        });
        Self {
            open: false,
            day: None,
            date,
            platform: String::new(),
            fields: Vec::new(),
            error: None,
            generation: 0,
            pending: None,
            _date: subscription,
            field_subscriptions: Vec::new(),
        }
    }
}

impl PostDoc {
    /// Shows the row to add a result: today's date, the post's platforms
    /// (the showing tab's first) and a field per number column, the cursor
    /// in the first. Why it can not, in words: the post is not posted, has
    /// no file yet, or its table needs fixing by hand.
    pub(in crate::shell) fn open_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Result<(), &'static str> {
        if self.load != LoadState::Ready || self.post.status != PostStatus::Posted {
            return Err("Results are written for a posted post. Mark it as posted first.");
        }
        if self.file.is_none() || self.rel.is_none() {
            return Err("This post has no file yet. Give it a title or a text first.");
        }
        if !self.post.results.can_add() {
            return Err("This post's results table can not be read. Fix it in the file by hand.");
        }
        if self.results.open {
            self.focus_first_result_field(window, cx);
            return Ok(());
        }
        let choices = self.results_platforms();
        let platform = self
            .tab
            .filter(|id| choices.iter().any(|choice| choice == id))
            .map(str::to_string)
            .or_else(|| choices.first().cloned())
            .unwrap_or_default();
        self.results.field_subscriptions.clear();
        let mut fields = Vec::new();
        for name in self.post.results.fields() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(name.to_lowercase()));
            let subscription = cx.subscribe_in(&input, window, |doc, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let value = input.read(cx).value().to_string();
                    let clean = clean_number(&value);
                    if clean != value {
                        let input = input.clone();
                        // Setting the value inside its own Change would
                        // borrow it again; after this frame it is free.
                        cx.defer_in(window, move |_, window, cx| {
                            input.update(cx, |input, cx| input.set_value(clean, window, cx));
                        });
                    }
                }
                InputEvent::PressEnter { .. } => doc.add_result(cx),
                InputEvent::Blur | InputEvent::Focus => {}
            });
            self.results.field_subscriptions.push(subscription);
            fields.push((name, input));
        }
        self.results.fields = fields;
        let today = post_plan::today();
        self.results.day = Some(today);
        self.results.date.update(cx, |date, cx| {
            date.set_date(PickerDate::Single(to_picker(today)), window, cx);
        });
        self.results.platform = platform;
        self.results.error = None;
        self.results.open = true;
        self.focus_first_result_field(window, cx);
        cx.notify();
        Ok(())
    }

    fn focus_first_result_field(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, input)) = self.results.fields.first() {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
    }

    /// Closes the row, keeping nothing typed in it.
    fn close_results(&mut self, cx: &mut Context<Self>) {
        if self.results.open {
            self.results.open = false;
            self.results.fields.clear();
            self.results.field_subscriptions.clear();
            self.results.error = None;
            cx.notify();
        }
    }

    /// The platforms a row can be about: the post's, in the sites' order,
    /// with the showing tab's first; a post with none gets them all.
    fn results_platforms(&self) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        if let Some(tab) = self.tab
            && self.post.has_platform(tab)
        {
            ids.push(tab.to_string());
        }
        for site in social::SITES {
            if self.post.has_platform(site.id) && !ids.iter().any(|id| id == site.id) {
                ids.push(site.id.to_string());
            }
        }
        if ids.is_empty() {
            ids.extend(social::SITES.iter().map(|site| site.id.to_string()));
        }
        ids
    }

    /// The row typed now, or why it can not be added.
    fn typed_result(&self, cx: &App) -> Result<NewResult, String> {
        let Some(date) = self.results.day else {
            return Err("Pick the day the numbers are from.".to_string());
        };
        let platform = self.results.platform.trim();
        if platform.is_empty() {
            return Err("Pick the platform the numbers are from.".to_string());
        }
        let mut values = Vec::new();
        for (name, input) in &self.results.fields {
            let text = input.read(cx).value().trim().to_string();
            if text.is_empty() {
                continue;
            }
            let Some(number) = Number::parse(&text) else {
                return Err(format!("Not a number: {text}"));
            };
            values.push((name.clone(), number));
        }
        if values.is_empty() {
            return Err("Type at least one number.".to_string());
        }
        Ok(NewResult {
            date,
            platform: platform.to_string(),
            values,
        })
    }

    /// Adds the typed row to the post's table and saves the post (Enter, or
    /// Add). The row closes and shows the new numbers at once; the status
    /// bar says so when the file has them.
    fn add_result(&mut self, cx: &mut Context<Self>) {
        if !self.results.open {
            return;
        }
        let refused = match (&self.load, self.trouble, &self.file, &self.rel) {
            (LoadState::Ready, None, Some(_), Some(_)) => None,
            (LoadState::Ready, Some(_), _, _) => Some("This post and its file disagree. Sort that out first."),
            _ => Some("This post has no file yet. Give it a title or a text first."),
        };
        if let Some(reason) = refused {
            self.results.error = Some(reason.to_string());
            cx.notify();
            return;
        }
        let new = match self.typed_result(cx) {
            Ok(new) => new,
            Err(error) => {
                self.results.error = Some(error);
                cx.notify();
                return;
            }
        };
        let Some(file) = &self.file else {
            return;
        };
        // What would be saved now, with the row added to its table.
        let current = file.render(&self.post, platforms());
        let added = PostFile::parse(&current, platforms())
            .ok_or_else(|| "This file is no longer a post.".to_string())
            .and_then(|file| file.with_result(&new).map_err(|error| error.to_string()));
        let text = match added {
            Ok(text) => text,
            Err(error) => {
                self.results.error = Some(error);
                cx.notify();
                return;
            }
        };
        let Some(file) = PostFile::parse(&text, platforms()) else {
            return;
        };
        self.post.results = file.results().clone();
        self.file = Some(file);
        self.results.generation += 1;
        self.revision += 1;
        self.results.pending = Some((self.revision, post_flow::platform_name(&new.platform).to_string()));
        self.close_results(cx);
        cx.emit(PostEvent::Changed);
        self.save(false, cx);
        cx.notify();
    }

    /// A save of `revision` is on disk: the row it holds is said.
    pub(super) fn results_written(&mut self, revision: u64, cx: &mut Context<Self>) {
        if let Some((at, platform)) = &self.results.pending
            && revision >= *at
        {
            cx.emit(PostEvent::Note(saved_note(platform)));
            self.results.pending = None;
        }
    }

    /// The posted post's row of results, when it has one to show.
    pub(super) fn render_results(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.post.status != PostStatus::Posted {
            return None;
        }
        let theme = cx.theme();
        let (fg, muted, warning) = (theme.foreground, theme.muted_foreground, theme.warning);
        let results = &self.post.results;
        let can_add = results.can_add() && self.file.is_some() && self.rel.is_some();
        let mut head = h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .text_xs()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child("Results"),
            );
        if results.unreadable > 0 {
            head = head.child(div().text_color(warning).child(unreadable_line(results.unreadable)));
        }
        head = head.child(div().flex_1()).child(
            Button::new("post-results-add")
                .outline()
                .xsmall()
                .icon(Icon::default().path(post_flow::ICON_ADD))
                .label("Add results")
                .tooltip(if can_add {
                    "Write down this post's numbers from a platform"
                } else if results.can_add() {
                    "Give the post a title or a text first, so it has its file"
                } else {
                    "The results table needs fixing by hand in the file"
                })
                .disabled(!can_add || self.results.open)
                .on_click(cx.listener(|doc, _, window, cx| {
                    if let Err(reason) = doc.open_results(window, cx) {
                        cx.emit(PostEvent::Note(reason.to_string()));
                    }
                })),
        );
        let mut body = v_flex()
            .flex_none()
            .gap(px(ui::RESULT_ROW_GAP))
            .child(head);
        if !results.can_add() {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(warning)
                    .child("The results table can not be read. Fix it in the file by hand."),
            );
        } else if results.is_empty() {
            body = body.child(div().text_xs().text_color(muted).child("No results yet."));
        } else {
            for row in results.newest() {
                let name = post_flow::platform_name(&row.platform).to_string();
                let numbers: Vec<String> = results
                    .columns
                    .iter()
                    .filter_map(|column| {
                        let number = results.value(row, column)?;
                        Some(format!("{} {}", number.grouped(), column.to_lowercase()))
                    })
                    .collect();
                let line = if numbers.is_empty() {
                    "No numbers".to_string()
                } else {
                    numbers.join(" · ")
                };
                body = body.child(
                    h_flex()
                        .gap_2()
                        .items_start()
                        .text_xs()
                        .child(div().flex_none().text_color(fg).child(name))
                        .child(div().text_color(muted).child(row.date.to_string()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .text_color(muted)
                                .child(line),
                        ),
                );
            }
        }
        if self.results.open {
            body = body.child(self.render_results_form(cx));
        }
        Some(body.into_any_element())
    }

    fn render_results_form(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (muted, warning, fill) = (theme.muted_foreground, theme.warning, theme.secondary);
        let fields = self.results.fields.iter().map(|(name, input)| {
            h_flex()
                .flex_none()
                .gap_1()
                .items_center()
                .text_xs()
                .text_color(muted)
                .child(name.to_lowercase())
                .child(div().w(px(ui::RESULT_FIELD_WIDTH)).child(Input::new(input).small()))
        });
        let error = self.results.error.clone().map(|error| {
            div()
                .flex_none()
                .text_xs()
                .text_color(warning)
                .child(error)
        });
        v_flex()
            .id("post-results-form")
            .key_context(RESULTS_CONTEXT)
            .on_action(cx.listener(|doc, _: &CancelResults, _, cx| doc.close_results(cx)))
            .flex_none()
            .gap(px(ui::POST_ROW_GAP))
            .p(px(ui::POST_BOX_PADDING))
            .rounded(px(ui::ROW_RADIUS))
            .bg(fill)
            .child(
                h_flex()
                    .flex_none()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        div().w(px(ui::POST_DATE_WIDTH)).child(
                            DatePicker::new(&self.results.date)
                                .small()
                                .cleanable(false),
                        ),
                    )
                    .child(self.render_results_platform(cx)),
            )
            .child(h_flex().flex_none().flex_wrap().gap(px(ui::POST_ROW_GAP)).items_center().children(fields))
            .children(error)
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("post-results-save")
                            .outline()
                            .xsmall()
                            .icon(Icon::default().path(post_flow::ICON_ADD))
                            .label("Add")
                            .tooltip("Add these numbers to the post's results (Enter)")
                            .on_click(cx.listener(|doc, _, _, cx| doc.add_result(cx))),
                    )
                    .child(
                        Button::new("post-results-cancel")
                            .ghost()
                            .xsmall()
                            .label("Cancel")
                            .tooltip("Close without adding (Esc)")
                            .on_click(cx.listener(|doc, _, _, cx| doc.close_results(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_results_platform(&self, cx: &mut Context<Self>) -> AnyElement {
        let choices = self.results_platforms();
        let current = self.results.platform.clone();
        let label = post_flow::platform_name(&current).to_string();
        let doc = cx.entity().downgrade();
        Button::new("post-results-platform")
            .outline()
            .xsmall()
            .label(label)
            .icon(Icon::default().path(post_flow::ICON_MENU))
            .tooltip("The platform these numbers are from")
            .dropdown_menu(move |mut menu, _, _| {
                for id in &choices {
                    let (doc, id) = (doc.clone(), id.clone());
                    let checked = id == current;
                    menu = menu.item(
                        PopupMenuItem::new(post_flow::platform_name(&id).to_string())
                            .checked(checked)
                            .on_click(move |_, _, cx| {
                                let id = id.clone();
                                let _ = doc.update(cx, |doc, cx| {
                                    doc.results.platform = id;
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    }
}

/// What a number field keeps of what is typed: digits, `,` and `.`, and
/// `k` or `m` (a capital one is made small).
pub(super) fn clean_number(text: &str) -> String {
    text.chars()
        .map(|c| c.to_ascii_lowercase())
        .filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | 'k' | 'm'))
        .collect()
}

/// Beside the numbers when some rows of the table could not be read. The
/// count stands apart, so the sentence has one form (design.md, section 9).
pub(super) fn unreadable_line(rows: usize) -> String {
    format!("Rows that could not be read: {rows}")
}

/// The status bar's note once a row is on disk.
pub(super) fn saved_note(platform: &str) -> String {
    format!("Results saved for {platform}.")
}

#[cfg(test)]
mod tests {
    use super::*;
    // `gpui_kit::*` also exports GPUI's `test` attribute; keep the built-in one.
    use core::prelude::v1::test;

    #[test]
    fn a_number_field_keeps_only_what_a_number_needs() {
        assert_eq!(clean_number("1.2k views"), "1.2k");
        assert_eq!(clean_number("1 200"), "1200");
        // Letter by letter: the k of "likes" stays. The field shows what
        // it kept, so the user sees it before Enter.
        assert_eq!(clean_number("1,200 likes"), "1,200k");
        assert_eq!(clean_number("abc"), "");
        assert_eq!(clean_number("4.5M"), "4.5m");
        assert_eq!(clean_number("-3"), "3");
        assert_eq!(clean_number("１２"), "");
    }

    #[test]
    fn what_a_cleaned_field_keeps_reads_as_a_number() {
        for text in ["1200", "1,200", "1.2k", "3m", "4.5", "1.2K"] {
            assert!(Number::parse(&clean_number(text)).is_some(), "{text}");
        }
    }

    #[test]
    fn the_escape_bindings_parse() {
        // `KeyBinding::new` panics on a bad context, at start-up.
        assert!(KeyBindingContextPredicate::parse(RESULTS_CONTEXT).is_ok());
        assert!(KeyBindingContextPredicate::parse("PostResults > Input").is_ok());
    }

    #[test]
    fn the_lines_name_the_count_and_the_platform() {
        assert_eq!(unreadable_line(2), "Rows that could not be read: 2");
        assert_eq!(saved_note("Instagram"), "Results saved for Instagram.");
    }
}
