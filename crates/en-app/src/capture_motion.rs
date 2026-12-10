//! Motion for the capture panel (plan 8, Task 7): it springs in over a fading scrim, fades out
//! when aborted, and on filing is tossed to its row in the sidebar (`TOSS`), which lights up, throws a few
//! sparks (`LAND`) and carries a count badge. Paint only: capture's own state has already changed when the event arrives, and nothing
//! here feeds back into it.
use crate::capture::PanelView;
use crate::motion::tokens::{BADGE_IDLE, FAST, LAND, REDUCED_FADE, SCRIM_ALPHA, TOSS};
use crate::motion::{fx, Level, Motion};
use crate::sidebar::ROW_H;
use crate::sidebar_rows::{self, fly_target, FlyTarget};
use crate::theme::Palette;
use crate::workspace::Workspace;
use en_editor::MotionEvent;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// A badge's height and its distance from the row's right end (clear of the narrow icon).
const BADGE_H: f32 = 14.;
const BADGE_RIGHT: f32 = 28.;

/// Where an element was last drawn, in window coordinates.
type Drawn = Rc<Cell<Option<Bounds<Pixels>>>>;

/// The filed panel's quad while it is on screen.
struct Flight {
    gen_: usize,
    target: FlyTarget,
    from: Bounds<Pixels>,
    /// `None`: it fades where it is.
    to: Option<Bounds<Pixels>>,
    chip: SharedString,
}

/// An invisible child that records its parent's bounds into `into`.
fn record(into: Drawn) -> impl IntoElement {
    canvas(move |b, _, _| into.set(Some(b)), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

#[derive(Default)]
pub(crate) struct CaptureMotion {
    /// Counts openings; it keys the effects, so each opening starts its own.
    serial: usize,
    keys: Vec<String>,
    /// The open panel as last drawn, from `CaptureOpened` until it closes.
    shown: Option<PanelView>,
    /// An aborted panel still being painted.
    closing: Option<PanelView>,
    closing_gen: usize,
    /// Holds the running token of the rise until the spring is at rest; dropping it ends both.
    rise: Option<Task<()>>,
    /// The panel as last painted: the fly starts here.
    panel: Drawn,
    sidebar: Drawn,
    /// The sidebar rows painted on the last frame, by row key.
    rows: Rc<RefCell<BTreeMap<String, Bounds<Pixels>>>>,
    flight: Option<Flight>,
    /// Counts flights, pulses and badge pops, so a newer one replaces an older one.
    gen_: usize,
    /// Live pulses by row key.
    pulses: BTreeMap<String, usize>,
    /// Shown badges by row key: the file counted (relative to the root) and the pop's generation.
    badges: BTreeMap<String, (PathBuf, usize)>,
    badges_leaving: bool,
    /// The idle timer; replacing it cancels the older one.
    badge_idle: Option<Task<()>>,
}

impl CaptureMotion {
    fn note(&mut self, effect: &str) {
        self.keys.push(format!("capture-{effect}:{}", self.serial));
    }
}

impl Workspace {
    /// Keys of the capture effects started this session, in order.
    pub fn capture_motion_keys(&self) -> Vec<String> {
        self.capture_motion.keys.clone()
    }

    /// Where the filed panel is flying (or fading), while it does.
    pub fn capture_flight(&self) -> Option<FlyTarget> {
        self.capture_motion.flight.as_ref().map(|f| f.target)
    }

    /// The sidebar row keys with a live pulse.
    pub fn capture_pulses(&self) -> Vec<String> {
        self.capture_motion.pulses.keys().cloned().collect()
    }

    /// The count badges shown: sidebar row key and number.
    pub fn capture_badges(&self) -> Vec<(String, usize)> {
        self.capture_motion.badges.iter().map(|(k, (rel, _))| (k.clone(), self.capture_filed_count(rel))).collect()
    }

    /// Whether an aborted panel is still on screen, fading.
    pub fn capture_closing(&self) -> bool {
        self.capture_motion.closing.is_some()
    }

    pub(crate) fn capture_motion_event(&mut self, ev: &MotionEvent, cx: &mut Context<Self>) {
        match ev {
            MotionEvent::CaptureOpened => self.capture_motion_opened(cx),
            MotionEvent::CaptureAborted => self.capture_motion_aborted(cx),
            MotionEvent::CaptureFiled { file, heading_offset } => self.capture_motion_filed(file, *heading_offset, cx),
            _ => {}
        }
    }

    fn capture_motion_opened(&mut self, cx: &mut Context<Self>) {
        let view = self.capture_view(cx.weak_entity());
        let m = &mut self.capture_motion;
        m.closing = None;
        m.rise = None;
        m.shown = None;
        m.panel.set(None);
        let level = Motion::level(cx);
        if level == Level::Off {
            return;
        }
        m.serial += 1;
        m.shown = view;
        if level == Level::Full {
            if let Some(token) = Motion::try_begin(cx) {
                m.note("rise");
                m.rise = Some(cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(fx::rise_time()).await;
                    drop(token);
                }));
            }
        }
        m.note("fade");
        m.note("scrim");
        cx.notify();
    }

    /// A quit in a prompt has no panel, so nothing is kept and nothing fades.
    fn capture_motion_aborted(&mut self, cx: &mut Context<Self>) {
        self.capture_motion.rise = None;
        let Some(view) = self.capture_motion.shown.take() else { return };
        let ms = match Motion::level(cx) {
            Level::Off => return,
            Level::Reduced => REDUCED_FADE,
            Level::Full => FAST,
        };
        let m = &mut self.capture_motion;
        m.note("out");
        m.closing = Some(view);
        m.closing_gen += 1;
        let gen_ = m.closing_gen;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            this.update(cx, |w, cx| {
                if w.capture_motion.closing_gen == gen_ && w.capture_motion.closing.take().is_some() {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The panel has already left the layout; what flies is a quad where it was. The row is looked up
    /// among those painted last frame, so a missing one only ever degrades the effect.
    fn capture_motion_filed(&mut self, file: &Path, heading_offset: Option<usize>, cx: &mut Context<Self>) {
        self.capture_motion.rise = None;
        self.capture_motion.closing = None;
        let from = self.capture_motion.shown.take().and_then(|_| self.capture_motion.panel.get());
        let level = Motion::level(cx);
        // The row keys, when the sidebar holds the file: inside the root and let through the filter.
        let held = file.strip_prefix(&self.root).ok().and_then(|rel| {
            let file_key = sidebar_rows::file_key(rel);
            let filtered = self.filter(cx).is_active() && !self.sidebar_rows().iter().any(|r| r.key == file_key);
            (!filtered).then(|| (rel.to_path_buf(), file_key, heading_offset.map(|o| sidebar_rows::heading_key(rel, o))))
        });
        let shown = !self.zen() && self.sidebar_visible();
        let m = &mut self.capture_motion;
        let rows = m.rows.borrow();
        let file_at = held.as_ref().and_then(|(_, f, _)| rows.get(f).copied());
        let head_at = held.as_ref().and_then(|(_, _, h)| rows.get(h.as_ref()?).copied());
        drop(rows);
        let target = fly_target(held.is_some(), shown, file_at.is_some(), head_at.is_some());
        let landing = held.map(|(rel, file_key, head_key)| {
            let key = match target {
                FlyTarget::Heading => head_key.unwrap_or(file_key),
                _ => file_key,
            };
            (key, rel)
        });
        let mut delay = None;
        if let (Some(from), true) = (from, level != Level::Off) {
            let to = match target {
                _ if level != Level::Full => None,
                FlyTarget::Heading => head_at,
                FlyTarget::File => file_at,
                // A row-high sliver on the sidebar's edge, level with the panel where it can be.
                FlyTarget::Edge => m.sidebar.get().map(|s| {
                    let y = from.origin.y.max(s.origin.y).min(s.origin.y + s.size.height - px(ROW_H));
                    Bounds::new(point(s.origin.x + s.size.width - px(2.), y), size(px(2.), px(ROW_H)))
                }),
                FlyTarget::Fade => None,
            };
            let ms = match (to, level) {
                (Some(_), _) => TOSS,
                (None, Level::Reduced) => REDUCED_FADE,
                (None, _) => FAST,
            };
            m.note(if to.is_some() { "fly" } else { "fade-out" });
            m.gen_ += 1;
            let gen_ = m.gen_;
            let chip = format!("\u{2192} {}", file.file_name().unwrap_or_default().to_string_lossy()).into();
            m.flight = Some(Flight { gen_, target, from, to, chip });
            delay = to.is_some().then_some(ms);
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(ms)).await;
                this.update(cx, |w, cx| {
                    if w.capture_motion.flight.as_ref().is_some_and(|f| f.gen_ == gen_) {
                        w.capture_motion.flight = None;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        if let Some((key, rel)) = landing {
            self.capture_badge_idle(cx);
            match delay {
                Some(ms) => cx
                    .spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(ms)).await;
                        this.update(cx, |w, cx| w.capture_land(key, rel, cx)).ok();
                    })
                    .detach(),
                None => self.capture_land(key, rel, cx),
            }
        }
        cx.notify();
    }

    /// The target row pulses and its badge pops in; at `Off` the badge is simply there.
    fn capture_land(&mut self, key: String, rel: PathBuf, cx: &mut Context<Self>) {
        let level = Motion::level(cx);
        let m = &mut self.capture_motion;
        m.gen_ += 1;
        let gen_ = m.gen_;
        m.badges.retain(|_, (r, _)| *r != rel);
        m.badges.insert(key.clone(), (rel, gen_));
        if level != Level::Off {
            m.keys.push(format!("capture-pulse:{key}"));
            m.keys.push(format!("capture-badge:{key}"));
            m.pulses.insert(key.clone(), gen_);
            let ms = if level == Level::Full { LAND } else { REDUCED_FADE };
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(ms)).await;
                this.update(cx, |w, cx| {
                    if w.capture_motion.pulses.get(&key) == Some(&gen_) {
                        w.capture_motion.pulses.remove(&key);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// (Re)starts the one-shot wait after which the badges fade out.
    fn capture_badge_idle(&mut self, cx: &mut Context<Self>) {
        self.capture_motion.badges_leaving = false;
        self.capture_motion.badge_idle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(BADGE_IDLE)).await;
            let Ok(ms) = this.update(cx, |w, cx| {
                let m = &mut w.capture_motion;
                let ms = match Motion::level(cx) {
                    Level::Off => return None,
                    Level::Reduced => REDUCED_FADE,
                    Level::Full => FAST,
                };
                m.keys.extend(m.badges.keys().map(|k| format!("capture-badge-out:{k}")));
                m.badges_leaving = true;
                cx.notify();
                Some(ms)
            }) else {
                return;
            };
            if let Some(ms) = ms {
                cx.background_executor().timer(Duration::from_millis(ms)).await;
            }
            this.update(cx, |w, cx| {
                w.capture_motion.badges.clear();
                w.capture_motion.badges_leaving = false;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Forgets where the sidebar and its rows were: this frame's painting records them again.
    pub(crate) fn capture_forget_drawn(&mut self) {
        self.capture_motion.rows.borrow_mut().clear();
        self.capture_motion.sidebar.set(None);
    }

    pub(crate) fn capture_sidebar_probe(&self) -> impl IntoElement + use<> {
        record(self.capture_motion.sidebar.clone())
    }

    /// A sidebar row as drawn: its bounds are recorded, and it wears its pulse and badge.
    pub(crate) fn capture_row(&self, key: &str, row: AnyElement, p: Palette, cx: &App) -> AnyElement {
        let m = &self.capture_motion;
        let row = match m.pulses.get(key) {
            // The sparks leave from where the badge sits.
            Some(gen_) => {
                let at = self.sidebar_w() - BADGE_RIGHT - BADGE_H / 2.;
                fx::land(row, SharedString::from(format!("capture-pulse-fx:{key}:{gen_}")), p.accent, at, ROW_H, cx)
            }
            None => row,
        };
        let badge = m.badges.get(key).map(|(rel, gen_)| {
            let n = self.capture_filed_count(rel);
            let selector = format!("capture-badge-{n}");
            let draw = move |k: f32| {
                div()
                    .debug_selector(move || selector.clone())
                    .h(px(BADGE_H * k))
                    .min_w(px(BADGE_H * k))
                    .px(px(3. * k))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(p.accent)
                    .text_color(p.bg)
                    .text_size(px(9. * k))
                    .child(n.to_string())
            };
            let badge = if m.badges_leaving {
                fx::ink_out(SharedString::from(format!("capture-badge-out:{key}:{gen_}")), cx, move |d| {
                    draw(1.0).opacity(1.0 - d).into_any_element()
                })
            } else {
                fx::badge_pop(SharedString::from(format!("capture-badge-fx:{key}:{gen_}")), cx, draw)
            };
            div().absolute().right(px(BADGE_RIGHT)).top(px((ROW_H - BADGE_H) / 2.)).child(badge)
        });
        let (rows, key) = (m.rows.clone(), key.to_string());
        let probe = canvas(
            move |b, window, _| {
                // The list also lays out rows beyond its edges; those are not drawn.
                if window.content_mask().bounds.intersects(&b) {
                    rows.borrow_mut().insert(key.clone(), b);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        div().relative().w_full().flex_none().child(row).child(probe).children(badge).into_any_element()
    }

    /// The overlay quad of a filed panel.
    pub(crate) fn capture_flight_el(&self, p: Palette, cx: &App) -> Option<AnyElement> {
        let f = self.capture_motion.flight.as_ref()?;
        let look = fx::Ghost { bg: en_editor::blend_hsla(p.accent, p.bg_alt, 0.14), border: p.accent, chip: f.chip.clone(), chip_fg: p.fg };
        let key = ("capture-flight", f.gen_);
        let from = f.from;
        let quad = match f.to {
            Some(to) => fx::toss_ghost(from, to, look, key, cx),
            None => fx::ink_out(key, cx, move |d| fx::ghost(from, look, 1.0 - d)),
        };
        Some(deferred(quad).into_any_element())
    }

    /// The panel under the tab: the live one rising and fading in, or an aborted one fading out.
    pub(crate) fn capture_panel(&mut self, p: Palette, cx: &Context<Self>) -> Option<AnyElement> {
        let serial = self.capture_motion.serial;
        let Some(view) = self.capture_view(cx.weak_entity()) else {
            let closing = self.capture_motion.closing.as_ref()?.element(p, false);
            return Some(fx::ink_out(("capture-out", serial), cx, move |d| {
                div().w_full().flex_none().opacity(1.0 - d).child(closing).into_any_element()
            }));
        };
        let panel = view.element(p, true);
        let at = self.capture_motion.panel.clone();
        // Recorded on a wrapper the rise does not move.
        let placed = move |el: AnyElement| div().relative().w_full().flex_none().child(el).child(record(at)).into_any_element();
        let level = Motion::level(cx);
        if self.capture_motion.shown.is_none() || level == Level::Off {
            return Some(placed(panel.into_any_element()));
        }
        // Kept current, so an abort fades what was last on screen (a refusal included).
        self.capture_motion.shown = Some(view);
        let faded = fx::fade_in(panel, ("capture-fade", serial), cx);
        let wrapper = div().w_full().flex_none().child(faded);
        Some(placed(match level {
            Level::Full => fx::rise(wrapper, ("capture-rise", serial)),
            _ => wrapper.into_any_element(),
        }))
    }

    /// The dim over the tab while the panel is open. No handlers: clicks pass through to the tab.
    pub(crate) fn capture_scrim(&self, cx: &App) -> Option<AnyElement> {
        let serial = self.capture_motion.serial;
        let scrim = |a: f32| div().absolute().top_0().left_0().size_full().bg(hsla(0., 0., 0., SCRIM_ALPHA * a)).into_any_element();
        if self.capture.editor.is_none() {
            self.capture_motion.closing.as_ref()?;
            return Some(fx::ink_out(("capture-scrim-out", serial), cx, move |d| scrim(1.0 - d)));
        }
        if self.capture_motion.shown.is_none() {
            return Some(scrim(1.0));
        }
        Some(fx::ink_in(("capture-scrim", serial), cx, scrim))
    }
}
