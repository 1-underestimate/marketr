//! One [`WebLayer`] per window: it knows every web view in the window, hides
//! the ones a frame did not paint, and is the overlay guard.
//!
//! The host renders [`WebLayer::tracker`] once in an element that is painted
//! every frame (the window root). Its prepaint counts frames; each web view
//! records the count when it paints; right after the frame, the layer hides
//! every view whose count is old. That covers section switches, closed panes
//! and moved tabs without the host calling anything.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{App, Bounds, Image, IntoElement, Pixels, Size, Styled as _, Window, canvas};

use crate::lifecycle::{Ask, DevRect, RegionPlan, Rest, VisibilityInput, region_plan, should_be_visible};
use crate::native::NativeWeb;
use crate::overlay::{LogicalRect, OverlayKind, OverlaySet, OverlayToken};

/// How long a modal waits for page snapshots before hiding the pages anyway.
const SNAPSHOT_WAIT: Duration = Duration::from_millis(400);

/// The geometry of one web view in the last frame that painted it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Geometry {
    pub document: DevRect,
    pub clip: DevRect,
    pub scale: f32,
}

/// A picture of the page shown while a modal is open, at its own size.
#[derive(Clone)]
pub(crate) struct Snapshot {
    pub image: Arc<Image>,
    /// Logical size of the picture (device pixels over the scale).
    pub size: Size<Pixels>,
}

/// What the layer, the element and the view share about one web view.
pub(crate) struct Slot {
    pub native: RefCell<Option<NativeWeb>>,
    pub geometry: Cell<Option<Geometry>>,
    /// Frame in which the page area (the native view's element) painted.
    pub seen_epoch: Cell<u64>,
    /// Frame in which the whole browser view painted (toolbar included).
    pub view_epoch: Cell<u64>,
    pub wanted: Cell<bool>,
    pub covered: Cell<bool>,
    pub snapshot: RefCell<Option<Snapshot>>,
    /// Hidden since, memory target, suspend asked, refusals.
    pub rest: Cell<Rest>,
    pub suspend_after: Cell<Duration>,
    pub create_requested: Cell<bool>,
    /// The view's own menu, a popup overlay. Ended by the layer when the view
    /// stops being painted, and by the view when it is dropped.
    pub menu: Cell<Option<OverlayToken>>,
}

impl Slot {
    pub fn new(suspend_after: Duration) -> Rc<Self> {
        Rc::new(Self {
            native: RefCell::new(None),
            geometry: Cell::new(None),
            seen_epoch: Cell::new(0),
            view_epoch: Cell::new(0),
            wanted: Cell::new(true),
            covered: Cell::new(false),
            snapshot: RefCell::new(None),
            rest: Cell::new(Rest::default()),
            suspend_after: Cell::new(suspend_after),
            create_requested: Cell::new(false),
            menu: Cell::new(None),
        })
    }

    pub fn is_shown(&self) -> bool {
        self.native.borrow().as_ref().is_some_and(|n| n.is_shown())
    }

    /// Apply the visibility rule and the region. Returns (shown now, starts
    /// to rest: hidden just now, or its memory target just went low).
    pub fn sync(&self, painted: bool, holes: &[DevRect]) -> (bool, bool) {
        let native = self.native.borrow();
        let Some(n) = native.as_ref() else { return (false, false) };
        let geometry = self.geometry.get().unwrap_or_default();
        let plan = region_plan(geometry.document, geometry.clip, holes);
        let visible = should_be_visible(VisibilityInput {
            created: n.alive(),
            painted,
            wanted: self.wanted.get(),
            has_area: plan != RegionPlan::Nothing,
            covered_by_modal: self.covered.get(),
        });
        if visible {
            n.set_bounds(geometry.document);
            n.apply_region(&plan);
            if !n.is_shown() {
                // Awake and at normal memory before it paints.
                let mut rest = self.rest.get();
                for ask in rest.show() {
                    apply(n, ask);
                }
                self.rest.set(rest);
                n.set_shown(true);
            }
            (true, false)
        } else {
            let just_hidden = n.is_shown();
            if just_hidden {
                n.set_shown(false);
            }
            let mut rest = self.rest.get();
            let low = rest.hide(Instant::now(), self.covered.get());
            self.rest.set(rest);
            if let Some(ask) = low {
                apply(n, ask);
            }
            (false, just_hidden || low.is_some())
        }
    }

    fn maybe_suspend(&self) {
        let mut rest = self.rest.get();
        if rest.due(Instant::now(), self.suspend_after.get(), self.covered.get())
            && let Some(n) = self.native.borrow().as_ref()
        {
            n.try_suspend();
            rest.asked_suspend();
            self.rest.set(rest);
        }
    }
}

fn apply(n: &NativeWeb, ask: Ask) {
    match ask {
        Ask::MemoryLow => n.set_memory_low(true),
        Ask::MemoryNormal => n.set_memory_low(false),
        Ask::Resume => n.resume(),
    }
}

pub(crate) fn schedule_suspend(slot: &Rc<Slot>, cx: &mut App) {
    let after = slot.suspend_after.get();
    if after.is_zero() {
        return;
    }
    wake_after(slot, after, cx);
}

/// WebView2 did not suspend the page: it stays hidden with its low target,
/// and is tried again later (if it is still hidden then).
pub(crate) fn suspend_refused(slot: &Rc<Slot>, cx: &mut App) {
    let mut rest = slot.rest.get();
    let wait = rest.refused(Instant::now(), slot.suspend_after.get());
    slot.rest.set(rest);
    if let Some(wait) = wait {
        wake_after(slot, wait, cx);
    }
}

fn wake_after(slot: &Rc<Slot>, wait: Duration, cx: &mut App) {
    let weak = Rc::downgrade(slot);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(wait.saturating_add(Duration::from_millis(20))).await;
        if let Some(slot) = weak.upgrade() {
            slot.maybe_suspend();
        }
    })
    .detach();
}

#[derive(Default)]
struct LayerInner {
    epoch: Cell<u64>,
    sweep_scheduled: Cell<bool>,
    slots: RefCell<Vec<Weak<Slot>>>,
    overlays: RefCell<OverlaySet>,
}

/// The web views of one window and its overlay guard. Cheap to clone.
#[derive(Clone, Default)]
pub struct WebLayer {
    inner: Rc<LayerInner>,
}

impl WebLayer {
    pub fn new() -> Self {
        Self::default()
    }

    /// A zero-size element to render once per frame in the window root.
    pub fn tracker(&self) -> impl IntoElement {
        let layer = self.clone();
        canvas(move |_, window, _| layer.on_frame(window), |_, _, _, _| {}).absolute().size_0()
    }

    /// Frames drawn with the tracker so far.
    pub fn frames(&self) -> u64 {
        self.inner.epoch.get()
    }

    /// Native web views in this window that are visible right now.
    pub fn visible_web_views(&self) -> usize {
        self.slots().iter().filter(|s| s.is_shown()).count()
    }

    /// Popups whose rectangles are cut out of web views right now.
    pub fn open_holes(&self) -> usize {
        self.inner.overlays.borrow().holes().len()
    }

    fn on_frame(&self, window: &mut Window) {
        let inner = &self.inner;
        inner.epoch.set(inner.epoch.get() + 1);
        if !inner.sweep_scheduled.replace(true) {
            let layer = self.clone();
            window.on_next_frame(move |_, cx| layer.sweep(cx));
        }
    }

    /// Runs right after a frame: hide what that frame did not paint, and end
    /// the menus of views it did not paint (their holes would stay in other
    /// views' windows).
    fn sweep(&self, cx: &mut App) {
        self.inner.sweep_scheduled.set(false);
        let epoch = self.inner.epoch.get();
        let mut menus_ended = false;
        for slot in self.slots() {
            if slot.view_epoch.get() != epoch
                && let Some(token) = slot.menu.take()
            {
                menus_ended |= self.inner.overlays.borrow_mut().end(token).is_some();
            }
            if slot.seen_epoch.get() != epoch || slot.covered.get() {
                let (_, hidden) = slot.sync(false, &[]);
                if hidden {
                    schedule_suspend(&slot, cx);
                }
            }
        }
        if menus_ended {
            self.resync();
        }
    }

    /// A new view. While a modal is open it starts covered: it may be created
    /// and placed, but is not shown over the modal.
    pub(crate) fn register(&self, slot: &Rc<Slot>) {
        if self.modal_open() {
            slot.covered.set(true);
        }
        self.inner.slots.borrow_mut().push(Rc::downgrade(slot));
    }

    fn slots(&self) -> Vec<Rc<Slot>> {
        let mut list = self.inner.slots.borrow_mut();
        list.retain(|w| w.strong_count() > 0);
        list.iter().filter_map(Weak::upgrade).collect()
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.inner.epoch.get()
    }

    /// Open popups in device pixels at `scale`.
    pub(crate) fn holes(&self, scale: f32) -> Vec<DevRect> {
        self.inner
            .overlays
            .borrow()
            .holes()
            .into_iter()
            .map(|r| DevRect::from_logical(r.x, r.y, r.w, r.h, scale))
            .collect()
    }

    pub fn modal_open(&self) -> bool {
        self.inner.overlays.borrow().modal_open()
    }

    // ------------------------------------------------------------ overlay guard

    /// Announce native UI that will overlap web views. `rect` is in window
    /// coordinates; popups may pass `None` and [`Self::update_overlay`] once
    /// measured. Every token must be ended with [`Self::end_overlay`].
    pub fn begin_overlay(
        &self,
        kind: OverlayKind,
        rect: Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) -> OverlayToken {
        let token = self.inner.overlays.borrow_mut().begin(kind, rect.map(logical));
        match kind {
            OverlayKind::Popup => self.resync(),
            OverlayKind::Modal => self.cover_all(cx),
        }
        window.refresh();
        token
    }

    /// Move or resize an open overlay. Safe to call from prepaint: the new
    /// holes apply at once, in the same frame.
    pub fn update_overlay(&self, token: OverlayToken, rect: Bounds<Pixels>) {
        let changed = {
            let mut set = self.inner.overlays.borrow_mut();
            let before = set.holes();
            set.update(token, logical(rect)) && set.holes() != before
        };
        if changed {
            self.resync();
        }
    }

    pub fn end_overlay(&self, token: OverlayToken, window: &mut Window) {
        self.end_overlay_now(token);
        window.refresh();
    }

    /// End an overlay without a window at hand (a view being dropped). The
    /// regions change at once; covered views show again on the next frame.
    pub(crate) fn end_overlay_now(&self, token: OverlayToken) {
        let ended = self.inner.overlays.borrow_mut().end(token);
        match ended {
            Some(OverlayKind::Popup) => self.resync(),
            Some(OverlayKind::Modal) if !self.modal_open() => {
                for slot in self.slots() {
                    slot.covered.set(false);
                    slot.snapshot.borrow_mut().take();
                }
            }
            _ => {}
        }
    }

    /// Re-apply regions to every shown view (holes changed). This may run in
    /// the middle of a frame (a popup measured in prepaint), before views have
    /// recorded that frame, so it only changes regions; the sweep after the
    /// frame still hides views the frame did not paint.
    fn resync(&self) {
        for slot in self.slots() {
            if !slot.is_shown() {
                continue;
            }
            let scale = slot.geometry.get().map(|g| g.scale).unwrap_or(1.0);
            slot.sync(true, &self.holes(scale));
        }
    }

    /// Start snapshots of every shown view; each view swaps its page for the
    /// image when it arrives. Views that are not on screen (another section,
    /// still being created) have nothing to show and are covered at once, so
    /// they cannot appear over the modal later. Views without a snapshot in
    /// time are hidden.
    fn cover_all(&self, cx: &mut App) {
        for slot in self.slots() {
            match slot.native.borrow().as_ref() {
                Some(n) if n.is_shown() => n.capture(),
                _ => slot.covered.set(true),
            }
        }
        let layer = self.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(SNAPSHOT_WAIT).await;
            if layer.modal_open() {
                for slot in layer.slots() {
                    if !slot.covered.get() {
                        slot.covered.set(true);
                        slot.sync(false, &[]);
                    }
                }
                cx.refresh();
            }
        })
        .detach();
    }
}

fn logical(b: Bounds<Pixels>) -> LogicalRect {
    LogicalRect {
        x: f32::from(b.origin.x),
        y: f32::from(b.origin.y),
        w: f32::from(b.size.width),
        h: f32::from(b.size.height),
    }
}
