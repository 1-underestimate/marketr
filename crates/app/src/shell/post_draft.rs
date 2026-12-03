//! Post Draft panes: the folder's posts listed on the left, the chosen one
//! on the right (`post_doc::PostDoc`). A narrow pane shows one of the two,
//! with a way back to the list.

use std::ops::Range;

use app_core::posts::Day;
use gpui_kit::base::ElementExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::posts::{DraftPane, status_colour};
use crate::commands::Command;
use crate::post_flow;
use crate::post_plan;
use crate::ui;

impl Shell {
    /// The body of a Post Draft pane.
    pub(super) fn render_post_draft(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
        if self.posts.folder.is_none() {
            return empty_state(
                "Open a folder to write posts. Each post is a Markdown file in its posts folder.",
                Button::new(SharedString::from(format!("post-open-folder-{section}-{pane}")))
                    .outline()
                    .small()
                    .icon(Icon::default().path("icons/folder-open.svg"))
                    .label("Open Folder")
                    .on_click(cx.listener(|this, _, window, cx| this.run(Command::OpenFolder, window, cx))),
                cx,
            );
        }
        let Some(state) = self.posts.drafts.get(&(section, pane)) else {
            return div().into_any_element();
        };
        let key = (section, pane);
        let editor = match &state.open {
            Some(open) => open.doc.clone().into_any_element(),
            None => empty_state(
                "Choose a post on the left, or start a new draft.",
                new_draft_button(key, false, cx),
                cx,
            ),
        };
        let body = if state.narrow {
            if state.show_list || state.open.is_none() {
                self.render_post_list(key, state, true, cx)
            } else {
                v_flex()
                    .size_full()
                    .child(
                        h_flex().flex_none().px_2().pt_1().child(
                            Button::new(SharedString::from(format!("post-back-{section}-{pane}")))
                                .ghost()
                                .xsmall()
                                .icon(Icon::default().path("icons/chevron-left.svg"))
                                .label("Posts")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(state) = this.posts.drafts.get_mut(&key) {
                                        state.show_list = true;
                                        cx.notify();
                                    }
                                })),
                        ),
                    )
                    .child(div().flex_1().min_h_0().child(editor))
                    .into_any_element()
            }
        } else {
            h_flex()
                .size_full()
                .child(
                    div()
                        .flex_none()
                        .w(px(ui::POST_LIST_WIDTH))
                        .h_full()
                        .border_r(px(ui::HAIRLINE))
                        .border_color(cx.theme().border)
                        .child(self.render_post_list(key, state, false, cx)),
                )
                .child(div().flex_1().min_w_0().h_full().child(editor))
                .into_any_element()
        };
        let shell = cx.entity().downgrade();
        div()
            .size_full()
            // Measures the pane, to fit the list beside the editor or not.
            .on_prepaint(move |bounds, _, cx| {
                let narrow = f32::from(bounds.size.width) < ui::POST_DRAFT_SIDE_MIN_WIDTH;
                let shell = shell.clone();
                // After the frame: this one is being drawn.
                cx.defer(move |cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        if let Some(state) = shell.posts.drafts.get_mut(&key)
                            && state.narrow != narrow
                        {
                            state.narrow = narrow;
                            cx.notify();
                        }
                    });
                });
            })
            .child(body)
            .into_any_element()
    }

    /// The list of posts: a search field and New draft over the rows. Only
    /// the rows in sight are drawn.
    fn render_post_list(&self, key: (u32, u32), state: &DraftPane, alone: bool, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let query = state.search.read(cx).value().to_string();
        let selected = state
            .open
            .as_ref()
            .and_then(|open| open.doc.read(cx).rel().map(str::to_string));
        let filter = self.campaign_filter(
            SharedString::from(format!("post-campaign-filter-{}-{}", key.0, key.1)),
            state.campaign.as_deref(),
            move |shell: &mut Shell, campaign, cx: &mut Context<Shell>| {
                if let Some(state) = shell.posts.drafts.get_mut(&key) {
                    state.campaign = campaign;
                    cx.notify();
                }
            },
            cx,
        );
        let header = h_flex()
            .flex_none()
            .gap_2()
            .items_center()
            .px(px(ui::POST_PADDING))
            .pt(px(ui::POST_PADDING))
            .pb(px(ui::POST_GAP))
            .child(div().flex_1().min_w_0().child(Input::new(&state.search).small().cleanable(true)))
            .children(filter)
            .child(new_draft_button(key, true, cx));
        let today = post_plan::today();
        let rows: AnyElement = if !self.posts.listed {
            list_note("Reading the posts...", cx)
        } else if let Some(error) = &self.posts.list_error {
            list_note(format!("Could not read the posts folder: {error}"), cx)
        } else if self.posts.entries.is_empty() {
            v_flex()
                .p(px(ui::POST_PADDING))
                .gap_2()
                .text_sm()
                .text_color(muted)
                .child("No posts yet.")
                .child(div().text_xs().child("A new draft is saved in the posts folder once it has a title or a text."))
                .into_any_element()
        } else {
            let mut found = post_plan::search(&self.posts.entries, &query);
            let campaign = state.campaign.as_deref();
            found.retain(|at| post_flow::in_campaign(&self.posts.entries[*at].post, campaign));
            if found.is_empty() {
                list_note("No post matches.", cx)
            } else {
                let count = found.len();
                uniform_list(
                    SharedString::from(format!("post-list-{}-{}", key.0, key.1)),
                    count,
                    cx.processor(move |this, range: Range<usize>, _window, cx| {
                        range
                            .filter_map(|at| {
                                let index = *found.get(at)?;
                                this.render_post_row(key, index, selected.as_deref(), today, cx)
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .w_full()
                .px(px(ui::POST_PADDING / 2.))
                .pb(px(ui::POST_PADDING))
                .into_any_element()
            }
        };
        v_flex()
            .size_full()
            .when(alone, |list| list.max_w(px(ui::POST_EDITOR_MAX_WIDTH)).mx_auto())
            .child(header)
            .child(rows)
            .into_any_element()
    }

    /// A row of the list: the post at `index` of the entries, its status
    /// dot, title and day. A click opens it in the pane `key`.
    fn render_post_row(
        &self,
        key: (u32, u32),
        index: usize,
        selected: Option<&str>,
        today: Day,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let entry = self.posts.entries.get(index)?;
        let theme = cx.theme();
        let (muted, hover, selected_bg) = (theme.muted_foreground, theme.list_hover, theme.list_active);
        let rel = entry.path.as_str().to_string();
        let is_selected = selected == Some(rel.as_str());
        let untitled = entry.post.title.trim().is_empty();
        let date = entry.post.date.map(|day| post_plan::short_date(day, today));
        let dot = status_colour(entry.post.status, cx);
        Some(
            h_flex()
                .id(SharedString::from(format!("post-row-{}-{}-{rel}", key.0, key.1)))
                .flex_none()
                // A list's rows are only as wide as they are told.
                .w_full()
                .h(px(ui::POST_ROW_HEIGHT))
                .px(px(ui::POST_ROW_PADDING_X))
                .gap_2()
                .items_center()
                .rounded(px(ui::ROW_RADIUS))
                .text_sm()
                .cursor_pointer()
                .when(is_selected, |row| row.bg(selected_bg))
                .when(!is_selected, |row| row.hover(move |style| style.bg(hover)))
                .child(div().flex_none().size(px(ui::POST_STATUS_DOT)).rounded_full().bg(dot))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .when(untitled, |title| title.text_color(muted))
                        .child(post_plan::display_title(entry)),
                )
                .children(date.map(|date| div().flex_none().text_xs().text_color(muted).child(date)))
                .on_click(cx.listener(move |this, _, window, cx| this.open_post_in(key, &rel, window, cx)))
                .into_any_element(),
        )
    }
}

/// The New draft button: an icon in the list's header, or with its label.
fn new_draft_button(key: (u32, u32), compact: bool, cx: &mut Context<Shell>) -> Button {
    let button = Button::new(SharedString::from(format!(
        "post-new-{}-{}-{}",
        key.0,
        key.1,
        u8::from(compact)
    )))
    .small()
    .icon(Icon::default().path("icons/plus.svg"))
    .on_click(cx.listener(move |this, _, window, cx| this.new_draft_in(key, None, window, cx)));
    if compact {
        button.ghost().tooltip("New draft")
    } else {
        button.outline().label("New draft")
    }
}

/// A line of muted text in the list.
fn list_note(text: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .p(px(ui::POST_PADDING))
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
        .into_any_element()
}

/// A centred line of text with a button under it.
fn empty_state(text: &'static str, button: Button, cx: &App) -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_3()
        .p_4()
        .child(
            div()
                .max_w(px(ui::POST_EMPTY_MAX_WIDTH))
                .text_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text),
        )
        .child(button)
        .into_any_element()
}
