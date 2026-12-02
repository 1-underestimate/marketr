//! Pane bodies.
//!
//! Most kinds are placeholders: each only sketches the layout the real
//! feature will have, names it and marks itself a sketch. Notes and Preview
//! are real viewers for the file opened in the tree. Nothing here talks to
//! the network.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _,
    button::Button,
    h_flex,
    tag::Tag,
    v_flex,
};
use gpui_kit::*;

use crate::docks::{PanelSketch, PanelSpec};
use crate::panes::PaneKind;
use crate::ui;
use crate::viewer::{self, FileKind, OpenedFile};

/// What the panes show beyond their kind.
#[derive(Clone, Copy)]
pub struct ViewState<'a> {
    /// Whether Notes panes show the graph instead of the note.
    pub notes_graph: bool,
    /// The other file Preview panes show.
    pub preview: Option<&'a OpenedFile>,
}

pub fn render(kind: PaneKind, state: ViewState, cx: &App) -> AnyElement {
    match kind {
        // The empty tab's chooser acts on the shell, so the shell draws it
        // (`shell/new_tab.rs`); this is never shown.
        PaneKind::Welcome => div().into_any_element(),
        PaneKind::Notes => notes(state, cx),
        PaneKind::Storyboard => storyboard(cx),
        PaneKind::Browser => browser(cx),
        PaneKind::Social => social(cx),
        PaneKind::Analytics => analytics(cx),
        PaneKind::Assets => assets(cx),
        PaneKind::Calendar => calendar(cx),
        PaneKind::PostEditor => post_editor(cx),
        PaneKind::Converter => converter(cx),
        PaneKind::Preview => preview(state.preview, cx),
    }
}

/// A bordered box that stands in for a piece of UI and names it.
fn slot(label: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted.opacity(0.35))
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .overflow_hidden()
        .child(label.into())
}

/// A thin grey bar that stands in for a line of text.
fn text_line(cx: &App) -> Div {
    div()
        .h(px(6.))
        .w_full()
        .rounded(px(3.))
        .bg(cx.theme().muted)
}

/// No background of its own: the pane card paints it, and a child background
/// would draw square corners over the card's round ones.
pub fn page() -> Div {
    v_flex().size_full().p_4().gap_3().overflow_hidden()
}

/// A title and a line under it. A view's own heading is `view_heading`.
pub fn heading(title: &'static str, hint: &'static str, cx: &App) -> Div {
    marked_heading(title, None, hint, cx)
}

/// The heading of the view `kind`: its title, with the sketch mark while the
/// view is not built.
fn view_heading(kind: PaneKind, hint: &'static str, cx: &App) -> Div {
    let mark = (!kind.is_built()).then(sketch_mark);
    marked_heading(kind.title(), mark, hint, cx)
}

/// Says that a view is only a sketch: a small outlined pill.
fn sketch_mark() -> Tag {
    Tag::secondary()
        .outline()
        .flex_none()
        .rounded(px(ui::PILL_RADIUS))
        .px(px(ui::SKETCH_MARK_PADDING_X))
        .py(px(ui::SKETCH_MARK_PADDING_Y))
        .child("Sketch")
}

fn marked_heading(title: &'static str, mark: Option<Tag>, hint: &'static str, cx: &App) -> Div {
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .gap(px(ui::SKETCH_MARK_GAP))
                .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(title))
                .children(mark),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(hint),
        )
}

/// A phone-shaped frame, used for feeds and post previews.
fn phone(label: &'static str, cx: &App) -> Div {
    v_flex()
        .w(px(210.))
        .min_w(px(96.))
        .h(px(400.))
        .max_h_full()
        .rounded(px(26.))
        .border_2()
        .border_color(cx.theme().border)
        .bg(cx.theme().muted.opacity(0.25))
        .overflow_hidden()
        .child(
            h_flex().justify_center().pt_2().child(
                div()
                    .w(px(56.))
                    .h(px(6.))
                    .rounded(px(3.))
                    .bg(cx.theme().border),
            ),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .child(
            h_flex().justify_center().pb_2().child(
                div()
                    .w(px(72.))
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(cx.theme().border),
            ),
        )
}

/// A pane title with the path under it, for the opened file.
pub fn file_heading(file: &OpenedFile, cx: &App) -> Div {
    let detail = match file.size {
        Some(bytes) => format!("{} · {}", file.rel, viewer::format_size(bytes)),
        None => file.rel.clone(),
    };
    v_flex()
        .flex_none()
        .gap_1()
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(file.name.clone()),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(detail),
        )
}

/// A centred line of muted text, for states with nothing to show.
fn note_line(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_1()
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// A Notes pane with no note open: what to do next. The graph takes its
/// place while it is switched on from the pane's tab strip. An open note
/// is drawn by the shell (`shell/notes.rs`), not here.
fn notes(state: ViewState, cx: &App) -> AnyElement {
    if state.notes_graph {
        return page()
            .child(heading("Graph", "How the notes link to each other", cx))
            .child(slot("Graph view", cx).flex_1().w_full())
            .into_any_element();
    }
    let muted = cx.theme().muted_foreground;
    let hint = |keys: &'static str, text: &'static str| {
        h_flex()
            .gap_3()
            .items_center()
            .child(
                div()
                    .w(px(96.))
                    .flex_none()
                    .text_xs()
                    .text_color(muted)
                    .child(keys),
            )
            .child(div().text_sm().child(text))
    };
    page()
        .child(view_heading(PaneKind::Notes, "No note is open in this tab", cx))
        .child(
            v_flex()
                .gap_2()
                .pt_2()
                .child(hint("Click a file", "Open a Markdown or text file from the file tree"))
                .child(hint("Ctrl+N", "Create a note"))
                .child(hint("Ctrl+E", "Switch a note between editing and its preview"))
                .child(hint("Ctrl+G", "Show the graph")),
        )
        .into_any_element()
}

/// The file opened in the tree when it is not text: an image is drawn; for
/// anything else the pane names it and offers the default app.
fn preview(opened: Option<&OpenedFile>, cx: &App) -> AnyElement {
    let Some(file) = opened else {
        return page()
            .child(view_heading(
                PaneKind::Preview,
                "Open an image, video or other file from the tree to see it here",
                cx,
            ))
            .child(note_line("No file is open.", cx))
            .into_any_element();
    };
    let body = if file.kind == FileKind::Image {
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted.opacity(0.25))
            .overflow_hidden()
            .child(
                img(file.abs.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    } else {
        let path = file.abs.clone();
        v_flex()
            .flex_1()
            .w_full()
            .items_center()
            .justify_center()
            .gap_3()
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .child(
                Icon::default()
                    .path(file.kind.icon_path())
                    .large()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "{} file. It is not played or shown here yet.",
                        file.kind.label()
                    )),
            )
            .child(
                Button::new(SharedString::from(format!("open-system-{}", file.rel)))
                    .outline()
                    .small()
                    .label("Open in the default app")
                    .on_click(move |_, _, cx| cx.open_with_system(&path)),
            )
            .into_any_element()
    };
    page()
        .child(file_heading(file, cx))
        .child(body)
        .into_any_element()
}

fn storyboard(cx: &App) -> AnyElement {
    let panel = |n: usize| {
        v_flex()
            .flex_1()
            .h_full()
            .gap_2()
            .child(slot(format!("Panel {n}"), cx).w_full().flex_1())
            .child(text_line(cx))
            .child(text_line(cx).w_2_3())
    };
    let row = |from: usize| {
        h_flex()
            .flex_1()
            .w_full()
            .gap_3()
            .overflow_hidden()
            .child(panel(from))
            .child(panel(from + 1))
            .child(panel(from + 2))
    };
    page()
        .child(view_heading(
            PaneKind::Storyboard,
            "Whiteboard with storyboard and photography templates",
            cx,
        ))
        .child(row(1))
        .child(row(4))
        .into_any_element()
}

fn browser(cx: &App) -> AnyElement {
    page()
        .child(
            h_flex()
                .gap_2()
                .child(slot("Profile", cx).w(px(84.)).h(px(28.)).rounded_full())
                .child(slot("Address bar", cx).flex_1().h(px(28.)).rounded_full())
                .child(slot("Clip", cx).w(px(64.)).h(px(28.)).rounded_full()),
        )
        .child(slot("Web page", cx).flex_1().w_full())
        .into_any_element()
}

fn social(cx: &App) -> AnyElement {
    page()
        .child(view_heading(
            PaneKind::Social,
            "One column per account, side by side",
            cx,
        ))
        .child(
            h_flex()
                .flex_1()
                .gap_4()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(phone("Instagram feed", cx))
                .child(phone("X feed", cx))
                .child(phone("TikTok feed", cx)),
        )
        .child(
            slot("Reaction bar: new comments + likes", cx)
                .w_full()
                .h(px(30.))
                .rounded_full(),
        )
        .into_any_element()
}

fn analytics(cx: &App) -> AnyElement {
    let card = |label: &'static str| slot(label, cx).flex_1().h(px(64.));
    page()
        .child(view_heading(
            PaneKind::Analytics,
            "All platforms combined, with audience and flow",
            cx,
        ))
        .child(
            h_flex()
                .gap_3()
                .child(card("Views"))
                .child(card("Followers"))
                .child(card("Engagement"))
                .child(card("Posts")),
        )
        .child(
            h_flex()
                .flex_1()
                .gap_3()
                .overflow_hidden()
                .child(slot("Time series", cx).flex_1().h_full())
                .child(slot("Sankey diagram", cx).flex_1().h_full()),
        )
        .child(slot("Audience", cx).w_full().h(px(72.)))
        .into_any_element()
}

fn assets(cx: &App) -> AnyElement {
    let row = || {
        let mut row = h_flex().flex_1().gap_3();
        for _ in 0..5 {
            row = row.child(slot("Thumbnail", cx).flex_1().h_full());
        }
        row
    };
    page()
        .child(view_heading(
            PaneKind::Assets,
            "Images and videos with thumbnails and tags",
            cx,
        ))
        .child(
            h_flex()
                .gap_2()
                .child(slot("Search", cx).flex_1().h(px(28.)).rounded_full())
                .child(slot("Tags", cx).w(px(120.)).h(px(28.)).rounded_full()),
        )
        .child(row())
        .child(row())
        .child(row())
        .into_any_element()
}

fn calendar(cx: &App) -> AnyElement {
    const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let mut header = h_flex().gap_1();
    for day in DAYS {
        header = header.child(
            div()
                .flex_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(day),
        );
    }
    let mut grid = v_flex().flex_1().gap_1().overflow_hidden();
    for week in 0..5 {
        let mut row = h_flex().flex_1().gap_1();
        for day in 0..7 {
            let date = week * 7 + day + 1;
            let label = if date <= 31 {
                date.to_string()
            } else {
                String::new()
            };
            row = row.child(
                div()
                    .flex_1()
                    .h_full()
                    .p_1()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().muted.opacity(0.25))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .overflow_hidden()
                    .child(label),
            );
        }
        grid = grid.child(row);
    }
    page()
        .child(view_heading(
            PaneKind::Calendar,
            "Month view of posts and their results",
            cx,
        ))
        .child(header)
        .child(grid)
        .into_any_element()
}

fn post_editor(cx: &App) -> AnyElement {
    page()
        .child(view_heading(
            PaneKind::PostEditor,
            "One draft with a variant per platform",
            cx,
        ))
        .child(
            h_flex()
                .flex_1()
                .gap_4()
                .overflow_hidden()
                .child(
                    v_flex()
                        .flex_1()
                        .h_full()
                        .gap_3()
                        .child(
                            h_flex()
                                .gap_2()
                                .child(slot("X", cx).w(px(72.)).h(px(26.)).rounded_full())
                                .child(
                                    slot("Instagram", cx)
                                        .w(px(96.))
                                        .h(px(26.))
                                        .rounded_full(),
                                )
                                .child(slot("TikTok", cx).w(px(80.)).h(px(26.)).rounded_full()),
                        )
                        .child(slot("Caption", cx).w_full().flex_1())
                        .child(
                            h_flex()
                                .gap_2()
                                .child(slot("Hashtags", cx).flex_1().h(px(28.)).rounded_full())
                                .child(
                                    slot("Character count", cx)
                                        .w(px(140.))
                                        .h(px(28.))
                                        .rounded_full(),
                                ),
                        ),
                )
                .child(phone("Post preview", cx)),
        )
        .into_any_element()
}

/// Placeholder body of a dock panel: its title and hint over a sketch of
/// what it will hold.
pub fn render_panel(panel: &PanelSpec, cx: &App) -> AnyElement {
    let field = |label: &'static str| {
        slot(label, cx)
            .w_full()
            .flex_none()
            .h(px(ui::PLACEHOLDER_FIELD_HEIGHT))
            .rounded_full()
    };
    let row = |label: &'static str| {
        slot(label, cx)
            .w_full()
            .flex_none()
            .h(px(ui::PLACEHOLDER_ROW_HEIGHT))
    };
    let lines = |count: usize| {
        let mut lines = v_flex().gap_2().w_full();
        for line in 0..count {
            // Ragged, like real output.
            let text = text_line(cx);
            lines = lines.child(match line % 3 {
                0 => text.w_3_4(),
                1 => text.w_1_2(),
                _ => text,
            });
        }
        lines
    };
    let body = match panel.sketch {
        PanelSketch::Chat => v_flex()
            .flex_1()
            .gap_2()
            .child(row("Assistant reply").w_3_4())
            .child(h_flex().justify_end().child(row("Your question").w_1_2()))
            .child(div().flex_1())
            .child(field("Ask about the open note or board")),
        PanelSketch::People => {
            let person = || {
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        slot("", cx)
                            .flex_none()
                            .size(px(ui::PLACEHOLDER_AVATAR_SIZE))
                            .rounded_full(),
                    )
                    .child(text_line(cx).w_1_2())
            };
            v_flex()
                .flex_1()
                .gap_3()
                .child(person())
                .child(person())
                .child(person())
        }
        PanelSketch::Console => v_flex()
            .flex_1()
            .gap_3()
            .child(lines(4))
            .child(field("Prompt")),
        PanelSketch::Queue => v_flex()
            .flex_1()
            .gap_2()
            .child(row("Queued file and its progress"))
            .child(row("Queued file and its progress")),
        PanelSketch::Lines => v_flex().flex_1().child(lines(6)),
        PanelSketch::Tools => v_flex().flex_1().gap_2().child(row("External tool")),
    };
    page()
        .child(heading(panel.title, panel.hint, cx))
        .child(body.overflow_hidden())
        .into_any_element()
}

fn converter(cx: &App) -> AnyElement {
    let preset = |label: &'static str| slot(label, cx).px_3().h(px(28.)).rounded_full();
    page()
        .child(view_heading(
            PaneKind::Converter,
            "Shrink or convert local files for each destination",
            cx,
        ))
        .child(slot("Drop files here", cx).w_full().flex_1())
        .child(
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(preset("Discord 20 MB"))
                .child(preset("X"))
                .child(preset("Instagram"))
                .child(preset("TikTok"))
                .child(preset("Custom size")),
        )
        .child(slot("Queue", cx).w_full().h(px(72.)))
        .into_any_element()
}
