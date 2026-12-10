//! The effect functions (plan 8, Task 2): paint-only wrappers around live content.
//!
//! Every effect is an [`Effect`] element: it keeps its start time and a [`Token`] in GPUI's element
//! state, paints the content at the eased value, asks for a frame only while it runs, and drops the
//! token (so `Motion::running` falls) on the first render at or after its end, or when it is no
//! longer rendered. Animated values only paint; no state reads them. The value is computed here
//! rather than through `with_animation` so the 80 ms reduced-motion fades still run while GPUI's
//! own `reduce_motion` (mirrored from the level) freezes its animations.
//!
//! Level rules: `Off` returns the end state at once and counts nothing; `Reduced` keeps only the
//! `REDUCED_FADE` linear fades (no movement, flying, burst or overshoot); past `MAX_EFFECTS`
//! running effects a new one snaps to its end state.
use super::curve::burst_particles;
use super::driver::{Motion, Token};
use super::tokens::*;
use super::Level;
use gpui_kit::component::{IconName, IconNamed};
use gpui_kit::*;
use std::time::Duration;

#[derive(Clone, Copy)]
enum Curve {
    Linear,
    Ease(Bezier),
}

impl Curve {
    fn eval(self, t: f32) -> f32 {
        match self {
            Curve::Linear => t,
            Curve::Ease(b) => b.eval(t),
        }
    }
}

struct EffectState {
    start: std::time::Instant,
    token: Option<Token>,
    snapped: bool,
}

struct Effect {
    id: ElementId,
    dur: Duration,
    delay: Duration,
    curve: Curve,
    build: Option<Box<dyn FnOnce(f32) -> AnyElement>>,
}

impl IntoElement for Effect {
    type Element = Effect;
    fn into_element(self) -> Effect {
        self
    }
}

impl Element for Effect {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        window.with_element_state(global_id.unwrap(), |state: Option<EffectState>, window| {
            let now = cx.background_executor().now();
            let mut st = state.unwrap_or_else(|| match Motion::try_begin(cx) {
                Some(t) => EffectState { start: now, token: Some(t), snapped: false },
                None => EffectState { start: now, token: None, snapped: true },
            });
            let elapsed = now.saturating_duration_since(st.start);
            let done = st.snapped || elapsed >= self.delay + self.dur;
            let delta = if done { 1.0 } else { elapsed.saturating_sub(self.delay).as_secs_f32() / self.dur.as_secs_f32() };
            if done {
                st.token = None; // running falls here
            } else {
                window.request_animation_frame();
            }
            let build = self.build.take().expect("should only be called once");
            let mut el = build(self.curve.eval(delta));
            ((el.request_layout(window, cx), el), st)
        })
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        el: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        el.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        el: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        el.paint(window, cx);
    }
}

fn effect(key: impl Into<ElementId>, ms: u64, curve: Curve, build: impl FnOnce(f32) -> AnyElement + 'static) -> AnyElement {
    effect_after(key, 0, ms, curve, build)
}

fn effect_after(key: impl Into<ElementId>, delay_ms: u64, ms: u64, curve: Curve, build: impl FnOnce(f32) -> AnyElement + 'static) -> AnyElement {
    Effect { id: key.into(), dur: Duration::from_millis(ms), delay: Duration::from_millis(delay_ms), curve, build: Some(Box::new(build)) }
        .into_any_element()
}

fn nothing() -> AnyElement {
    div().into_any_element()
}

fn faded(c: Hsla, f: f32) -> Hsla {
    Hsla { a: c.a * f.clamp(0.0, 1.0), ..c }
}

/// 0 at both ends, 1 in the middle.
fn tent(d: f32) -> f32 {
    1.0 - (2.0 * d - 1.0).abs()
}

/// The delay in ms before row `row` of a cascade starts (see `curve::cascade_delay_ms`).
pub fn cascade_delay(row: usize) -> u64 {
    super::curve::cascade_delay_ms(row)
}

/// Fades in and drops `px` down to place (`MID`, `EASE_OUT`). Reduced: an 80 ms linear fade.
pub fn drop_in(el: impl IntoElement, key: impl Into<ElementId>, px: f32, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    match Motion::level(cx) {
        Level::Off => el,
        Level::Reduced => effect(key, REDUCED_FADE, Curve::Linear, move |d| div().opacity(d).child(el).into_any_element()),
        Level::Full => effect(key, MID, Curve::Ease(EASE_OUT), move |d| {
            div().relative().top(gpui_kit::px(px * (1.0 - d))).opacity(d).child(el).into_any_element()
        }),
    }
}

/// A list row that fades in and rises `px` after `delay_ms` (`MID`, `EASE_OUT`); until then it is
/// painted transparent. Reduced: an 80 ms fade with no delay and no movement.
pub fn rise_in(el: impl IntoElement, key: impl Into<ElementId>, px: f32, delay_ms: u64, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    match Motion::level(cx) {
        Level::Off => el,
        Level::Reduced => effect(key, REDUCED_FADE, Curve::Linear, move |d| div().opacity(d).child(el).into_any_element()),
        Level::Full => effect_after(key, delay_ms, MID, Curve::Ease(EASE_OUT), move |d| {
            div().relative().top(gpui_kit::px(px * (1.0 - d))).opacity(d).child(el).into_any_element()
        }),
    }
}

/// A background wash that rises to `accent` and falls back to nothing (`SLOW`).
pub fn flash(el: impl IntoElement, key: impl Into<ElementId>, accent: Hsla, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    let (ms, curve) = match Motion::level(cx) {
        Level::Off => return el,
        Level::Reduced => (REDUCED_FADE, Curve::Linear),
        Level::Full => (SLOW, Curve::Ease(EASE_OUT)),
    };
    effect(key, ms, curve, move |d| div().bg(faded(accent, tent(d))).child(el).into_any_element())
}

/// A shadow ring that spreads and fades (`PULSE`). Reduced: the fade alone.
pub fn pulse(el: impl IntoElement, key: impl Into<ElementId>, accent: Hsla, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    let (ms, curve, spread) = match Motion::level(cx) {
        Level::Off => return el,
        Level::Reduced => (REDUCED_FADE, Curve::Linear, 0.0),
        Level::Full => (PULSE, Curve::Ease(EASE_OUT), 6.0),
    };
    effect(key, ms, curve, move |d| {
        let ring = BoxShadow {
            color: faded(accent, 1.0 - d),
            offset: point(gpui_kit::px(0.), gpui_kit::px(0.)),
            blur_radius: gpui_kit::px(0.),
            spread_radius: gpui_kit::px(spread * d),
            inset: false,
        };
        div().shadow(vec![ring]).child(el).into_any_element()
    })
}

/// A strike quad sweeping from 0 to `width` over the content (`SLOW`); gone at the end, where the
/// row's own styling shows the result. Reduced and Off: the content alone.
pub fn sweep(el: impl IntoElement, key: impl Into<ElementId>, width: Pixels, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    if Motion::level(cx) != Level::Full {
        return el;
    }
    let w = f32::from(width);
    effect(key, SLOW, Curve::Ease(EASE_OUT), move |d| {
        let strike = div().absolute().left(gpui_kit::px(0.)).top(relative(0.5)).h(gpui_kit::px(1.)).w(gpui_kit::px(w * d)).bg(hsla(0., 0., 0.5, 0.9));
        div().relative().child(el).child(strike).into_any_element()
    })
}

/// What the flying quad looks like: the panel's size comes from its bounds, its border and shadow
/// from here, and a small chip stands in for the text (which is never copied).
#[derive(Debug, Clone, PartialEq)]
pub struct Ghost {
    pub bg: Hsla,
    pub border: Hsla,
    pub chip: SharedString,
    pub chip_fg: Hsla,
}

impl Default for Ghost {
    fn default() -> Self {
        Ghost { bg: hsla(0., 0., 0.5, 0.2), border: hsla(0., 0., 0.5, 1.), chip: SharedString::default(), chip_fg: hsla(0., 0., 0.5, 1.) }
    }
}

/// The quad at `at`, at `alpha`.
pub fn ghost(at: Bounds<Pixels>, look: Ghost, alpha: f32) -> AnyElement {
    div()
        .absolute()
        .left(at.origin.x)
        .top(at.origin.y)
        .w(at.size.width)
        .h(at.size.height)
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .border_1()
        .border_color(look.border)
        .bg(look.bg)
        .shadow_lg()
        .opacity(alpha.clamp(0.0, 1.0))
        .child(div().px_2().text_size(gpui_kit::px(11.)).text_color(look.chip_fg).child(look.chip))
        .into_any_element()
}

/// An overlay quad flying from `from` to `to` (`FLY`, `EASE_IN`). Full motion only.
pub fn fly(from: Bounds<Pixels>, to: Bounds<Pixels>, key: impl Into<ElementId>, cx: &App) -> AnyElement {
    fly_ghost(from, to, Ghost::default(), key, cx)
}

/// [`fly`] with a look: the quad shrinks to `to`'s size while its alpha goes to 0.
pub fn fly_ghost(from: Bounds<Pixels>, to: Bounds<Pixels>, look: Ghost, key: impl Into<ElementId>, cx: &App) -> AnyElement {
    if Motion::level(cx) != Level::Full {
        return nothing();
    }
    effect(key, FLY, Curve::Ease(EASE_IN), move |d| {
        let lerp = |a: Pixels, b: Pixels| gpui_kit::px(f32::from(a) + (f32::from(b) - f32::from(a)) * d);
        let at = Bounds::new(
            point(lerp(from.origin.x, to.origin.x), lerp(from.origin.y, to.origin.y)),
            size(lerp(from.size.width, to.size.width), lerp(from.size.height, to.size.height)),
        );
        ghost(at, look, 1.0 - d)
    })
}

/// A filed capture tossed to `to` (`TOSS`): the quad folds to a pill in the first part of the trip, hops on a low
/// arc and is still solid when it reaches the row, which answers with [`land`]. Full motion only.
pub fn toss_ghost(from: Bounds<Pixels>, to: Bounds<Pixels>, look: Ghost, key: impl Into<ElementId>, cx: &App) -> AnyElement {
    if Motion::level(cx) != Level::Full {
        return nothing();
    }
    effect(key, TOSS, Curve::Ease(EASE_TOSS), move |d| {
        let f = |v: Pixels| f32::from(v);
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        // The pill it becomes: the row's height, no wider than the row.
        let (pill_w, pill_h) = (f(to.size.width).min(132.), f(to.size.height).max(18.));
        let fold = EASE_OUT.eval((d / 0.55).min(1.0));
        let (w, h) = (mix(f(from.size.width), pill_w, fold), mix(f(from.size.height), pill_h, fold));
        let (cx0, cy0) = (f(from.origin.x) + f(from.size.width) / 2., f(from.origin.y) + f(from.size.height) / 2.);
        let (cx1, cy1) = (f(to.origin.x) + f(to.size.width) / 2., f(to.origin.y) + f(to.size.height) / 2.);
        let hop = TOSS_ARC_PX * (std::f32::consts::PI * d).sin();
        let (x, y) = (mix(cx0, cx1, d) - w / 2., mix(cy0, cy1, d) - hop - h / 2.);
        let at = Bounds::new(point(gpui_kit::px(x), gpui_kit::px(y)), size(gpui_kit::px(w), gpui_kit::px(h)));
        let alpha = 1.0 - 0.45 * ((d - 0.8) / 0.2).clamp(0.0, 1.0);
        div()
            .absolute()
            .left(at.origin.x)
            .top(at.origin.y)
            .w(at.size.width)
            .h(at.size.height)
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .rounded(gpui_kit::px(mix(6., h / 2., fold)))
            .border_1()
            .border_color(look.border)
            .bg(look.bg)
            .shadow_md()
            .opacity(alpha)
            .child(div().px_2().whitespace_nowrap().text_size(gpui_kit::px(11.)).text_color(look.chip_fg).child(look.chip.clone()))
            .into_any_element()
    })
}

/// The row a capture lands in (`LAND`): an accent wash and a ring that fade as they spread, and a few sparks thrown
/// from `spark_x` on the row's middle line. Reduced: the wash fades in 80 ms. Off: the row alone.
pub fn land(el: impl IntoElement, key: impl Into<ElementId>, accent: Hsla, spark_x: f32, row_h: f32, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    let (ms, curve, full) = match Motion::level(cx) {
        Level::Off => return el,
        Level::Reduced => (REDUCED_FADE, Curve::Linear, false),
        Level::Full => (LAND, Curve::Ease(EASE_OUT), true),
    };
    let key = key.into();
    let seed = match &key {
        ElementId::Name(n) => n.bytes().fold(17u64, |a, b| a.wrapping_mul(31).wrapping_add(u64::from(b))),
        _ => 17,
    };
    let parts = if full { burst_particles(seed, LAND_SPARKS) } else { Vec::new() };
    effect(key, ms, curve, move |d| {
        let ring = BoxShadow {
            color: faded(accent, 0.9 * (1.0 - d)),
            offset: point(gpui_kit::px(0.), gpui_kit::px(0.)),
            blur_radius: gpui_kit::px(0.),
            spread_radius: gpui_kit::px(if full { 5.0 * d } else { 0.0 }),
            inset: false,
        };
        let wash = div().absolute().top_0().left_0().size_full().rounded_sm().bg(faded(accent, FLASH_ALPHA * (1.0 - d)));
        let sparks = parts.iter().enumerate().map(|(i, p)| {
            // Scaled into the row's neighbourhood; every third one is the ink colour's lighter twin.
            let reach = LAND_SPARK_PX * (0.45 + 0.55 * (p.dist / 60.0).min(1.0));
            let s = 4.0 - 2.0 * d;
            let (x, y) = (spark_x + p.angle.cos() * reach * d, row_h / 2. + p.angle.sin() * reach * d);
            div()
                .absolute()
                .left(gpui_kit::px(x - s / 2.))
                .top(gpui_kit::px(y - s / 2.))
                .size(gpui_kit::px(s))
                .rounded_full()
                .bg(faded(accent, if i % 3 == 0 { 0.55 } else { 1.0 } * (1.0 - d)))
        });
        div().relative().shadow(vec![ring]).child(el).child(wash).children(sparks).into_any_element()
    })
}

/// A badge popping in (`MID`, `EASE_SPRING` on its size, rising `BADGE_RISE_PX`): `build` gets the
/// size factor. Reduced: an 80 ms fade at full size. Off: the end state.
pub fn badge_pop(key: impl Into<ElementId>, cx: &App, build: impl FnOnce(f32) -> Div + 'static) -> AnyElement {
    match Motion::level(cx) {
        Level::Off => build(1.0).into_any_element(),
        Level::Reduced => effect(key, REDUCED_FADE, Curve::Linear, move |d| build(1.0).opacity(d).into_any_element()),
        Level::Full => effect(key, MID, Curve::Ease(EASE_SPRING), move |d| {
            build(0.6 + 0.4 * d).relative().top(gpui_kit::px(BADGE_RISE_PX * (1.0 - d))).opacity(d.clamp(0.0, 1.0)).into_any_element()
        }),
    }
}

/// `BURST_N` small quads flying out from `origin` and fading (`BURST`). Full motion only.
pub fn burst(origin: Point<Pixels>, key: impl Into<ElementId>, cx: &App) -> AnyElement {
    if Motion::level(cx) != Level::Full {
        return nothing();
    }
    let seed = (u64::from(f32::from(origin.x).to_bits()) << 32) | u64::from(f32::from(origin.y).to_bits());
    let parts = burst_particles(seed, BURST_N);
    effect(key, BURST, Curve::Ease(EASE_OUT), move |d| {
        let quads = parts.iter().enumerate().map(|(i, p)| {
            let (x, y) = (f32::from(origin.x) + p.angle.cos() * p.dist * d, f32::from(origin.y) + p.angle.sin() * p.dist * d);
            div()
                .absolute()
                .left(gpui_kit::px(x))
                .top(gpui_kit::px(y))
                .size(gpui_kit::px(5.))
                .bg(hsla(i as f32 / BURST_N as f32, 0.8, 0.6, 1.0 - d))
        });
        div().absolute().children(quads).into_any_element()
    })
}

/// The disclosure chevron at its end state: pointing right, turned a quarter when `open`. The
/// tween between the two is the row's own fold tween (Task 4 feeds it `Svg` rotation); this call
/// never counts as a running effect, at any level.
pub fn chevron(open: bool, _key: impl Into<ElementId>, _cx: &App) -> Svg {
    let angle = if open { std::f32::consts::FRAC_PI_2 } else { 0.0 };
    svg().path(IconName::ChevronRight.path()).with_transformation(Transformation::rotate(radians(angle)))
}

/// The chevron's turn at tween value `value` (0 closed .. 1 open): a pure function, a quarter
/// turn at 1. The sidebar and the editor's gutter chevron both read it.
pub fn chevron_angle(value: f32) -> f32 {
    value.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2
}

/// A fade in of the content (`MID`, `EASE_OUT`). Reduced: an 80 ms linear fade. Off: the content
/// alone.
pub fn fade_in(el: impl IntoElement, key: impl Into<ElementId>, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    match Motion::level(cx) {
        Level::Off => el,
        Level::Reduced => effect(key, REDUCED_FADE, Curve::Linear, move |d| div().opacity(d).child(el).into_any_element()),
        Level::Full => effect(key, MID, Curve::Ease(EASE_OUT), move |d| div().opacity(d).child(el).into_any_element()),
    }
}

/// The way out of [`ink_in`]: `build` gets the progress of leaving (0 to 1, `FAST`, `EASE_OUT`).
/// Reduced: 80 ms linear. Off: nothing is left to draw.
pub fn ink_out(key: impl Into<ElementId>, cx: &App, build: impl FnOnce(f32) -> AnyElement + 'static) -> AnyElement {
    match Motion::level(cx) {
        Level::Off => nothing(),
        Level::Reduced => effect(key, REDUCED_FADE, Curve::Linear, build),
        Level::Full => effect(key, FAST, Curve::Ease(EASE_OUT), build),
    }
}

pub(crate) fn spring_config(s: Spring) -> SpringConfig {
    SpringConfig { stiffness: s.stiffness, damping: s.damping, mass: s.mass }
}

/// `el` springing up (`SHEET`) from `RISE_PX` below its place. The key restarts it. GPUI drives the
/// frames and freezes it under reduced motion; it is not counted, so the caller holds a token for
/// [`rise_time`].
pub fn rise(el: Div, key: impl Into<ElementId>) -> AnyElement {
    let spring = SpringAnimation::new(spring_config(SHEET)).with_epsilon(SHEET_REST_PX).to(0.0).from(RISE_PX);
    el.relative().with_spring(key, spring, |el, y| el.top(gpui_kit::px(y))).into_any_element()
}

/// How long [`rise`] takes to come to rest.
pub fn rise_time() -> Duration {
    spring_config(SHEET).settle_time(SpringState { position: RISE_PX, velocity: 0.0 }, 0.0, SHEET_REST_PX)
}

/// Revealed or concealed inline text easing by colour alpha: `build` gets the progress (0 to 1,
/// `MID`, `EASE_OUT`). Reduced: 80 ms linear. Off: the end state at once.
pub fn ink_in(key: impl Into<ElementId>, cx: &App, build: impl FnOnce(f32) -> AnyElement + 'static) -> AnyElement {
    match Motion::level(cx) {
        Level::Off => build(1.0),
        Level::Reduced => effect(key, REDUCED_FADE, Curve::Linear, build),
        Level::Full => effect(key, MID, Curve::Ease(EASE_OUT), build),
    }
}

/// The chevron turning to its new state (`MID`, `EASE_OUT`) and fading out as it lands: `open` is
/// where it is going. Reduced and Off: nothing (the row's own state is the end state).
pub fn chevron_turn(open: bool, key: impl Into<ElementId>, cx: &App) -> AnyElement {
    if Motion::level(cx) != Level::Full {
        return nothing();
    }
    effect(key, MID, Curve::Ease(EASE_OUT), move |d| {
        let value = if open { d } else { 1.0 - d };
        let icon = svg()
            .path(IconName::ChevronRight.path())
            .size(gpui_kit::px(12.))
            .with_transformation(Transformation::rotate(radians(chevron_angle(value))));
        div().opacity(1.0 - d).child(icon).into_any_element()
    })
}

/// The checkbox ticking (Task 5): a fill crossfade and the check glyph drawing in by scale 0.6 to 1
/// with `EASE_SPRING` when `checked`; unchecking fades both out with no overshoot. `x` is the box's
/// left edge in the row, `line_h` the row's line height. Reduced: the fill's 80 ms fade. Off: `el`.
pub fn tick(el: impl IntoElement, key: impl Into<ElementId>, checked: bool, x: f32, line_h: f32, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    let (ms, curve) = match Motion::level(cx) {
        Level::Off => return el,
        Level::Reduced => (REDUCED_FADE, Curve::Linear),
        Level::Full if checked => (MID, Curve::Ease(EASE_SPRING)),
        Level::Full => (MID, Curve::Ease(EASE_OUT)),
    };
    let full = Motion::level(cx) == Level::Full;
    effect(key, ms, curve, move |d| {
        let fill = if checked { d } else { 1.0 - d }.clamp(0.0, 1.0);
        let side = line_h * 0.8;
        let mut cell = div()
            .absolute()
            .left(gpui_kit::px(x))
            .top(gpui_kit::px(line_h * 0.1))
            .size(gpui_kit::px(side))
            .rounded_sm()
            .flex()
            .items_center()
            .justify_center()
            .bg(hsla(0.35, 0.55, 0.45, 0.35 * fill));
        if full {
            let s = if checked { 0.6 + 0.4 * d } else { 1.0 };
            cell = cell.child(
                svg()
                    .path(IconName::Check.path())
                    .size(gpui_kit::px(side * 0.75))
                    .text_color(hsla(0.35, 0.55, 0.35, fill))
                    .with_transformation(Transformation::scale(size(s, s))),
            );
        }
        div().relative().child(el).child(cell).into_any_element()
    })
}

/// The keycap press of a changed TODO keyword (`PRESS`, `EASE_SPRING`): the chip's box tweens
/// 100% to 92% to 100% about its centre (width and height with centred margins, no div scale) and a
/// ring spreads and fades. Full motion only.
pub fn press(el: impl IntoElement, key: impl Into<ElementId>, x: f32, w: f32, line_h: f32, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    if Motion::level(cx) != Level::Full {
        return el;
    }
    effect(key, PRESS, Curve::Ease(EASE_SPRING), move |d| {
        let k = 1.0 - 0.08 * tent(d.clamp(0.0, 1.0));
        let ring = BoxShadow {
            color: hsla(0., 0., 0.5, 0.5 * (1.0 - d.clamp(0.0, 1.0))),
            offset: point(gpui_kit::px(0.), gpui_kit::px(0.)),
            blur_radius: gpui_kit::px(0.),
            spread_radius: gpui_kit::px(4.0 * d.clamp(0.0, 1.0)),
            inset: false,
        };
        let chip = div()
            .absolute()
            .left(gpui_kit::px(x + w * (1.0 - k) / 2.0))
            .top(gpui_kit::px(line_h * (1.0 - k) / 2.0))
            .w(gpui_kit::px(w * k))
            .h(gpui_kit::px(line_h * k))
            .rounded_sm()
            .shadow(vec![ring]);
        div().relative().child(el).child(chip).into_any_element()
    })
}

/// The keyword's colour crossfade (`MID`): a wash over the keyword that fades away, so the new
/// colour shows through. Reduced: the same wash in 80 ms. Off: `el`.
pub fn crossfade(el: impl IntoElement, key: impl Into<ElementId>, x: f32, w: f32, line_h: f32, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    let (ms, curve) = match Motion::level(cx) {
        Level::Off => return el,
        Level::Reduced => (REDUCED_FADE, Curve::Linear),
        Level::Full => (MID, Curve::Ease(EASE_OUT)),
    };
    effect(key, ms, curve, move |d| {
        let wash = div()
            .absolute()
            .left(gpui_kit::px(x))
            .top(gpui_kit::px(0.))
            .w(gpui_kit::px(w))
            .h(gpui_kit::px(line_h))
            .bg(hsla(0., 0., 0.5, FLASH_ALPHA * (1.0 - d.clamp(0.0, 1.0))));
        div().relative().child(el).child(wash).into_any_element()
    })
}

/// The strike over a heading's text, from `x` for `w` px: sweeping in (`SLOW`) or, with `reverse`,
/// retracting (`FAST`). Gone at the end, where the row's own styling shows the result. Full only.
pub fn strike(el: impl IntoElement, key: impl Into<ElementId>, x: f32, w: f32, reverse: bool, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    if Motion::level(cx) != Level::Full {
        return el;
    }
    let ms = if reverse { FAST } else { SLOW };
    effect(key, ms, Curve::Ease(EASE_OUT), move |d| {
        let frac = if reverse { 1.0 - d } else { d };
        let line = div()
            .absolute()
            .left(gpui_kit::px(x))
            .top(relative(0.5))
            .h(gpui_kit::px(1.))
            .w(gpui_kit::px(w * frac.clamp(0.0, 1.0)))
            .bg(hsla(0., 0., 0.5, 0.9));
        div().relative().child(el).child(line).into_any_element()
    })
}

/// The `CLOSED:` line arriving: a fade in and a short rise (`MID`). Reduced: an 80 ms fade.
pub fn closed_in(el: impl IntoElement, key: impl Into<ElementId>, cx: &App) -> AnyElement {
    rise_in(el, key, ROW_RISE_PX, 0, cx)
}

/// The `CLOSED:` line leaving: a ghost strip under the heading row fading away (`FAST`). Full only.
pub fn closed_out(el: impl IntoElement, key: impl Into<ElementId>, line_h: f32, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    if Motion::level(cx) != Level::Full {
        return el;
    }
    effect(key, FAST, Curve::Ease(EASE_OUT), move |d| {
        let ghost = div()
            .absolute()
            .left(gpui_kit::px(0.))
            .top(gpui_kit::px(line_h))
            .w_full()
            .h(gpui_kit::px(line_h))
            .bg(hsla(0., 0., 0.5, 0.1 * (1.0 - d.clamp(0.0, 1.0))));
        div().relative().child(el).child(ghost).into_any_element()
    })
}

/// The finished-list burst over a row: `burst` from `(x, line_h / 2)`, an absolute overlay that
/// never takes part in the row's layout. Full motion only.
pub fn burst_over(el: impl IntoElement, key: impl Into<ElementId>, x: f32, line_h: f32, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    if Motion::level(cx) != Level::Full {
        return el;
    }
    let b = burst(point(gpui_kit::px(x), gpui_kit::px(line_h / 2.0)), key, cx);
    div().relative().child(el).child(b).into_any_element()
}

/// A moved heading's row (Task 8): it starts `dy` px from its place and eases there (`MID`,
/// `EASE_OUT`) over an `accent` underlay gone in `FAST`. Reduced: the underlay's fade alone.
pub fn moved(el: impl IntoElement, key: impl Into<ElementId>, dy: f32, accent: Hsla, cx: &App) -> AnyElement {
    let el = el.into_any_element();
    match Motion::level(cx) {
        Level::Off => el,
        Level::Reduced => effect(key, REDUCED_FADE, Curve::Linear, move |d| div().bg(faded(accent, FLASH_ALPHA * (1.0 - d))).child(el).into_any_element()),
        Level::Full => effect(key, MID, Curve::Linear, move |t| {
            let under = FLASH_ALPHA * (1.0 - t * MID as f32 / FAST as f32).max(0.0);
            div().relative().top(gpui_kit::px(dy * (1.0 - EASE_OUT.eval(t)))).bg(faded(accent, under)).child(el).into_any_element()
        }),
    }
}

/// `child` laid out and clickable at its full size, painted only down to `frac` of its height.
pub fn clipped(frac: f32, child: AnyElement) -> AnyElement {
    Clip { frac: frac.clamp(0.0, 1.0), child }.into_any_element()
}

struct Clip {
    frac: f32,
    child: AnyElement,
}

impl IntoElement for Clip {
    type Element = Clip;
    fn into_element(self) -> Clip {
        self
    }
}

impl Element for Clip {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        // No mask here: hitboxes keep the full size while the paint is still short.
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let shown = Bounds::new(bounds.origin, size(bounds.size.width, bounds.size.height * self.frac));
        window.with_content_mask(Some(ContentMask { bounds: shown }), |window| self.child.paint(window, cx));
    }
}

struct GaugeState {
    from: f32,
    to: f32,
    start: std::time::Instant,
    delay: Duration,
    token: Option<Token>,
}

struct Gauge {
    id: ElementId,
    target: f32,
    delay: Duration,
    build: Option<Box<dyn FnOnce(f32) -> AnyElement>>,
}

impl IntoElement for Gauge {
    type Element = Gauge;
    fn into_element(self) -> Gauge {
        self
    }
}

impl Element for Gauge {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, global_id: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, AnyElement) {
        let (target, delay) = (self.target, self.delay);
        window.with_element_state(global_id.unwrap(), |state: Option<GaugeState>, window| {
            let now = cx.background_executor().now();
            let dur = Duration::from_millis(FILL);
            let at = |st: &GaugeState| {
                let t = now.saturating_duration_since(st.start).saturating_sub(st.delay).as_secs_f32() / dur.as_secs_f32();
                if st.token.is_none() || t >= 1.0 { st.to } else { st.from + (st.to - st.from) * EASE_OUT.eval(t) }
            };
            // First seen: up from nothing. Past the cap (no token) it is at its value at once.
            let mut st = state.unwrap_or_else(|| GaugeState { from: 0.0, to: target, start: now, delay, token: if target == 0.0 { None } else { Motion::try_begin(cx) } });
            if st.to != target {
                // Retargeted: on from the value reached, never queued.
                st = GaugeState { from: at(&st), to: target, start: now, delay: Duration::ZERO, token: st.token.take().or_else(|| Motion::try_begin(cx)) };
            }
            let value = at(&st);
            if value == st.to {
                st.token = None; // running falls here
            } else {
                window.request_animation_frame();
            }
            let build = self.build.take().expect("should only be called once");
            let mut el = build(value);
            ((el.request_layout(window, cx), el), st)
        })
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, el: &mut AnyElement, window: &mut Window, cx: &mut App) {
        el.prepaint(window, cx);
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, el: &mut AnyElement, _: &mut (), window: &mut Window, cx: &mut App) {
        el.paint(window, cx);
    }
}

/// A number easing to `target` (`FILL`, `EASE_OUT`): up from 0 when the element first appears (after `delay_ms`),
/// on from the value it had reached when `target` changes. `build` paints at the eased value; the state only ever
/// holds `target`. Reduced and Off: the target at once (a growing bar is movement, not a fade).
pub fn gauge(key: impl Into<ElementId>, target: f32, delay_ms: u64, cx: &App, build: impl FnOnce(f32) -> AnyElement + 'static) -> AnyElement {
    match Motion::level(cx) {
        Level::Full => Gauge { id: key.into(), target, delay: Duration::from_millis(delay_ms), build: Some(Box::new(build)) }.into_any_element(),
        Level::Reduced | Level::Off => build(target),
    }
}
