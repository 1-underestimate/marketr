//! The element that places a native web view: its prepaint moves the window to
//! the element's bounds (same frame), applies the region and shows it; its
//! paint records the frame for the layer's "not painted, hide it" sweep.

use std::rc::Rc;

use gpui_kit::{
    App, Bounds, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId,
    LayoutId, MouseDownEvent, Pixels, Size, Style, WeakEntity, Window,
};

use crate::layer::{Geometry, Slot, WebLayer, schedule_suspend};
use crate::lifecycle::DevRect;
use crate::view::BrowserView;

pub(crate) struct WebArea {
    slot: Rc<Slot>,
    layer: WebLayer,
    view: WeakEntity<BrowserView>,
}

impl WebArea {
    pub fn new(slot: Rc<Slot>, layer: WebLayer, view: WeakEntity<BrowserView>) -> Self {
        Self { slot, layer, view }
    }
}

fn dev(b: Bounds<Pixels>, scale: f32) -> DevRect {
    DevRect::from_logical(
        f32::from(b.origin.x),
        f32::from(b.origin.y),
        f32::from(b.size.width),
        f32::from(b.size.height),
        scale,
    )
}

impl Element for WebArea {
    type RequestLayoutState = ();
    type PrepaintState = Option<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = Style { size: Size::full(), flex_shrink: 1., ..Default::default() };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let scale = window.scale_factor();
        let clip = window.content_mask().bounds;
        self.slot.geometry.set(Some(Geometry { document: dev(bounds, scale), clip: dev(clip, scale), scale }));

        // Create the native view after the first frame that gave it a size.
        let has_size = f32::from(bounds.size.width) >= 1.0 && f32::from(bounds.size.height) >= 1.0;
        if has_size && !self.slot.create_requested.replace(true) {
            let view = self.view.clone();
            window.on_next_frame(move |window, cx| {
                let _ = view.update(cx, |v, cx| v.start_create(window, cx));
            });
        }

        let (shown, hidden) = self.slot.sync(true, &self.layer.holes(scale));
        if hidden {
            schedule_suspend(&self.slot, cx);
        }
        let visible = bounds.intersect(&clip);
        (shown && !visible.is_empty()).then(|| window.insert_hitbox(visible, HitboxBehavior::BlockMouse))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        _: &mut App,
    ) {
        self.slot.seen_epoch.set(self.layer.epoch());
        let area = hitbox.as_ref().map(|h| h.bounds).unwrap_or(bounds);
        let slot = self.slot.clone();
        // A click on GPUI outside the page takes keyboard focus back from it.
        window.on_mouse_event(move |event: &MouseDownEvent, _, _, _| {
            if !area.contains(&event.position)
                && let Some(n) = slot.native.borrow().as_ref()
            {
                n.focus_parent();
            }
        });
    }
}
