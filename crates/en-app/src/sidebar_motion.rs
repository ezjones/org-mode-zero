//! Plan 8, Task 8: paint-only motion for a sidebar drag and for showing or hiding the sidebar.
use crate::motion::fx::{self, spring_config};
use crate::motion::tokens::{DRAG_REST_PX, EASE_OUT, FAST, GLIDE, MID, REDUCED_FADE};
use crate::motion::{Level, Motion};
use crate::sidebar::{RowCtx, ROW_H};
use crate::sidebar_drag::Mark;
use crate::theme::Palette;
use crate::workspace::Workspace;
use gpui_kit::*;
use std::time::{Duration, Instant};

/// The drag ghost as drawn now: top-left corners in window px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GhostView {
    pub at: (f32, f32),
    pub target: (f32, f32),
    /// Escaped: it is fading back to where it came from.
    pub returning: bool,
}

/// A sidebar slide in flight, in px of width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlideView {
    pub from: f32,
    pub to: f32,
    pub width: f32,
}

/// The ghost's width.
const GHOST_W: f32 = 220.;

/// The ghost following the pointer. Positions are top-left corners (pointer less `offset`).
struct Follow {
    title: SharedString,
    offset: Point<Pixels>,
    origin: (f32, f32),
    /// The spring as of `since`; it is only ever stepped from there to now.
    x: SpringState,
    y: SpringState,
    target: (f32, f32),
    since: Instant,
    rest_at: Instant,
    /// Holds the running token until the spring is at rest; replacing it retargets, never queues.
    _settle: Option<Task<()>>,
}

impl Follow {
    fn state(&self, now: Instant, level: Level) -> (SpringState, SpringState) {
        let at = |s: SpringState, target: f32| {
            if level != Level::Full || now >= self.rest_at {
                SpringState { position: target, velocity: 0. }
            } else {
                spring_config(GLIDE).step(s, target, now.saturating_duration_since(self.since).as_secs_f32())
            }
        };
        (at(self.x, self.target.0), at(self.y, self.target.1))
    }
}

/// An escaped ghost on its way back.
struct Return {
    title: SharedString,
    from: (f32, f32),
    to: (f32, f32),
    key: usize,
    _end: Task<()>,
}

struct Slide {
    from: f32,
    to: f32,
    since: Instant,
    _end: Task<()>,
}

/// What the workspace keeps for this motion. Nothing here is read by any logic.
#[derive(Default)]
pub(crate) struct SideMotion {
    follow: Option<Follow>,
    returning: Option<Return>,
    mark_in: Option<usize>,
    mark_out: Option<(Mark, usize, Task<()>)>,
    slide: Option<Slide>,
    /// Keys the effects.
    serial: usize,
}

fn corner(at: Point<Pixels>, offset: Point<Pixels>) -> (f32, f32) {
    (f32::from(at.x - offset.x), f32::from(at.y - offset.y))
}

/// Runs `done` on the workspace after `after`, holding `token` until then.
fn later(after: Duration, token: Option<crate::motion::Token>, cx: &mut Context<Workspace>, done: impl FnOnce(&mut Workspace) + 'static) -> Task<()> {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(after).await;
        drop(token);
        this.update(cx, |w, cx| {
            done(w);
            cx.notify();
        })
        .ok();
    })
}

impl Workspace {
    /// A drag starts with the pointer at `at`, `offset` inside the carried row.
    pub fn drag_ghost_begin(&mut self, title: SharedString, at: Point<Pixels>, offset: Point<Pixels>, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let (x, y) = corner(at, offset);
        let still = |position| SpringState { position, velocity: 0. };
        self.side_motion.returning = None;
        self.side_motion.follow =
            Some(Follow { title, offset, origin: (x, y), x: still(x), y: still(y), target: (x, y), since: now, rest_at: now, _settle: None });
        cx.notify();
    }

    /// The pointer moved with a row in hand: the spring is retargeted from where it is.
    pub fn sidebar_drag_pointer(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            return;
        }
        if self.side_motion.follow.is_none() {
            // A drag taken up again after an escape: the ghost starts under the pointer.
            let Some(title) = self.sidebar_drag_row().map(|i| self.sidebar_rows()[i].label.clone()) else { return };
            self.drag_ghost_begin(title.into(), at, Point::default(), cx);
        }
        let level = Motion::level(cx);
        let now = cx.background_executor().now();
        let Some(f) = self.side_motion.follow.as_mut() else { return };
        let target = corner(at, f.offset);
        if target == f.target {
            return;
        }
        let (x, y) = f.state(now, level);
        (f.x, f.y, f.target, f.since, f.rest_at) = (x, y, target, now, now);
        let token = (level == Level::Full).then(|| Motion::try_begin(cx)).flatten();
        f._settle = token.map(|t| {
            let spring = spring_config(GLIDE);
            let time = spring.settle_time(x, target.0, DRAG_REST_PX).max(spring.settle_time(y, target.1, DRAG_REST_PX));
            f.rest_at = now + time;
            later(time, Some(t), cx, |_| {})
        });
        cx.notify();
    }

    pub fn drag_ghost(&self, cx: &App) -> Option<GhostView> {
        if let Some(r) = &self.side_motion.returning {
            return Some(GhostView { at: r.from, target: r.to, returning: true });
        }
        let f = self.side_motion.follow.as_ref().filter(|_| self.drag.is_some())?;
        let (x, y) = f.state(cx.background_executor().now(), Motion::level(cx));
        Some(GhostView { at: (x.position, y.position), target: f.target, returning: false })
    }

    /// Escape: the drag is cancelled at once; the ghost goes back to where it came from and the
    /// mark fades out. True if a drag was in flight.
    pub fn sidebar_drag_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.drag.is_none() {
            return false;
        }
        self.drag_escaped = true;
        let level = Motion::level(cx);
        let mark = self.sidebar_mark();
        let from = self.drag_ghost(cx);
        if let (Some(g), Some(f), true) = (from, self.side_motion.follow.take(), level != Level::Off) {
            self.side_motion.serial += 1;
            let key = self.side_motion.serial;
            let ms = if level == Level::Full { MID } else { REDUCED_FADE };
            let end = later(Duration::from_millis(ms), None, cx, move |w| {
                if w.side_motion.returning.as_ref().is_some_and(|r| r.key == key) {
                    w.side_motion.returning = None;
                }
            });
            // Reduced motion fades it where it is.
            let to = if level == Level::Full { f.origin } else { g.at };
            self.side_motion.returning = Some(Return { title: f.title, from: g.at, to, key, _end: end });
        }
        self.sidebar_drag_cancel(cx);
        self.drag_mark_changed(mark, cx);
        true
    }

    /// The drag is over: no ghost follows and no mark is fading in.
    pub(crate) fn drag_motion_end(&mut self) {
        self.side_motion.follow = None;
        self.side_motion.mark_in = None;
    }

    /// A release: nothing of the drag is drawn any more.
    pub(crate) fn drag_motion_clear(&mut self) {
        self.drag_motion_end();
        self.side_motion.returning = None;
        self.side_motion.mark_out = None;
    }

    /// The drop mark was `old` and is now `sidebar_mark()`.
    pub(crate) fn drag_mark_changed(&mut self, old: Mark, cx: &mut Context<Self>) {
        let new = self.sidebar_mark();
        let level = Motion::level(cx);
        if new == old || level == Level::Off {
            return;
        }
        self.side_motion.serial += 1;
        let key = self.side_motion.serial;
        self.side_motion.mark_in = (new != Mark::None).then_some(key);
        if old != Mark::None {
            let ms = if level == Level::Full { FAST } else { REDUCED_FADE };
            let end = later(Duration::from_millis(ms), None, cx, move |w| {
                if w.side_motion.mark_out.as_ref().is_some_and(|m| m.1 == key) {
                    w.side_motion.mark_out = None;
                }
            });
            self.side_motion.mark_out = Some((old, key, end));
        }
    }

    /// The mark fading in (its key) and the mark fading out.
    pub fn drag_mark_fades(&self) -> (Option<usize>, Option<Mark>) {
        (self.side_motion.mark_in, self.side_motion.mark_out.as_ref().map(|m| m.0.clone()))
    }

    pub(crate) fn drag_mark_fading(&self) -> Option<(Mark, usize)> {
        self.side_motion.mark_out.as_ref().map(|m| (m.0.clone(), m.1))
    }

    pub(crate) fn drag_ghost_el(&self, p: Palette, window: &mut Window, cx: &App) -> Option<AnyElement> {
        if let Some(r) = &self.side_motion.returning {
            let (title, from, to) = (r.title.clone(), r.from, r.to);
            return Some(fx::ink_in(("drag-return", r.key), cx, move |d| {
                let at = (from.0 + (to.0 - from.0) * d, from.1 + (to.1 - from.1) * d);
                ghost_el(title, at, 0.92 * (1. - d), p).into_any_element()
            }));
        }
        let g = self.drag_ghost(cx)?;
        let f = self.side_motion.follow.as_ref()?;
        if Motion::level(cx) == Level::Full && cx.background_executor().now() < f.rest_at {
            window.request_animation_frame();
        }
        Some(ghost_el(f.title.clone(), g.at, 0.92, p).into_any_element())
    }

    /// The sidebar's drawn width now.
    pub(crate) fn sidebar_width_now(&self, cx: &App) -> f32 {
        match self.sidebar_slide(cx) {
            Some(s) => s.width,
            None if self.sidebar_visible() => self.side_width(),
            None => 0.,
        }
    }

    /// Ends a show or hide slide at once.
    pub(crate) fn drop_sidebar_slide(&mut self) {
        self.side_motion.slide = None;
    }

    /// The sidebar was just shown or hidden: ease from the width `from`. Full motion only.
    pub(crate) fn slide_sidebar(&mut self, from: f32, cx: &mut Context<Self>) {
        self.side_motion.slide = None;
        if Motion::level(cx) != Level::Full || self.zen() {
            return;
        }
        let Some(token) = Motion::try_begin(cx) else { return };
        let to = if self.sidebar_visible() { self.side_width() } else { 0. };
        let end = later(Duration::from_millis(MID), Some(token), cx, |w| w.side_motion.slide = None);
        self.side_motion.slide = Some(Slide { from, to, since: cx.background_executor().now(), _end: end });
    }

    pub fn sidebar_slide(&self, cx: &App) -> Option<SlideView> {
        let s = self.side_motion.slide.as_ref().filter(|_| Motion::level(cx) == Level::Full)?;
        let t = cx.background_executor().now().saturating_duration_since(s.since).as_secs_f32() / Duration::from_millis(MID).as_secs_f32();
        Some(SlideView { from: s.from, to: s.to, width: s.from + (s.to - s.from) * EASE_OUT.eval(t.min(1.)) })
    }
}

/// The label that follows the pointer while a row is carried.
fn ghost_el(title: SharedString, at: (f32, f32), alpha: f32, p: Palette) -> Div {
    div()
        .absolute()
        .left(px(at.0))
        .top(px(at.1))
        .max_w(px(GHOST_W))
        .min_h(px(ROW_H))
        .px_2()
        .py_1()
        .bg(p.bg)
        .border_1()
        .border_color(p.accent)
        .rounded(px(3.))
        .opacity(alpha.clamp(0., 1.))
        .font_family(p.ui_font)
        .text_size(px(12.))
        .text_color(p.fg)
        .truncate()
        .child(title)
}

/// A row's drop wash and insertion line, the live one fading in and the left one fading out.
pub(crate) fn mark_els(c: &RowCtx, accent: Hsla, cx: &App) -> Vec<AnyElement> {
    let draw = move |into: bool, line: Option<(bool, usize)>, alpha: f32| {
        let wash = into.then(|| div().absolute().top_0().left_0().size_full().bg(accent.opacity(0.18 * alpha)));
        let bar = line.map(|(top, depth)| {
            let bar = div().absolute().left(px(crate::sidebar::row_indent(depth))).right_0().h(px(2.)).bg(accent.opacity(alpha));
            if top { bar.top_0() } else { bar.bottom_0() }
        });
        div().absolute().top_0().left_0().size_full().children(wash).children(bar).into_any_element()
    };
    let mut out = Vec::new();
    if let Some((into, line, key)) = c.mark_out {
        out.push(fx::ink_out(("drag-mark-out", key), cx, move |d| draw(into, line, 1. - d)));
    }
    let (into, line) = (c.into, c.line);
    if into || line.is_some() {
        out.push(match c.mark_in.filter(|_| Motion::level(cx) != Level::Off) {
            Some(key) => fx::ink_out(("drag-mark-in", key), cx, move |d| draw(into, line, d)),
            None => draw(into, line, 1.),
        });
    }
    out
}

/// The sidebar inside its sliding clip; at rest, the sidebar itself.
pub(crate) fn slid(side: Div, slide: Option<SlideView>, shown: bool, window: &mut Window) -> AnyElement {
    let Some(s) = slide else { return side.into_any_element() };
    window.request_animation_frame();
    div()
        .debug_selector(move || if shown { "sidebar-opening".to_string() } else { "sidebar-closing".to_string() })
        .w(px(s.width))
        .h_full()
        .flex_none()
        .overflow_hidden()
        .child(side)
        .into_any_element()
}
