//! Drawing a board: the grid, strokes, texts and outlines, and the size of
//! a text. `Backdrop` is the part that stays still while something is drawn
//! or dragged over it: it is a view of its own that GPUI replays from the
//! last frame until it is told about a change.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use app_core::boards::{Area, Board, Card, Figure, Item, Line, Picture, Pos, Shape, Stroke, Text};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::board_cards::Face;
use crate::board_outline::{self, Outline, Outlines};
use crate::board_tools::{Handle, Handles, Transform};
use crate::board_viewport::Viewport;
use crate::thumbnail;
use crate::ui;

/// The finished items in view.
pub(super) struct Backdrop {
    pub(super) items: Vec<Arc<Item>>,
    pub(super) view: Viewport,
    pub(super) look: Look,
}

impl Render for Backdrop {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (items, view, look) = (self.items.clone(), self.view, self.look.clone());
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                // The strokes not drawn this time nor the next let go of
                // their outlines.
                look.outlines.borrow_mut().turn();
                paint_grid(bounds, &view, window, cx);
                for item in &items {
                    paint_item(item, (0., 0.), &look, bounds, &view, window, cx);
                }
            },
        )
        .size_full()
    }
}

/// What drawing items needs besides them: the folder their files are in,
/// what the note of each card shows, by its path, and the outlines of the
/// strokes drawn lately.
#[derive(Clone, Default)]
pub(super) struct Look {
    pub(super) root: Option<PathBuf>,
    pub(super) faces: Rc<HashMap<String, Face>>,
    pub(super) outlines: Rc<RefCell<Outlines>>,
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
    look: &Look,
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &mut App,
) {
    match &item.shape {
        Shape::Stroke(stroke) => {
            let color = ui::board_colour(stroke.color(), cx);
            let mut outlines = look.outlines.borrow_mut();
            if let Some(outline) = outlines.get(item.id, stroke, view.zoom(), ui::BOARD_LINE_STEP) {
                paint_covered(outline, color, by, bounds, view, window);
            }
        }
        Shape::Text(text) => paint_text(text, by, bounds, view, window, cx),
        Shape::Image(picture) => paint_picture(picture, by, look, bounds, view, window, cx),
        Shape::Card(card) => paint_card(card, by, look, bounds, view, window, cx),
        shape => paint_shape(shape, by, bounds, view, window, cx),
    }
}

/// An image file of the folder as a board shows it, read off the UI thread
/// the first time it is in view and kept by GPUI while the app runs. It is
/// read with the Asset Library's limits and shrunk to what a board needs
/// (`thumbnail::decode_whole`): GPUI's own `ImageAssetLoader` reads and
/// decodes any file whole, whatever its header claims.
pub(super) enum BoardImage {}

impl Asset for BoardImage {
    type Source = PathBuf;
    type Output = Result<Arc<RenderImage>, SharedString>;

    fn load(path: PathBuf, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let svg = cx.svg_renderer();
        async move {
            let picture = thumbnail::decode_whole(&path, ui::BOARD_IMAGE_MAX_SIDE, &svg)?;
            Ok(Arc::new(RenderImage::new(vec![image::Frame::new(picture)])))
        }
    }
}

/// An image, read from its file the first time it is in view. Until it
/// is, and when it cannot be, a quiet tile shows; one that cannot be read
/// says its path.
fn paint_picture(
    picture: &Picture,
    by: (f32, f32),
    look: &Look,
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &mut App,
) {
    let frame = area_in_window(&picture.frame().moved(by.0, by.1), bounds, view);
    let image = look
        .root
        .as_ref()
        .and_then(|root| window.use_asset::<BoardImage>(&root.join(&picture.path), cx));
    match image {
        Some(Ok(image)) => {
            let _ = window.paint_image(frame, frame, Corners::default(), image, 0, false);
        }
        Some(Err(_)) => paint_tile(frame, Some(&picture.path), window, cx),
        None => paint_tile(frame, None, window, cx),
    }
}

/// A quiet tile where a file shows, with a line in it.
fn paint_tile(frame: Bounds<Pixels>, label: Option<&str>, window: &mut Window, cx: &mut App) {
    let theme = cx.theme();
    let (fill_colour, border, muted) = (theme.muted, theme.border, theme.muted_foreground);
    window.paint_quad(quad(frame, px(ui::BOARD_TILE_RADIUS), fill_colour, px(ui::HAIRLINE), border, BorderStyle::Solid));
    let Some(label) = label else {
        return;
    };
    let inner = frame.inset(px(ui::BOARD_TILE_PADDING));
    window.with_content_mask(Some(ContentMask { bounds: inner }), |window| {
        paint_wrapped(label, ui::BOARD_TILE_TEXT, muted, inner, 3, window, cx);
    });
}

/// `text` from the top left of `room`, wrapped to its width, `lines` lines
/// at most; how high it came out.
fn paint_wrapped(
    text: &str,
    size: f32,
    color: Hsla,
    room: Bounds<Pixels>,
    lines: usize,
    window: &mut Window,
    cx: &mut App,
) -> Pixels {
    let run = TextRun {
        len: text.len(),
        font: font(cx.theme().font_family.clone()),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line_height = px(size * ui::BOARD_LINE_HEIGHT);
    let shaped = window.text_system().shape_text(
        text.to_string().into(),
        px(size),
        &[run],
        Some(room.size.width),
        Some(lines),
    );
    let mut origin = room.origin;
    for line in shaped.into_iter().flatten() {
        let shown = (line.wrap_boundaries.len() + 1).min(lines);
        let _ = line.paint(origin, line_height, TextAlign::Left, None, window, cx);
        origin.y += line_height * shown as f32;
    }
    origin.y - room.origin.y
}

/// A note as a card: the site it was clipped from, its title and its
/// first lines, at the board's zoom.
fn paint_card(
    card: &Card,
    by: (f32, f32),
    look: &Look,
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &mut App,
) {
    let zoom = view.zoom();
    let frame = area_in_window(&card.frame().moved(by.0, by.1), bounds, view);
    let theme = cx.theme();
    let (face_colour, border, text, muted, accent) =
        (theme.popover, theme.border, theme.foreground, theme.muted_foreground, theme.primary);
    let radius = px(ui::BOARD_CARD_RADIUS * zoom);
    window.paint_quad(quad(frame, radius, face_colour, px(ui::CARD_BORDER), border, BorderStyle::Solid));
    // Too small to read: the card alone.
    if ui::BOARD_CARD_TEXT * zoom < ui::BOARD_CARD_LEAST_TEXT {
        return;
    }
    let Some(face) = look.faces.get(&card.path) else {
        return;
    };
    let mut room = frame.inset(px(ui::BOARD_CARD_PADDING * zoom));
    window.with_content_mask(Some(ContentMask { bounds: room }), |window| {
        let mut write = |line: &str, size: f32, color: Hsla, lines: usize, room: &mut Bounds<Pixels>| {
            let high = paint_wrapped(line, size * zoom, color, *room, lines, window, cx);
            let gap = px(ui::BOARD_CARD_GAP * zoom);
            room.origin.y += high + gap;
            room.size.height -= high + gap;
        };
        if let Some(site) = &face.site {
            write(site, ui::BOARD_CARD_SITE, accent, 1, &mut room);
        }
        write(&face.title, ui::BOARD_CARD_TITLE, text, 2, &mut room);
        if face.missing {
            let gone = format!("Not in the folder: {}", card.path);
            write(&gone, ui::BOARD_CARD_TEXT, muted, 3, &mut room);
        } else if !face.lines.is_empty() {
            let line_height = ui::BOARD_CARD_TEXT * zoom * ui::BOARD_LINE_HEIGHT;
            let lines = (f32::from(room.size.height) / line_height).floor().max(1.) as usize;
            write(&face.lines.join(" "), ui::BOARD_CARD_TEXT, muted, lines, &mut room);
        }
    });
}

/// Draws what is drawn with lines: a stroke, a rectangle, an ellipse, a
/// line or an arrow. Other shapes are not drawn by this.
pub(super) fn paint_shape(
    shape: &Shape,
    by: (f32, f32),
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &App,
) {
    match shape {
        Shape::Stroke(stroke) => paint_stroke(stroke, by, bounds, view, window, cx),
        Shape::Rect(figure) => paint_figure(figure, false, by, bounds, view, window, cx),
        Shape::Ellipse(figure) => paint_figure(figure, true, by, bounds, view, window, cx),
        Shape::Line(line) => paint_line(line, false, by, bounds, view, window, cx),
        Shape::Arrow(line) => paint_line(line, true, by, bounds, view, window, cx),
        Shape::Text(_) | Shape::Image(_) | Shape::Card(_) => {}
    }
}

/// A line's look: its width on the screen, round at its ends and bends.
fn line_builder(width: f32) -> PathBuilder {
    PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..StrokeOptions::default()
    }))
}

/// A rectangle or an ellipse: its outline centred on the edges of its box,
/// its inside filled at a low opacity when it is filled.
fn paint_figure(
    figure: &Figure,
    ellipse: bool,
    by: (f32, f32),
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &App,
) {
    let color = ui::board_colour(figure.color, cx);
    let inside = color.opacity(ui::BOARD_FILL_ALPHA);
    let width = figure.width * view.zoom();
    let frame = area_in_window(&figure.frame().moved(by.0, by.1), bounds, view);
    if !ellipse {
        let background = if figure.fill { inside } else { transparent_black() };
        let outer = frame.dilate(px(width / 2.));
        window.paint_quad(quad(outer, px(0.), background, px(width), color, BorderStyle::Solid));
        return;
    }
    if figure.fill
        && let Some(path) = oval(PathBuilder::fill(), frame)
    {
        window.paint_path(path, inside);
    }
    if let Some(path) = oval(line_builder(width), frame) {
        window.paint_path(path, color);
    }
}

/// The ellipse that fills `frame`, as four curves.
fn oval(mut path: PathBuilder, frame: Bounds<Pixels>) -> Option<Path> {
    // How far along a quarter its control points are, for a round curve.
    const K: f32 = 0.552_284_8;
    let center = frame.center();
    let (x, y) = (f32::from(center.x), f32::from(center.y));
    let (rx, ry) = (f32::from(frame.size.width) / 2., f32::from(frame.size.height) / 2.);
    let at = |dx: f32, dy: f32| point(px(x + dx), px(y + dy));
    path.move_to(at(rx, 0.));
    path.cubic_bezier_to(at(0., ry), at(rx, K * ry), at(K * rx, ry));
    path.cubic_bezier_to(at(-rx, 0.), at(-K * rx, ry), at(-rx, K * ry));
    path.cubic_bezier_to(at(0., -ry), at(-rx, -K * ry), at(-K * rx, -ry));
    path.cubic_bezier_to(at(rx, 0.), at(K * rx, -ry), at(rx, -K * ry));
    path.close();
    path.build().ok()
}

/// A straight line; an arrow with its open head at the end.
fn paint_line(
    line: &Line,
    arrow: bool,
    by: (f32, f32),
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &App,
) {
    let at = |p: Pos| in_window(view.to_screen(p.moved(by.0, by.1)), bounds);
    let mut path = line_builder(line.width * view.zoom());
    path.move_to(at(line.from));
    path.line_to(at(line.to));
    if arrow && let Some([left, right]) = line.head() {
        path.move_to(at(left));
        path.line_to(at(line.to));
        path.line_to(at(right));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, ui::board_colour(line.color, cx));
    }
}

/// Draws a stroke as one smooth line with round ends; a dot as a disc.
/// Outlined anew: for the line being drawn. A stroke on the board keeps its
/// outline (`paint_item`).
fn paint_stroke(
    stroke: &Stroke,
    by: (f32, f32),
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &App,
) {
    let band = board_outline::band(view.zoom());
    if let Some(outline) = board_outline::outline(stroke, band, ui::BOARD_LINE_STEP) {
        paint_covered(&outline, ui::board_colour(stroke.color(), cx), by, bounds, view, window);
    }
}

/// Fills a stroke's outline, scaled from its band to the view's zoom and
/// moved by `by` board units.
fn paint_covered(
    outline: &Outline,
    color: Hsla,
    by: (f32, f32),
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
) {
    let scale = view.zoom() / outline.band;
    let origin = in_window(view.to_screen(outline.origin.moved(by.0, by.1)), bounds);
    let at = |p: Pos| point(origin.x + px(p.x * scale), origin.y + px(p.y * scale));
    let steps = match &outline.shape {
        board_outline::Shape::Dot(width) => {
            let width = width * scale;
            let corner = point(origin.x - px(width / 2.), origin.y - px(width / 2.));
            let disc = Bounds::new(corner, gpui_kit::size(px(width), px(width)));
            window.paint_quad(fill(disc, color).corner_radii(px(width / 2.)));
            return;
        }
        board_outline::Shape::Steps(steps) => steps,
    };
    if let Some(path) = covered_path(steps, at) {
        window.paint_path(path, color);
    }
}

/// The path that fills an outline, its places put `at` the window.
fn covered_path(steps: &[board_outline::Step], at: impl Fn(Pos) -> Point<Pixels>) -> Option<Path> {
    // Where the outline goes round itself, as a line crossing itself does,
    // it stays filled.
    let rule = FillOptions { fill_rule: FillRule::NonZero };
    let mut path = PathBuilder::fill().with_style(PathStyle::Fill(rule));
    for step in steps {
        match *step {
            board_outline::Step::Move(to) => path.move_to(at(to)),
            board_outline::Step::Line(to) => path.line_to(at(to)),
            board_outline::Step::Quad(control, to) => path.curve_to(at(to), at(control)),
            board_outline::Step::Cubic(a, b, to) => path.cubic_bezier_to(at(to), at(a), at(b)),
            board_outline::Step::Close => path.close(),
        }
    }
    path.build().ok()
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

/// `area` taken from the box `from` to the box `to`, as a resize takes the
/// places of an item.
pub(super) fn carried(area: &Area, from: &Area, to: &Area) -> Area {
    let along = |p: Pos| {
        let factor = |was: f32, now: f32| if was > 0. { now / was } else { 1. };
        Pos::new(
            to.min.x + (p.x - from.min.x) * factor(from.width(), to.width()),
            to.min.y + (p.y - from.min.y) * factor(from.height(), to.height()),
        )
    };
    Area::between(along(area.min), along(area.max))
}

/// The handles of the selection, where they are now: with a resize going
/// on, around the box as it is being dragged.
pub(super) fn paint_handles(
    handles: &Handles,
    transform: Option<Transform>,
    bounds: Bounds<Pixels>,
    view: &Viewport,
    window: &mut Window,
    cx: &App,
) {
    let (ring, face) = (cx.theme().primary, cx.theme().background);
    let half = ui::BOARD_HANDLE_SIZE / 2.;
    // The box of several items, with its handles on it.
    let several = handles.grips.iter().all(|(handle, _)| matches!(handle, Handle::Box(..)));
    let frame = match transform {
        Some(Transform::Scale(_, to)) => to,
        Some(Transform::Move(dx, dy)) => handles.frame.moved(dx, dy),
        _ => handles.frame,
    };
    if several {
        let around = area_in_window(&frame, bounds, view).dilate(px(ui::BOARD_OUTLINE_GAP));
        window.paint_quad(outline(around, ring.opacity(ui::BOARD_GROUP_ALPHA), BorderStyle::Solid));
    }
    for (handle, place) in &handles.grips {
        let center = match (handle, transform) {
            (Handle::Box(x, y), _) => {
                let around = area_in_window(&frame, bounds, view).dilate(px(ui::BOARD_OUTLINE_GAP));
                let side = |side: i8, min: Pixels, max: Pixels| match side {
                    -1 => min,
                    0 => (min + max) / 2.,
                    _ => max,
                };
                point(side(*x, around.left(), around.right()), side(*y, around.top(), around.bottom()))
            }
            (Handle::End { to_end, .. }, Some(Transform::Ends(_, from, to))) => {
                in_window(view.to_screen(if *to_end { to } else { from }), bounds)
            }
            (Handle::End { .. }, Some(Transform::Move(dx, dy))) => in_window(view.to_screen(place.moved(dx, dy)), bounds),
            (Handle::End { .. }, _) => in_window(view.to_screen(*place), bounds),
        };
        let square = Bounds::new(
            point(center.x - px(half), center.y - px(half)),
            gpui_kit::size(px(ui::BOARD_HANDLE_SIZE), px(ui::BOARD_HANDLE_SIZE)),
        );
        let radius = if matches!(handle, Handle::End { .. }) { px(half) } else { px(ui::BOARD_HANDLE_RADIUS) };
        window.paint_quad(quad(square, radius, face, px(ui::BOARD_HANDLE_BORDER), ring, BorderStyle::Solid));
    }
}

/// How long drawing 500 strokes takes per frame, the old way and with kept
/// outlines. Not run with the others; to see the numbers:
/// `cargo test -p app time_500_strokes -- --ignored --nocapture`
#[cfg(test)]
mod timing {
    use super::*;
    use app_core::boards::Color;
    use std::time::Instant;

    /// 500 lines drawn by hand, as a pen records them: 80 places 3 apart,
    /// bending a little, 4 wide, spread over 2000 by 1200.
    fn strokes() -> Vec<Stroke> {
        let mut seed = 7u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f32 / (1u64 << 31) as f32
        };
        (0..500)
            .map(|_| {
                let (mut x, mut y) = (next() * 2000., next() * 1200.);
                let mut angle = next() * 6.28;
                let points = (0..80)
                    .map(|_| {
                        angle += (next() - 0.5) * 0.3;
                        x += angle.cos() * 3.;
                        y += angle.sin() * 3.;
                        Pos::new(x, y)
                    })
                    .collect();
                Stroke::new(points, Color::Ink, 4.).unwrap()
            })
            .collect()
    }

    /// The old way: GPUI outlines the line on every frame.
    fn gpui_path(stroke: &Stroke, view: &Viewport, bounds: Bounds<Pixels>) -> Path {
        let line = crate::board_outline::thinned(
            stroke.points().iter().map(|p| view.to_screen(*p)),
            ui::BOARD_LINE_STEP,
        );
        let mut path = line_builder(stroke.width() * view.zoom());
        let at = |p: Pos| in_window(p, bounds);
        path.move_to(at(line[0]));
        for pair in line[1..].windows(2) {
            let middle = Pos::new((pair[0].x + pair[1].x) / 2., (pair[0].y + pair[1].y) / 2.);
            path.curve_to(at(middle), at(pair[0]));
        }
        path.line_to(at(*line.last().unwrap()));
        path.build().unwrap()
    }

    fn placed(outline: &Outline, view: &Viewport, bounds: Bounds<Pixels>) -> Path {
        let scale = view.zoom() / outline.band;
        let origin = in_window(view.to_screen(outline.origin), bounds);
        let at = |p: Pos| point(origin.x + px(p.x * scale), origin.y + px(p.y * scale));
        let board_outline::Shape::Steps(steps) = &outline.shape else {
            panic!("not a line");
        };
        covered_path(steps, at).unwrap()
    }

    #[::core::prelude::v1::test]
    #[ignore]
    fn time_500_strokes() {
        let strokes = strokes();
        let bounds = Bounds::new(point(px(0.), px(0.)), gpui_kit::size(px(1200.), px(800.)));
        let rounds = 20;
        for zoom in [0.55f32, 1.] {
            let mut view = Viewport::default();
            view.zoom_to(zoom, Pos::new(0., 0.));
            let mut outlines = Outlines::default();
            let (mut old, mut fresh, mut kept, mut bins) = (0f64, 0f64, 0f64, 0f64);
            for round in 0..rounds {
                // Each frame the view has panned a little.
                view.pan(3., 2.);
                outlines.turn();
                for (id, stroke) in strokes.iter().enumerate() {
                    let t = Instant::now();
                    std::hint::black_box(gpui_path(stroke, &view, bounds));
                    old += t.elapsed().as_secs_f64();
                    let t = Instant::now();
                    let band = board_outline::band(zoom);
                    let made = board_outline::outline(stroke, band, ui::BOARD_LINE_STEP).unwrap();
                    std::hint::black_box(placed(&made, &view, bounds));
                    fresh += t.elapsed().as_secs_f64();
                    let t = Instant::now();
                    let outline = outlines.get(id as u64, stroke, zoom, ui::BOARD_LINE_STEP).unwrap();
                    let path = placed(outline, &view, bounds);
                    // The first round outlines; the rest only place.
                    if round > 0 {
                        kept += t.elapsed().as_secs_f64();
                    }
                    let t = Instant::now();
                    std::hint::black_box(PaintedPath::new(path, 1.5, ContentMask { bounds }, black().into()));
                    bins += t.elapsed().as_secs_f64();
                }
            }
            let ms = |s: f64, n: usize| s * 1000. / n as f64;
            eprintln!(
                "zoom {zoom}: outlined by GPUI {:.2} ms, outlined here {:.2} ms, kept and placed {:.2} ms, binned {:.2} ms (per frame)",
                ms(old, rounds),
                ms(fresh, rounds),
                ms(kept, rounds - 1),
                ms(bins, rounds),
            );
        }
    }
}
