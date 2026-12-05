//! A posted post's numbers, in its Post Draft pane: the newest numbers per
//! platform as quiet text, and a row in place (no dialog) to write down the
//! numbers of one platform on one day.
//!
//! A row is added by `Workspace::add_post_result`, which rewrites only the
//! table's line and never over a change made elsewhere. The save goes
//! through the same writer as the post's own saves, in order: what is unsaved
//! of the post is written first (the row is added to that text), then the
//! file is read back and the post shows it. Nothing here asks a platform
//! anything: the user reads each platform's own screen and types a few
//! numbers.

use app_core::RelPath;
use app_core::posts::results::{NewResult, Number};
use app_core::posts::{PostStatus, results};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    calendar::Date as PickerDate,
    date_picker::{DatePicker, DatePickerEvent, DatePickerState},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::*;

use super::{PostDoc, PostEvent, from_picker, to_picker};
use crate::note_io::Saved;
use crate::post_flow;
use crate::post_plan::{self, platforms};
use crate::social;
use crate::{tree_model, ui};

/// Key context of the Add results row: Esc closes it.
const RESULTS_CONTEXT: &str = "PostResults";

actions!(post_results, [CancelResults]);

/// The keys of the Add results row, while it has the focus.
pub(in crate::shell) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CancelResults, Some(RESULTS_CONTEXT))]);
}

/// What the Add results row holds, and the state of the save in flight.
pub(super) struct ResultsState {
    /// Whether the row to add a result shows.
    pub(super) open: bool,
    /// A row is being written: the post's own saves wait.
    pub(super) saving: bool,
    /// The day the numbers are from; the picker shows it.
    today: Option<app_core::posts::Day>,
    date: Entity<DatePickerState>,
    /// The platform the numbers are from; one of `results_platforms`.
    platform: String,
    /// One field per number column the table has.
    fields: Vec<(String, Entity<InputState>)>,
    /// Why the last Add did not go, or nothing.
    error: Option<String>,
    /// Goes up each time a row is added: an older save's finish must not
    /// replace the file it did not see.
    generation: u64,
    _subscriptions: Vec<Subscription>,
}

impl ResultsState {
    /// The row closed, with a date picker on today.
    pub(super) fn new(window: &mut Window, cx: &mut Context<PostDoc>) -> Self {
        let date = cx.new(|cx| {
            DatePickerState::new(window, cx)
                .date_format("%Y-%m-%d")
                .first_day_of_week(jiff::civil::Weekday::Monday)
        });
        let subscription = cx.subscribe_in(&date, window, |doc, _, event: &DatePickerEvent, _, cx| {
            let DatePickerEvent::Change(value) = event;
            // Its own day, not the post's: this one only lasts while the
            // row is open.
            doc.results.today = value.start().and_then(|value| from_picker(value.date()));
            cx.notify();
        });
        Self {
            open: false,
            saving: false,
            today: Some(post_plan::today()),
            date,
            platform: String::new(),
            fields: Vec::new(),
            error: None,
            generation: 0,
            _subscriptions: vec![subscription],
        }
    }
}

impl PostDoc {
    /// Shows the row to add a result, with today's date and the post's
    /// platforms (the showing tab's first). False when the post can not
    /// take one: not posted, no file, or a table to fix by hand.
    pub(super) fn open_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.post.status != PostStatus::Posted || self.results.saving {
            return false;
        }
        let Some(file) = &self.file else {
            return false;
        };
        if !file.results().can_add() {
            return false;
        }
        let names: Vec<String> = self.post.results.fields();
        let choices = self.results_platforms();
        let platform = self
            .tab
            .filter(|id| choices.iter().any(|choice| choice == id))
            .map(str::to_string)
            .or_else(|| choices.first().cloned())
            .unwrap_or_default();
        self.results.fields = names
            .into_iter()
            .map(|name| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(&name));
                let subscription = cx.subscribe_in(&input, window, move |doc, input, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::Change => {
                            let value = input.read(cx).value().to_string();
                            let clean = clean_number(&value);
                            if clean == value {
                                return;
                            }
                            let input = input.clone();
                            // Setting the value inside its own Change would
                            // borrow it again; after this frame, it is free.
                            cx.defer_in(window, move |_, window, cx| {
                                input.update(cx, |input, cx| input.set_value(clean, window, cx));
                            });
                        }
                        InputEvent::PressEnter { .. } => doc.save_results(cx),
                        InputEvent::Blur | InputEvent::Focus => {}
                    }
                });
                self.results._subscriptions.push(subscription);
                (name, input)
            })
            .collect();
        let today = post_plan::today();
        self.results.day = today;
        self.results.today = Some(today);
        self.results.date.update(cx, |date, cx| {
            date.set_date(PickerDate::Single(to_picker(today)), window, cx);
        });
        self.results.platform = platform;
        self.results.error = None;
        self.results.open = true;
        if let Some((_, input)) = self.results.fields.first() {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
        true
    }

    /// Closes the row, keeping nothing typed in it.
    pub(super) fn close_results(&mut self, cx: &mut Context<Self>) {
        if self.results.open {
            self.results.open = false;
            self.results.fields.clear();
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
    fn results_new(&self, cx: &App) -> Result<NewResult, String> {
        let Some(day) = self.results.today else {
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
            let number = Number::parse(&text).ok_or_else(|| format!("{text} is not a number."))?;
            values.push((name.clone(), number));
        }
        if values.is_empty() {
            return Err("Type at least one number.".to_string());
        }
        Ok(NewResult {
            date: day,
            platform: platform.to_string(),
            values,
        })
    }

    /// Saves what is unsaved of the post, then adds the typed row to its
    /// table. The file is read back into the post when it is done.
    fn save_results(&mut self, cx: &mut Context<Self>) {
        if self.results.saving || !self.results.open {
            return;
        }
        if self.load != super::LoadState::Ready || self.trouble.is_some() {
            self.results.error = Some("Sort out the post and its file first.".to_string());
            cx.notify();
            return;
        }
        let (Some(path), Some(file), Some(rel)) = (self.place(), self.file.clone(), self.rel.clone()) else {
            self.results.error = Some("Give the post a file first.".to_string());
            cx.notify();
            return;
        };
        let new = match self.results_new(cx) {
            Ok(new) => new,
            Err(error) => {
                self.results.error = Some(error);
                cx.notify();
                return;
            }
        };
        self.results.saving = true;
        self.results.error = None;
        cx.notify();

        let writer = self.writer.clone();
        let id = self.id;
        let root = self.root.clone();
        let revision = self.revision;
        let generation = self.results.generation;
        let dirty = self.is_dirty();
        let format = self.format;
        let text = file.render(&self.post, platforms());
        // Queued before the row, so the row is added to what was just
        // saved (the writer goes through its queue in order).
        let save = dirty.then(|| writer.save(id, path, text, format, false));
        let add = writer.with_folder(root, move |folder| {
            let path = RelPath::new(&rel)?;
            let results = folder.add_post_result(&path, &new, platforms())?;
            let text = folder.read_text(&path)?.text;
            Ok((results, text))
        });
        cx.spawn(async move |this, cx| {
            if let Some(save) = save {
                match save.await {
                    Ok(Saved::Written) => {}
                    Ok(Saved::Conflict) => {
                        let _ = this.update(cx, |doc, cx| doc.results_conflict(cx));
                        return;
                    }
                    Ok(Saved::Failed(reason)) => {
                        let _ = this.update(cx, |doc, cx| doc.results_failed(reason, cx));
                        return;
                    }
                    Err(_) => {
                        let _ = this.update(cx, |doc, cx| doc.results_failed(reason_hint(), cx));
                        return;
                    }
                }
            }
            let added = add.await;
            let _ = this.update(cx, |doc, cx| match added {
                Ok((results, text)) => doc.results_added(results, text, revision, generation, cx),
                Err(error) => doc.results_failed(tree_model::error_text(&error), cx),
            });
        })
        .detach();
    }

    fn results_added(
        &mut self,
        results: results::Results,
        text: String,
        revision: u64,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        self.results.saving = false;
        self.results.generation = generation + 1;
        if let Some(path) = self.place() {
            self.writer.adopt(self.id, path);
        }
        self.file = super::PostFile::parse(&text, platforms());
        self.post.results = results;
        self.saved = self.saved.max(revision);
        self.results.open = false;
        self.results.fields.clear();
        self.results.error = None;
        let title = self.post.title.trim().to_string();
        let note = if title.is_empty() {
            "Results saved.".to_string()
        } else {
            format!("Results saved for {title}.")
        };
        cx.emit(PostEvent::Changed);
        cx.emit(PostEvent::Note(note));
        // Typed on while the row was being written.
        if self.is_dirty() {
            self.save_later(cx);
        }
        cx.notify();
    }

    fn results_conflict(&mut self, cx: &mut Context<Self>) {
        self.results.saving = false;
        self.set_trouble(super::Trouble::ChangedOnDisk, cx);
        cx.notify();
    }

    fn results_failed(&mut self, reason: String, cx: &mut Context<Self>) {
        self.results.saving = false;
        self.results.error = Some(reason.clone());
        cx.emit(PostEvent::Failed(format!("Could not add the results: {reason}")));
        cx.notify();
    }

    /// The posted post's row of results, when it has one to show.
    pub(super) fn render_results(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.post.status != PostStatus::Posted {
            return None;
        }
        let theme = cx.theme();
        let results = &self.post.results;
        let mut body = v_flex()
            .flex_none()
            .gap(px(ui::POST_ROW_GAP / 2.))
            .p(px(ui::POST_BOX_PADDING))
            .rounded(px(ui::ROW_RADIUS));
        let mut head = h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .text_xs()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child("Results"),
            );
        if results.unreadable > 0 {
            head = head.child(
                div()
                    .text_color(theme.warning)
                    .child(unreadable_line(results.unreadable)),
            );
        }
        head = head.child(div().flex_1());
        if results.can_add() {
            head = head.child(
                Button::new("post-results-add")
                    .outline()
                    .xsmall()
                    .icon(Icon::default().path(post_flow::ICON_ADD))
                    .label("Add results")
                    .tooltip("Write down this post's numbers for a platform")
                    .disabled(self.results.saving || self.results.open)
                    .on_click(cx.listener(|doc, _, window, cx| {
                        doc.open_results(window, cx);
                    })),
            );
        }
        body = body.child(head);
        if !results.can_add() {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(theme.warning)
                    .child("The results table needs fixing by hand."),
            );
        } else if results.is_empty() {
            body = body.child(div().text_xs().text_color(theme.muted_foreground).child("No results yet."));
        } else {
            for row in results.newest() {
                let name = post_flow::platform_name(&row.platform).to_string();
                let mut numbers: Vec<String> = Vec::new();
                for column in &results.columns {
                    if let Some(number) = results.value(row, column) {
                        numbers.push(format!("{} {column}", number.grouped()));
                    }
                }
                let line = if numbers.is_empty() {
                    "No numbers yet".to_string()
                } else {
                    numbers.join(" · ")
                };
                body = body.child(
                    h_flex()
                        .gap_2()
                        .items_start()
                        .text_xs()
                        .text_color(theme.foreground)
                        .child(div().font_weight(FontWeight::MEDIUM).child(name))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .text_color(theme.muted_foreground)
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
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let fields = self.results.fields.iter().map(|(name, input)| {
            h_flex()
                .flex_none()
                .gap_1()
                .items_center()
                .text_xs()
                .text_color(muted)
                .child(name.clone())
                .child(div().w(px(ui::RESULT_FIELD_WIDTH)).child(Input::new(input).small()))
        });
        let error = self.results.error.as_ref().map(|error| {
            div()
                .flex_none()
                .text_xs()
                .text_color(warning)
                .child(error.clone())
        });
        v_flex()
            .id("post-results-form")
            .key_context(RESULTS_CONTEXT)
            .on_action(cx.listener(|doc, _: &CancelResults, _, cx| doc.close_results(cx)))
            .flex_none()
            .gap(px(ui::POST_ROW_GAP))
            .p(px(ui::POST_BOX_PADDING))
            .rounded(px(ui::ROW_RADIUS))
            .bg(theme.secondary)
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
                            .disabled(self.results.saving)
                            .on_click(cx.listener(|doc, _, _, cx| doc.save_results(cx))),
                    )
                    .child(
                        Button::new("post-results-cancel")
                            .ghost()
                            .xsmall()
                            .label("Cancel")
                            .on_click(cx.listener(|doc, _, _, cx| doc.close_results(cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_results_platform(&self, cx: &mut Context<Self>) -> AnyElement {
        let choices = self.results_platforms();
        let current = self.results.platform.clone();
        let label = if current.is_empty() {
            "Platform".to_string()
        } else {
            post_flow::platform_name(&current).to_string()
        };
        let shell = cx.entity().downgrade();
        Button::new("post-results-platform")
            .ghost()
            .xsmall()
            .label(label)
            .tooltip("The platform these numbers are from")
            .dropdown_menu(move |mut menu, _, _| {
                for id in choices.iter() {
                    let (shell, id) = (shell.clone(), id.clone());
                    let checked = *id == current;
                    menu = menu.item(
                        PopupMenuItem::new(post_flow::platform_name(&id).to_string())
                            .checked(checked)
                            .on_click(move |_, _, cx| {
                                let id = id.clone();
                                let _ = shell.update(cx, |doc, cx| {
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

/// Why a save that never answered did not go.
fn reason_hint() -> String {
    "the post's writer stopped".to_string()
}

/// The characters a number field takes: digits, thousands separators, a
/// point and `k` or `m`.
pub(super) fn clean_number(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | 'k' | 'm'))
        .collect()
}

fn unreadable_line(rows: usize) -> String {
    if rows == 1 {
        "1 row could not be read".to_string()
    } else {
        format!("{rows} rows could not be read")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_field_takes_numbers_only() {
        assert_eq!(clean_number("1.2k views"), "1.2k");
        assert_eq!(clean_number("1,200 like"), "1,200");
        assert_eq!(clean_number("abc"), "");
        assert_eq!(clean_number("4.5M"), "4.5");
    }

    #[test]
    fn what_a_cleaned_field_says_parses_as_a_number() {
        for text in ["1200", "1,200", "1.2k", "3m", "4.5"] {
            assert_eq!(clean_number(text), text);
            assert!(Number::parse(&clean_number(text)).is_some(), "{text}");
        }
    }
}
