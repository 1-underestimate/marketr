//! The board of a Storyboard pane: drawn with GPUI alone.
//!
//! `doc` is the folder's board (one for all panes), `view` a pane's look at
//! it (pan, zoom, tools, the text being typed), `paint` the drawing. What
//! the tools do is `crate::board_tools`, the zoom `crate::board_viewport`,
//! and the board itself app-core's `boards`.

mod doc;
mod paint;
mod view;

pub(super) use doc::{BoardDoc, BoardEvent};
pub(super) use view::{BoardView, BoardViewEvent, ListKind, bind_keys};
