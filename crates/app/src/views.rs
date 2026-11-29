//! Placeholder bodies for every pane kind.
//!
//! Each one only sketches the layout the real feature will have and names it.
//! Nothing here loads data or talks to the network.

use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

use crate::branding::APP_NAME;
use crate::docks::{PanelSketch, PanelSpec};
use crate::panes::PaneKind;
use crate::ui;

/// `notes_graph`: whether Notes panes show the graph instead of the editor.
pub fn render(kind: PaneKind, notes_graph: bool, cx: &App) -> AnyElement {
    match kind {
        PaneKind::Welcome => welcome(cx),
        PaneKind::Notes => notes(notes_graph, cx),
        PaneKind::Storyboard => storyboard(cx),
        PaneKind::Browser => browser(cx),
        PaneKind::Social => social(cx),
        PaneKind::Analytics => analytics(cx),
        PaneKind::Assets => assets(cx),
        PaneKind::Calendar => calendar(cx),
        PaneKind::PostEditor => post_editor(cx),
        PaneKind::Converter => converter(cx),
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
fn page() -> Div {
    v_flex().size_full().p_4().gap_3().overflow_hidden()
}

fn heading(title: &'static str, hint: &'static str, cx: &App) -> Div {
    v_flex()
        .gap_1()
        .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(title))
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

fn welcome(cx: &App) -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            Icon::default()
                .path(PaneKind::Welcome.icon_path())
                .large()
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .child(APP_NAME),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Pick a view from the left bar. Each new view splits this area in half."),
        )
        .into_any_element()
}

/// The editor fills the pane; the graph takes its place while it is switched
/// on from the pane's tab strip.
fn notes(graph: bool, cx: &App) -> AnyElement {
    let body = if graph {
        slot("Graph view", cx).flex_1().w_full().into_any_element()
    } else {
        let mut lines = v_flex().gap_2().w_full();
        for _ in 0..9 {
            lines = lines.child(text_line(cx));
        }
        v_flex()
            .flex_1()
            .w_full()
            .gap_3()
            .p_3()
            .rounded(px(12.))
            .border_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child("Markdown editor"),
            )
            .child(lines)
            .into_any_element()
    };
    page()
        .child(heading(
            "Notes",
            "Markdown notes with [[links]] and backlinks; the graph is a switch away",
            cx,
        ))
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
        .child(heading(
            "Storyboard",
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
        .child(heading(
            "SNS Columns",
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
        .child(heading(
            "Analytics",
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
        .child(heading(
            "Asset Library",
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
        .child(heading(
            "Content Calendar",
            "Month view of posts and their results",
            cx,
        ))
        .child(header)
        .child(grid)
        .into_any_element()
}

fn post_editor(cx: &App) -> AnyElement {
    page()
        .child(heading(
            "Post Draft",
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
    };
    page()
        .child(heading(panel.title, panel.hint, cx))
        .child(body.overflow_hidden())
        .into_any_element()
}

fn converter(cx: &App) -> AnyElement {
    let preset = |label: &'static str| slot(label, cx).px_3().h(px(28.)).rounded_full();
    page()
        .child(heading(
            "Convert / Compress",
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
