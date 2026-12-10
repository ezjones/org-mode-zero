//! Plan 8, Task 8 (part C): paint-only motion for the tab strip: a new tab's label widening, the
//! ghost of a closed one, the one active underline and the dirty dot. The workspace and the strip's
//! renderer share the state; nothing here is read by any logic.
use crate::item_style::ItemStyle;
use crate::motion::fx::spring_config;
use crate::motion::tokens::{DRAG_REST_PX, EASE_OUT, FAST, GLIDE, MID, REDUCED_FADE};
use crate::motion::{Level, Motion, Token};
use crate::workspace::Workspace;
use gpui_kit::component::dock::PanelId;
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A tab effect in flight, by the tab's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabFx {
    /// A new tab's label widening.
    Open(String),
    /// The painted ghost of a tab already gone from the model.
    Close(String),
    /// The active underline of one tab group gliding to this tab.
    Underline(String),
    /// The dirty dot fading in (`true`) or out.
    Dot(String, bool),
}

/// One timed effect: where it is in its time.
struct Timed {
    serial: u64,
    since: Instant,
    ms: u64,
    /// Reduced motion fades linearly.
    linear: bool,
    _end: Task<()>,
}

impl Timed {
    fn progress(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.since).as_secs_f32() / Duration::from_millis(self.ms).as_secs_f32();
        let t = t.min(1.0);
        if self.linear {
            t
        } else {
            EASE_OUT.eval(t)
        }
    }
}

/// A closed tab still painted: it was number `pos` of group `node`.
struct Ghost {
    node: u64,
    pos: usize,
    label: SharedString,
    style: Option<ItemStyle>,
    time: Timed,
}

struct Dot {
    id: PanelId,
    name: String,
    dirty: bool,
    time: Option<Timed>,
}

/// The one underline of a tab group, in the strip's content coordinates (px).
struct Line {
    node: u64,
    active: PanelId,
    name: String,
    x: SpringState,
    w: SpringState,
    target: (f32, f32),
    since: Instant,
    rest_at: Instant,
    /// Holds the running token until the spring is at rest; replacing it retargets, never queues.
    settle: Option<(u64, Task<()>)>,
}

impl Line {
    fn state(&self, now: Instant) -> (SpringState, SpringState) {
        let at = |s: SpringState, target: f32| {
            if self.settle.is_none() || now >= self.rest_at {
                SpringState { position: target, velocity: 0. }
            } else {
                spring_config(GLIDE).step(s, target, now.saturating_duration_since(self.since).as_secs_f32())
            }
        };
        (at(self.x, self.target.0), at(self.w, self.target.1))
    }
}

#[derive(Default)]
struct State {
    opens: Vec<(PanelId, String, Timed)>,
    ghosts: Vec<Ghost>,
    dots: Vec<Dot>,
    lines: Vec<Line>,
    /// Tabs just opened and not yet underlined: the line goes straight under them.
    fresh: Vec<PanelId>,
    serial: u64,
}

/// A ghost to paint: where it goes among the live tabs and how far it has left.
pub(crate) struct Leaving {
    pub pos: usize,
    pub label: SharedString,
    pub style: Option<ItemStyle>,
    /// 0 just closed .. 1 gone.
    pub gone: f32,
    /// False in reduced motion: it only fades.
    pub shrink: bool,
}

#[derive(Clone, Default)]
pub(crate) struct TabMotion(Rc<RefCell<State>>);

/// Runs `done` on the state after `after`, holding `token` until then, and redraws.
fn later(state: &TabMotion, after: Duration, token: Token, cx: &mut App, done: impl FnOnce(&mut State) + 'static) -> Task<()> {
    let state = Rc::downgrade(&state.0);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(after).await;
        drop(token);
        let Some(state) = state.upgrade() else { return };
        done(&mut state.borrow_mut());
        cx.update(|cx| cx.refresh_windows());
    })
}

impl TabMotion {
    fn serial(&self) -> u64 {
        let mut s = self.0.borrow_mut();
        s.serial += 1;
        s.serial
    }

    /// A timed effect of `ms` (an 80 ms fade when reduced); `None` when off or at the cap.
    fn timed(&self, ms: u64, cx: &mut App, done: fn(&mut State, u64)) -> Option<Timed> {
        let (ms, linear) = match Motion::level(cx) {
            Level::Off => return None,
            Level::Reduced => (REDUCED_FADE, true),
            Level::Full => (ms, false),
        };
        let token = Motion::try_begin(cx)?;
        let serial = self.serial();
        let end = later(self, Duration::from_millis(ms), token, cx, move |s| done(s, serial));
        Some(Timed { serial, since: cx.background_executor().now(), ms, linear, _end: end })
    }

    /// A tab joined the dock.
    pub(crate) fn opened(&self, id: PanelId, name: String, cx: &mut App) {
        self.0.borrow_mut().fresh.push(id);
        let done: fn(&mut State, u64) = |s, n| s.opens.retain(|o| o.2.serial != n);
        if let Some(time) = self.timed(MID, cx, done) {
            self.0.borrow_mut().opens.push((id, name, time));
        }
    }

    /// Tab number `pos` of group `node` is leaving the dock.
    pub(crate) fn closed(&self, id: PanelId, node: u64, pos: usize, label: SharedString, style: Option<ItemStyle>, cx: &mut App) {
        {
            let mut s = self.0.borrow_mut();
            s.opens.retain(|o| o.0 != id);
            s.dots.retain(|d| d.id != id);
            s.fresh.retain(|f| *f != id);
        }
        let done: fn(&mut State, u64) = |s, n| s.ghosts.retain(|g| g.time.serial != n);
        if let Some(time) = self.timed(MID, cx, done) {
            self.0.borrow_mut().ghosts.push(Ghost { node, pos, label, style, time });
        }
    }

    /// How far a new tab's label has widened (0..1) and its alpha; `None` once it is done.
    pub(crate) fn opening(&self, id: PanelId, cx: &App) -> Option<(Option<f32>, f32)> {
        let s = self.0.borrow();
        let d = s.opens.iter().find(|o| o.0 == id)?.2.progress(cx.background_executor().now());
        Some(((Motion::level(cx) == Level::Full).then_some(d), d))
    }

    /// Group `node`'s ghosts, newest first: inserted in that order they sit where their tabs were.
    pub(crate) fn leaving(&self, node: u64, cx: &App) -> Vec<Leaving> {
        let now = cx.background_executor().now();
        let shrink = Motion::level(cx) == Level::Full;
        let s = self.0.borrow();
        s.ghosts
            .iter()
            .rev()
            .filter(|g| g.node == node)
            .map(|g| Leaving { pos: g.pos, label: g.label.clone(), style: g.style.clone(), gone: g.time.progress(now), shrink })
            .collect()
    }

    /// The tab `id` holds an editor: start watching its dirty state (no fade for what it is now).
    pub(crate) fn watch_dot(&self, id: PanelId, dirty: bool) {
        self.0.borrow_mut().dots.push(Dot { id, name: String::new(), dirty, time: None });
    }

    /// Whether the watched tab `id` is no longer as `dirty` says (cheap: asked on every editor notify).
    pub(crate) fn dot_flipped(&self, id: PanelId, dirty: bool) -> bool {
        self.0.borrow().dots.iter().any(|d| d.id == id && d.dirty != dirty)
    }

    /// The editor of tab `id` changed: a dot that appears or goes fades (`FAST`). A tab already
    /// closed is not watched any more.
    pub(crate) fn dot_changed(&self, id: PanelId, name: &str, dirty: bool, cx: &mut App) {
        if !self.dot_flipped(id, dirty) {
            return;
        }
        let done: fn(&mut State, u64) = |s, n| {
            for d in &mut s.dots {
                if d.time.as_ref().is_some_and(|t| t.serial == n) {
                    d.time = None;
                }
            }
        };
        let time = self.timed(FAST, cx, done);
        if let Some(d) = self.0.borrow_mut().dots.iter_mut().find(|d| d.id == id) {
            (d.name, d.dirty, d.time) = (name.to_string(), dirty, time);
        }
    }

    /// The dot's alpha as drawn now (0 = no dot).
    pub(crate) fn dot_alpha(&self, id: PanelId, dirty: bool, cx: &App) -> f32 {
        let s = self.0.borrow();
        let t = s.dots.iter().find(|d| d.id == id).and_then(|d| d.time.as_ref()).map(|t| t.progress(cx.background_executor().now()));
        match (dirty, t) {
            (true, t) => t.unwrap_or(1.),
            (false, t) => t.map_or(0., |t| 1. - t),
        }
    }

    /// Group `node`'s active tab sits at `target` (x, width): where its one underline is drawn now,
    /// and whether it is still gliding. A switch retargets the spring from where it is; a tab just
    /// opened, or the same tab moving (a resize, a label widening), is followed.
    pub(crate) fn underline(&self, node: u64, active: PanelId, name: &str, target: (f32, f32), cx: &mut App) -> ((f32, f32), bool) {
        let now = cx.background_executor().now();
        let still = |position| SpringState { position, velocity: 0. };
        let new_tab = {
            let mut s = self.0.borrow_mut();
            let before = s.fresh.len();
            s.fresh.retain(|f| *f != active);
            s.fresh.len() != before
        };
        let known = self.0.borrow().lines.iter().any(|l| l.node == node);
        if !known {
            let (x, w) = (still(target.0), still(target.1));
            let line = Line { node, active, name: name.to_string(), x, w, target, since: now, rest_at: now, settle: None };
            self.0.borrow_mut().lines.push(line);
            return (target, false);
        }
        let full = Motion::level(cx) == Level::Full;
        // `Some` when the spring has to be (re)started from the given state.
        let restart = {
            let mut s = self.0.borrow_mut();
            let Some(l) = s.lines.iter_mut().find(|l| l.node == node) else { return (target, false) };
            let switched = l.active != active;
            let moved = l.target != target;
            let gliding = l.settle.is_some() && now < l.rest_at;
            if !full {
                l.settle = None;
            }
            let from = l.state(now);
            if switched {
                (l.active, l.name) = (active, name.to_string());
            }
            if switched || moved {
                if full && !new_tab && (switched || gliding) {
                    Some(from)
                } else {
                    (l.x, l.w, l.target, l.settle) = (still(target.0), still(target.1), target, None);
                    None
                }
            } else {
                None
            }
        };
        if let Some((x, w)) = restart {
            // The old effect goes first, so a retarget never holds two tokens.
            if let Some(l) = self.0.borrow_mut().lines.iter_mut().find(|l| l.node == node) {
                l.settle = None;
            }
            let spring = spring_config(GLIDE);
            let time = spring.settle_time(x, target.0, DRAG_REST_PX).max(spring.settle_time(w, target.1, DRAG_REST_PX));
            let settle = Motion::try_begin(cx).map(|token| {
                let serial = self.serial();
                let end = later(self, time, token, cx, move |s| {
                    for l in &mut s.lines {
                        if l.settle.as_ref().is_some_and(|t| t.0 == serial) {
                            l.settle = None;
                        }
                    }
                });
                (serial, end)
            });
            if let Some(l) = self.0.borrow_mut().lines.iter_mut().find(|l| l.node == node) {
                (l.x, l.w, l.target, l.since, l.rest_at, l.settle) = (x, w, target, now, now + time, settle);
            }
        }
        let s = self.0.borrow();
        let Some(l) = s.lines.iter().find(|l| l.node == node) else { return (target, false) };
        let (x, w) = l.state(now);
        ((x.position, w.position), l.settle.is_some() && now < l.rest_at)
    }

    fn effects(&self) -> Vec<TabFx> {
        let s = self.0.borrow();
        let opens = s.opens.iter().map(|o| TabFx::Open(o.1.clone()));
        let closes = s.ghosts.iter().map(|g| TabFx::Close(g.label.trim_end_matches(DIRTY).to_string()));
        let lines = s.lines.iter().filter(|l| l.settle.is_some()).map(|l| TabFx::Underline(l.name.clone()));
        let dots = s.dots.iter().filter(|d| d.time.is_some()).map(|d| TabFx::Dot(d.name.clone(), d.dirty));
        opens.chain(closes).chain(lines).chain(dots).collect()
    }
}

/// What a dirty file's title ends in (`TabContent::title`).
pub(crate) const DIRTY: &str = " \u{2022}";

impl Workspace {
    pub fn tab_effects(&self) -> Vec<TabFx> {
        self.tab_motion.effects()
    }
}
