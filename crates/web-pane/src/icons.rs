//! Toolbar icons as inline SVG, so the view does not depend on which icon
//! bundle the host registers. Simple 24x24 strokes drawn for this crate.

use gpui_kit::component::Icon;

macro_rules! stroke_svg {
    ($body:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" "#,
            r#"stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
            $body,
            "</svg>"
        )
        .as_bytes()
    };
}

pub const BACK: &[u8] = stroke_svg!(r#"<path d="M19 12H5"/><path d="M11 6l-6 6 6 6"/>"#);
pub const FORWARD: &[u8] = stroke_svg!(r#"<path d="M5 12h14"/><path d="M13 6l6 6-6 6"/>"#);
pub const RELOAD: &[u8] = stroke_svg!(r#"<path d="M20 12a8 8 0 1 1-2.3-5.7"/><path d="M20 4v5h-5"/>"#);
pub const STOP: &[u8] = stroke_svg!(r#"<path d="M6 6l12 12"/><path d="M18 6L6 18"/>"#);
pub const LOCK: &[u8] =
    stroke_svg!(r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>"#);
pub const CLIP: &[u8] = stroke_svg!(r#"<path d="M7 3h10a1 1 0 0 1 1 1v17l-6-4-6 4V4a1 1 0 0 1 1-1z"/>"#);
/// Corners of a frame around lines of text: reading the page into a note.
pub const EXTRACT: &[u8] = stroke_svg!(
    r#"<path d="M3 7V5a2 2 0 0 1 2-2h2"/><path d="M17 3h2a2 2 0 0 1 2 2v2"/><path d="M21 17v2a2 2 0 0 1-2 2h-2"/><path d="M7 21H5a2 2 0 0 1-2-2v-2"/><path d="M7 8h8"/><path d="M7 12h10"/><path d="M7 16h6"/>"#
);
pub const MENU: &[u8] =
    stroke_svg!(r#"<circle cx="12" cy="5" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="12" cy="19" r="1"/>"#);

pub fn icon(svg: &[u8]) -> Icon {
    Icon::default().data(svg)
}
