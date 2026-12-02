//! Drawing a board: the grid, strokes, texts and outlines, and the size of
//! a text. `Backdrop` is the part that stays still while something is drawn
//! or dragged over it: it is a view of its own that GPUI replays from the
//! last frame until it is told about a change.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use app_core::boards::{Area, Board, Item, Pos, Shape, Stroke, Text};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::board_viewport::{Viewport, screen_line};
use crate::ui;

/// The finished items in view.
pub(super) struct Backdrop {
    pub(super) items: Vec<Arc<Item>>,
    pub(super) view: Viewport,
}

impl Render for Backdrop {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (items, view) = (self.items.clone(), self.view);
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                paint_grid(bounds, &view, window, cx);
                for item in &items {
                    paint_item(item, (0., 0.), bounds, &view, window, cx);
                }
            },
        )
        .size_full()
    }
}

/// The sizes of a board's texts, measured when they change.
#[derive(Clone, Default)]
pub(super) struct Sizes(Rc<HashMap<u64, (Text, (f32, f32))>>);

impl Sizes {
    pub(super) fn update(&mut self, board: &Board, window: &Window, cx: &App) {
        let mut sizes = HashMap::new();
        for item in board.items() {
            let Shape::Text(text) = &item.shape else {
                continue;
            };
            let size = match self.0.get(&item.id) {
                Some((known, size)) if known.text == text.text && known.size == text.size => *size,
                _ => measure(&text.text, text.size, window, cx),
            };
            sizes.insert(item.id, (text.clone(), size));
        }
        self.0 = Rc::new(sizes);
    }

    pub(super) fn of(&self, item: &Item) -> (f32, f32) {
        self.0.get(&item.id).map_or((0., 0.), |(_, size)| *size)
    }
}

fn shape(line: &str, size: f32, color: Hsla, window: &Window, cx: &App) -> ShapedLine {
    let run = TextRun {
        len: line.len(),
        font: font(cx.theme().font_family.clone()),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(line.to_string().into(), px(size), &[run], None)
}

/// How wide and high `text` is at `size`.
pub(super) fn measure(text: &str, size: f32, window: &Window, cx: &App) -> (f32, f32) {
    let mut lines = 0;
    let mut width = 0f32;
    for line in text.split('\n') {
        lines += 1;
        let shaped = shape(line, size, black(), window, cx);
        width = width.max(f32::from(shaped.width()));
    }
    (width, lines as f32 * size * ui::BOARD_LINE_HEIGHT)
}

/// A place in the view, in the window.
fn in_window(p: Pos, bounds: Bounds<Pixels>) -> Point<Pixels> {
    point(bounds.origin.x + px(p.x), bounds.origin.y + px(p.y))
}

/// An area of the board, in the window.
pub(super) fn area_in_window(area: &Area, bounds: Bounds<Pixels>, view: &Viewport) -> Bounds<Pixels> {
    Bounds::from_corners(
        in_window(view.to_screen(area.min), bounds),
        in_window(view.to_screen(area.max), bounds),
    )
}

fn paint_grid(bounds: Bounds<Pixels>, view: &Viewport, window: &mut Window, cx: &App) {
    let gap = ui::BOARD_GRID_STEP * view.zoom();
    if gap < ui::BOARD_GRID_MIN_GAP {
        return;
    }
    let color = cx.theme().muted_foreground.opacity(ui::BOARD_GRID_ALPHA);
    let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    // Where the board's origin is decides where the dots are.
    let start = view.to_screen(Pos::new(0., 0.));
    let (left, top) = (start.x.rem_euclid(gap), start.y.rem_euclid(gap));
    let half = ui::BOARD_GRID_DOT / 2.;
    let (columns, rows) = ((size.0 / gap).ceil() as usize, (size.1 / gap).ceil() as usize);
    for row in 0..=rows {
        for column in 0..=columns {
            let at = Pos::new(left + column as f32 * gap - half, top + row as f32 * gap - half);
            let dot = Bounds::new(
                in_window(at, bounds),
                gpui_kit::size(px(ui::BOARD_GRID_DOT), px(ui::BOARD_GRID_DOT)),
            );
            window.paint_quad(fill(dot, color));
        }
    }
}

/// Draws an item, moved by `by` board units.
pub(super) fn paint_item(
    item: &Item,
    by: (f32, f32),
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &mut App,
) {
    match &item.shape {
        Shape::Stroke(stroke) => paint_stroke(stroke, by, bounds, view, window, cx),
        Shape::Text(text) => paint_text(text, by, bounds, view, window, cx),
    }
}

/// Draws a stroke as one smooth line with round ends; a dot as a disc.
pub(super) fn paint_stroke(
    stroke: &Stroke,
    by: (f32, f32),
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &App,
) {
    let color = ui::board_colour(stroke.color(), cx);
    let width = stroke.width() * view.zoom();
    let moved = stroke.points().iter().map(|p| p.moved(by.0, by.1));
    let line = screen_line(moved, view, ui::BOARD_LINE_STEP);
    if let [dot] = line[..] {
        let corner = in_window(dot.moved(-width / 2., -width / 2.), bounds);
        let disc = Bounds::new(corner, gpui_kit::size(px(width), px(width)));
        window.paint_quad(fill(disc, color).corner_radii(px(width / 2.)));
        return;
    }
    let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    }));
    let at = |p: Pos| in_window(p, bounds);
    path.move_to(at(line[0]));
    // Curves from middle to middle, bent by the points between.
    for pair in line[1..].windows(2) {
        let middle = Pos::new((pair[0].x + pair[1].x) / 2., (pair[0].y + pair[1].y) / 2.);
        path.curve_to(at(middle), at(pair[0]));
    }
    if let Some(last) = line.last() {
        path.line_to(at(*last));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn paint_text(
    text: &Text,
    by: (f32, f32),
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &mut App,
) {
    let color = ui::board_colour(text.color, cx);
    let size = text.size * view.zoom();
    let line_height = px(size * ui::BOARD_LINE_HEIGHT);
    let mut origin = in_window(view.to_screen(text.at.moved(by.0, by.1)), bounds);
    for line in text.text.split('\n') {
        if !line.is_empty() {
            let shaped = shape(line, size, color, window, cx);
            let _ = shaped.paint(origin, line_height, TextAlign::Left, None, window, cx);
        }
        origin.y += line_height;
    }
}

/// The outline of a selected item.
pub(super) fn paint_outline(
    area: &Area,
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &App,
) {
    let around = area_in_window(area, bounds, view).dilate(px(ui::BOARD_OUTLINE_GAP));
    window.paint_quad(outline(around, cx.theme().primary, BorderStyle::Solid));
}
