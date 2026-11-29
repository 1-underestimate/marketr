//! The graph view: the notes as dots and their links as lines, in place of
//! a Notes pane's note while the graph is switched on. A click on a dot
//! opens that note. The picture comes from `index` (the notes index lays
//! it out off the UI thread).

use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Shell;
use super::index::GraphPicture;
use crate::ui;
use crate::views;

impl Shell {
    /// Fetches the laid-out graph while the graph view is on; a new layout
    /// starts by itself when the notes changed. Called at the start of a
    /// frame.
    pub(super) fn sync_graph(&mut self, cx: &mut Context<Self>) {
        if self.notes_graph {
            self.graph = self.index.update(cx, |index, cx| index.graph(cx));
        }
    }

    /// The graph, as the body of a Notes pane.
    pub(super) fn render_graph(&self, section: u32, pane: u32, cx: &mut Context<Self>) -> AnyElement {
        let message = |text: &'static str, cx: &App| {
            views::page()
                .child(views::heading("Graph", "How the notes link to each other", cx))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(text),
                )
                .into_any_element()
        };
        let Some(picture) = self.graph.clone() else {
            return message("Reading the notes...", cx);
        };
        if picture.nodes.is_empty() {
            let text = if self.index.read(cx).is_loading() {
                "Reading the notes..."
            } else {
                "There are no notes in this folder yet. Create one with Ctrl+N."
            };
            return message(text, cx);
        }

        let theme = cx.theme();
        let (line, dot, faint, text, accent) = (
            theme.border,
            theme.muted_foreground,
            theme.muted_foreground.opacity(0.45),
            theme.foreground,
            theme.primary,
        );
        // With many notes only the well-linked ones are named; the rest
        // show their name under the pointer.
        let name_all = picture.nodes.len() <= ui::GRAPH_NAME_ALL_UP_TO;
        let place = |unit: f32| ui::GRAPH_MARGIN + unit * (1. - 2. * ui::GRAPH_MARGIN);

        let lines = canvas(|_, _, _| (), {
            let picture: Arc<GraphPicture> = picture.clone();
            move |bounds, _, window, _| {
                let at = |(x, y): (f32, f32)| {
                    point(
                        bounds.origin.x + bounds.size.width * place(x),
                        bounds.origin.y + bounds.size.height * place(y),
                    )
                };
                for (a, b) in &picture.edges {
                    let (Some(a), Some(b)) = (picture.nodes.get(*a), picture.nodes.get(*b)) else {
                        continue;
                    };
                    let mut path = PathBuilder::stroke(px(ui::GRAPH_LINE_WIDTH));
                    path.move_to(at(a.place));
                    path.line_to(at(b.place));
                    if let Ok(path) = path.build() {
                        window.paint_path(path, line);
                    }
                }
            }
        })
        .absolute()
        .inset_0();

        let mut dots = Vec::with_capacity(picture.nodes.len());
        for (index, node) in picture.nodes.iter().enumerate() {
            let radius = ui::GRAPH_DOT_RADIUS + (node.links as f32).sqrt().min(ui::GRAPH_DOT_GROWTH);
            let group = SharedString::from(format!("graph-node-{section}-{pane}-{index}"));
            let named = name_all || node.links >= ui::GRAPH_NAME_FROM_LINKS;
            let exists = node.path.is_some();
            // Near the right edge the name goes left of its dot, so it
            // stays inside the pane.
            let beside = px(radius * 2. + ui::GRAPH_LABEL_GAP);
            let label = div().absolute();
            let label = if node.place.0 > ui::GRAPH_LABEL_FLIP_FROM {
                label.right(beside)
            } else {
                label.left(beside)
            };
            let label = label
                .top(px(radius - ui::GRAPH_LABEL_HALF_HEIGHT))
                .text_xs()
                .whitespace_nowrap()
                .text_color(if exists { dot } else { faint })
                .when(!named, |label| label.invisible())
                .group_hover(group.clone(), move |style| style.visible().text_color(text))
                .child(node.label.clone());
            let path = node.path.clone();
            dots.push(
                div()
                    .id(group.clone())
                    .group(group.clone())
                    .absolute()
                    .left(relative(place(node.place.0)))
                    .top(relative(place(node.place.1)))
                    // Centred on its place.
                    .ml(px(-radius))
                    .mt(px(-radius))
                    .child(
                        div()
                            .size(px(radius * 2.))
                            .rounded_full()
                            .bg(if exists { dot } else { faint })
                            .group_hover(group, move |style| style.bg(accent)),
                    )
                    .child(label)
                    .when_some(path, |this, path| {
                        this.cursor_pointer().on_click(cx.listener(move |shell, _, window, cx| {
                            // The note takes the graph's place.
                            shell.notes_graph = false;
                            shell.focus_pane(section, pane, cx);
                            shell.open_file(path.clone(), window, cx);
                        }))
                    }),
            );
        }

        v_flex()
            .size_full()
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .h(px(ui::NOTE_HEADER_HEIGHT))
                    .flex()
                    .items_center()
                    .text_xs()
                    .text_color(dot)
                    .child(format!(
                        "{} notes, {} links",
                        picture.nodes.iter().filter(|node| node.path.is_some()).count(),
                        picture.edges.len()
                    )),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(lines)
                    .children(dots),
            )
            .into_any_element()
    }
}
