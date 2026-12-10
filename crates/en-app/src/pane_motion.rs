//! Motion for panes (plan 10, Task 7): a pane-background cover over the part of the layout that a
//! split, resize or close changed, and the scrim of inactive panes crossfading on a focus change.
//! Paint only: layout and focus are final when the event arrives, nothing here takes the pointer,
//! and nothing reads a tween's value back.
use crate::motion::tokens::{FAST, MID, REDUCED_FADE};
use crate::motion::{fx, Level, Motion};
use crate::panes::INACTIVE_SCRIM;
use crate::workspace::Workspace;
use en_editor::MotionEvent;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::Duration;

/// The panes whose scrim is crossfading, by node. Read by the dock's renderer.
pub(crate) type ScrimFades = Rc<RefCell<HashMap<u64, ScrimFade>>>;

#[derive(Clone, Copy)]
pub(crate) struct ScrimFade {
    gen_: usize,
    /// The scrim is arriving (the pane lost focus), else leaving.
    arriving: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Split { below: bool },
    Resize,
    Close,
}

struct Cover {
    gen_: usize,
    kind: Kind,
    /// As last painted before the change: of the pane split, resized or closed.
    from: Bounds<Pixels>,
    /// The keyed pane's recorder slot, read at paint.
    live: Rc<Cell<Bounds<Pixels>>>,
    /// Removes the cover when its time is up; a replaced cover drops it.
    _expiry: Task<()>,
}

#[derive(Default)]
pub(crate) struct PaneMotion {
    /// One cover per pane.
    covers: BTreeMap<u64, Cover>,
    pub(crate) fades: ScrimFades,
    /// Ends the current crossfade; a newer focus change replaces it.
    fade_expiry: Option<Task<()>>,
    /// Keys the effects, so each event starts its own.
    gen_: usize,
}

impl PaneMotion {
    pub(crate) fn covered(&self) -> Vec<u64> {
        self.covers.keys().copied().collect()
    }
}

impl Workspace {
    pub(crate) fn pane_motion_event(&mut self, ev: &MotionEvent, cx: &mut Context<Self>) {
        if Motion::level(cx) == Level::Off {
            return;
        }
        match *ev {
            MotionEvent::PaneSplit { pane, new_pane, below } => self.cover(new_pane, pane, Kind::Split { below }, MID, cx),
            MotionEvent::PaneResized { pane } => self.cover(pane, pane, Kind::Resize, MID, cx),
            MotionEvent::PaneClosed { pane } => self.cover(pane, pane, Kind::Close, FAST, cx),
            MotionEvent::PaneFocused { from, to } => self.crossfade_scrim(from, to, cx),
            _ => {}
        }
    }

    /// Covers `key`'s change, starting from where `of` was last painted (not yet repainted).
    fn cover(&mut self, key: u64, of: u64, kind: Kind, ms: u64, cx: &mut Context<Self>) {
        let from = self.pane_bounds.borrow().get(&of).map(|b| b.get()).unwrap_or_default();
        // A new pane has no slot until the dock first renders it, after this layer is built: make it
        // here, so the cover is painted from the first frame.
        let live = self.pane_bounds.borrow_mut().entry(key).or_default().clone();
        let ms = if Motion::level(cx) == Level::Reduced { REDUCED_FADE } else { ms };
        self.pane_motion.gen_ += 1;
        let gen_ = self.pane_motion.gen_;
        let expiry = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            this.update(cx, |w, cx| {
                if w.pane_motion.covers.get(&key).is_some_and(|c| c.gen_ == gen_) {
                    w.pane_motion.covers.remove(&key);
                    cx.notify();
                }
            })
            .ok();
        });
        self.pane_motion.covers.insert(key, Cover { gen_, kind, from, live, _expiry: expiry });
        cx.notify();
    }

    fn crossfade_scrim(&mut self, from: Option<u64>, to: u64, cx: &mut Context<Self>) {
        if !self.settings.dim_inactive_panes {
            return;
        }
        let ms = if Motion::level(cx) == Level::Reduced { REDUCED_FADE } else { FAST };
        let m = &mut self.pane_motion;
        m.gen_ += 1;
        let gen_ = m.gen_;
        let mut fades = m.fades.borrow_mut();
        fades.clear();
        fades.insert(to, ScrimFade { gen_, arriving: false });
        if let Some(from) = from {
            fades.insert(from, ScrimFade { gen_, arriving: true });
        }
        drop(fades);
        m.fade_expiry = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            this.update(cx, |w, cx| {
                w.pane_motion.fades.borrow_mut().clear();
                cx.refresh_windows();
            })
            .ok();
        }));
        cx.refresh_windows();
    }

    /// The covers, painted over the dock. Drawn after it, so a pane's bounds are this frame's.
    pub(crate) fn pane_cover_layer(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let bg = self.palette.get().bg;
        let moves = Motion::level(cx) == Level::Full;
        self.pane_motion
            .covers
            .iter()
            .map(|(pane, c)| {
                let (kind, from, live) = (c.kind, c.from, c.live.clone());
                let key = ElementId::Name(format!("pane-cover-{pane}-{}", c.gen_).into());
                let draw = move |d: f32| quad(kind, from, live, bg, moves, d);
                if kind == Kind::Close {
                    fx::ink_out(key, cx, draw)
                } else {
                    fx::ink_in(key, cx, draw)
                }
            })
            .collect()
    }
}

/// One cover at progress `d`: an absolute canvas with no listener, so no hitbox. Without `moves` it
/// only fades, over the final rectangle.
fn quad(kind: Kind, from: Bounds<Pixels>, live: Rc<Cell<Bounds<Pixels>>>, bg: Hsla, moves: bool, d: f32) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let now = live.get();
            let slid = if moves { d } else { 0.0 };
            let rect = match kind {
                Kind::Close => from,
                // The divider starts at the split pane's far edge and ends at the new pane's near one.
                Kind::Split { below } => {
                    let (near, far) = (ends(now, below).0, ends(from, below).1);
                    strip(from, now, below, far, near, slid)
                }
                Kind::Resize => {
                    let below = from.size.width == now.size.width;
                    let ((a, b), (c, e)) = (ends(from, below), ends(now, below));
                    // The far edge moved, unless the near one did.
                    let (old, new) = if a == c { (b, e) } else { (a, c) };
                    strip(from, now, below, old, new, slid)
                }
            };
            // A resize that moves stays opaque; a new pane and a closed one fade.
            let alpha = if moves && kind == Kind::Resize { 1.0 } else { 1.0 - d };
            if d < 1.0 && rect.size.width > px(0.) && rect.size.height > px(0.) {
                window.paint_quad(fill(rect, bg.opacity(alpha.clamp(0.0, 1.0))));
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

/// The start and end of `b` along the split's axis.
fn ends(b: Bounds<Pixels>, below: bool) -> (f32, f32) {
    if below {
        (f32::from(b.top()), f32::from(b.bottom()))
    } else {
        (f32::from(b.left()), f32::from(b.right()))
    }
}

/// Between the divider on its way from `old` to `new` (at `d`) and `new`, across `now`. Empty while
/// either pane has not been painted.
fn strip(from: Bounds<Pixels>, now: Bounds<Pixels>, below: bool, old: f32, new: f32, d: f32) -> Bounds<Pixels> {
    if from.size.width <= px(0.) || now.size.width <= px(0.) {
        return Bounds::default();
    }
    let at = old + (new - old) * d;
    let (a, b) = (px(at.min(new)), px(at.max(new)));
    if below {
        Bounds::from_corners(point(now.left(), a), point(now.right(), b))
    } else {
        Bounds::from_corners(point(a, now.top()), point(b, now.bottom()))
    }
}

/// A group's scrim: none, full (`dimmed`), or the crossfade running on it.
pub(crate) fn scrim(node: u64, dimmed: bool, fade: Option<ScrimFade>, bg: Hsla, cx: &App) -> Option<AnyElement> {
    // No id and no listener, so no hitbox: the pointer reaches the pane beneath.
    let quad = move |k: f32| div().absolute().top_0().left_0().size_full().bg(bg.opacity(INACTIVE_SCRIM * k)).into_any_element();
    match fade.filter(|f| f.arriving == dimmed && Motion::level(cx) != Level::Off) {
        Some(f) => {
            let key = ElementId::Name(format!("pane-scrim-{node}-{}", f.gen_).into());
            Some(fx::ink_out(key, cx, move |d| quad(if dimmed { d } else { 1.0 - d })))
        }
        None => dimmed.then(|| quad(1.0)),
    }
}
