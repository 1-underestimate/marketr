//! Native UI over web views. GPUI draws on the window's surface and every web
//! view is a child window above it, so a GPUI menu or dialog that overlaps a
//! page is hidden under it. The host announces each overlay it opens:
//!
//! - [`OverlayKind::Popup`] (menus, dropdowns, small popovers): the overlay's
//!   rectangle is cut out of every web view's window region; the page stays
//!   live around it.
//! - [`OverlayKind::Modal`] (dialogs, a command palette): every web view is
//!   replaced by a snapshot image and hidden until the last modal ends.
//!
//! This module is the bookkeeping; [`crate::WebLayer`] applies it.

/// A rectangle in window coordinates, logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LogicalRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayKind {
    Popup,
    Modal,
}

/// Returned by `begin`; pass it to `update` and `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[must_use = "end the overlay with this token, or web views stay cut or hidden"]
pub struct OverlayToken(u64);

#[derive(Debug, Default)]
pub struct OverlaySet {
    next: u64,
    open: Vec<(OverlayToken, OverlayKind, Option<LogicalRect>)>,
}

impl OverlaySet {
    pub fn begin(&mut self, kind: OverlayKind, rect: Option<LogicalRect>) -> OverlayToken {
        self.next += 1;
        let token = OverlayToken(self.next);
        self.open.push((token, kind, rect));
        token
    }

    /// Move or resize an open overlay (popups are often measured a frame late).
    /// Returns false for an unknown token.
    pub fn update(&mut self, token: OverlayToken, rect: LogicalRect) -> bool {
        match self.open.iter_mut().find(|(t, _, _)| *t == token) {
            Some(entry) => {
                entry.2 = Some(rect);
                true
            }
            None => false,
        }
    }

    /// Returns the kind of the overlay that ended, if it was open.
    pub fn end(&mut self, token: OverlayToken) -> Option<OverlayKind> {
        let i = self.open.iter().position(|(t, _, _)| *t == token)?;
        Some(self.open.remove(i).1)
    }

    /// Rectangles to cut out of web views (open popups with a known size).
    pub fn holes(&self) -> Vec<LogicalRect> {
        self.open
            .iter()
            .filter(|(_, k, _)| *k == OverlayKind::Popup)
            .filter_map(|(_, _, r)| *r)
            .filter(|r| r.w > 0.0 && r.h > 0.0)
            .collect()
    }

    pub fn modal_open(&self) -> bool {
        self.open.iter().any(|(_, k, _)| *k == OverlayKind::Modal)
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32) -> LogicalRect {
        LogicalRect { x, y: 0.0, w: 10.0, h: 10.0 }
    }

    #[test]
    fn popups_cut_holes_modals_hide() {
        let mut s = OverlaySet::default();
        let menu = s.begin(OverlayKind::Popup, None);
        assert!(s.holes().is_empty(), "no size yet");
        assert!(s.update(menu, r(5.0)));
        assert_eq!(s.holes(), vec![r(5.0)]);
        assert!(!s.modal_open());
        let palette = s.begin(OverlayKind::Modal, Some(r(50.0)));
        assert!(s.modal_open());
        assert_eq!(s.holes(), vec![r(5.0)], "modals are not holes");
        assert_eq!(s.end(palette), Some(OverlayKind::Modal));
        assert!(!s.modal_open());
        assert_eq!(s.end(menu), Some(OverlayKind::Popup));
        assert!(s.is_empty());
    }

    #[test]
    fn tokens_are_single_use() {
        let mut s = OverlaySet::default();
        let a = s.begin(OverlayKind::Modal, None);
        let b = s.begin(OverlayKind::Modal, None);
        assert_ne!(a, b);
        assert_eq!(s.end(a), Some(OverlayKind::Modal));
        assert_eq!(s.end(a), None);
        assert!(s.modal_open(), "b is still open");
        assert!(!s.update(a, r(1.0)));
        assert_eq!(s.end(b), Some(OverlayKind::Modal));
        assert!(!s.modal_open());
    }

    #[test]
    fn empty_rects_are_ignored() {
        let mut s = OverlaySet::default();
        let _t = s.begin(OverlayKind::Popup, Some(LogicalRect { x: 0.0, y: 0.0, w: 0.0, h: 10.0 }));
        assert!(s.holes().is_empty());
    }
}
