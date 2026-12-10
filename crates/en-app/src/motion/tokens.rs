//! Every motion duration, curve, spring and stagger number (plan 8). Pure: no GPUI.
//! No other file spells a bezier literal, a motion duration or a spring.

/// A CSS-style cubic bezier easing, `(x1, y1, x2, y2)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bezier(pub f32, pub f32, pub f32, pub f32);

impl Bezier {
    /// The eased value at time `t` in 0..=1 (monotone-x solve); `eval(0) = 0`, `eval(1) = 1`.
    pub fn eval(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if t == 0.0 || t == 1.0 {
            return t;
        }
        let Bezier(x1, y1, x2, y2) = *self;
        let at = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
        let slope = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * a + 6.0 * u * s * (b - a) + 3.0 * s * s * (1.0 - b)
        };
        // Newton from s = t, then bisection when the slope is flat or Newton leaves 0..1.
        let mut s = t;
        let mut solved = false;
        for _ in 0..8 {
            let err = at(x1, x2, s) - t;
            if err.abs() < 1e-6 {
                solved = true;
                break;
            }
            let d = slope(x1, x2, s);
            if d.abs() < 1e-6 {
                break;
            }
            s -= err / d;
            if !(0.0..=1.0).contains(&s) {
                break;
            }
        }
        if !solved {
            let (mut lo, mut hi) = (0.0f32, 1.0f32);
            s = t;
            for _ in 0..40 {
                if at(x1, x2, s) < t {
                    lo = s;
                } else {
                    hi = s;
                }
                s = (lo + hi) / 2.0;
            }
        }
        at(y1, y2, s)
    }
}

/// A spring's constants. Pure twin of GPUI's `SpringConfig` (which is not a `const fn` here, and
/// naming it would make this file GPUI-dependent); the driver (Task 2) converts at the call site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl Spring {
    pub const fn new(stiffness: f32, damping: f32, mass: f32) -> Spring {
        Spring { stiffness, damping, mass }
    }
}

pub const EASE_OUT: Bezier = Bezier(0.2, 0.8, 0.2, 1.0);
/// Overshoots past 1.
pub const EASE_SPRING: Bezier = Bezier(0.34, 1.4, 0.5, 1.0);
pub const EASE_IN: Bezier = Bezier(0.5, 0.0, 0.75, 0.0);

pub const FAST: u64 = 120;
pub const MID: u64 = 200;
pub const SLOW: u64 = 320;
pub const REDUCED_FADE: u64 = 80;
/// The fold and unfold tween (`fold_anim::DURATION_MS`), kept at its shipped value.
pub const FOLD: u64 = 180;
pub const STAGGER_LEAD: u64 = 60;
pub const STAGGER_STEP: u64 = 18;
pub const STAGGER_MAX_ROWS: usize = 12;
pub const FLY: u64 = 420;
pub const PULSE: u64 = 620;
pub const PRESS: u64 = 260;
pub const BURST: u64 = 520;
pub const BURST_N: usize = 12;
pub const MAX_EFFECTS: usize = 40;
pub const SNAP_ROWS: usize = 50;
/// A filed capture tossed into its sidebar row.
pub const TOSS: u64 = 240;
/// The toss leaves fast and settles into the row.
pub const EASE_TOSS: Bezier = Bezier(0.4, 0.0, 0.2, 1.0);
/// The height of the toss's hop.
pub const TOSS_ARC_PX: f32 = 26.0;
/// The row a capture lands in: its wash, ring and sparks.
pub const LAND: u64 = 400;
/// Sparks thrown from the landing row, and how far they travel at most.
pub const LAND_SPARKS: usize = 9;
pub const LAND_SPARK_PX: f32 = 26.0;
/// A progress bar, ring or count easing to its value.
pub const FILL: u64 = 720;
/// The wait between sibling gauges that start together (the week strip's bars).
pub const FILL_STEP: u64 = 45;
pub const GLIDE: Spring = Spring::new(520.0, 38.0, 1.0);
/// Capture rises with a slight overshoot.
pub const SHEET: Spring = Spring::new(380.0, 26.0, 1.0);
/// The filed-here count badge fades this long after the last filing.
pub const BADGE_IDLE: u64 = 6_000;
/// The badge's rise as it pops in.
pub const BADGE_RISE_PX: f32 = 3.0;
/// The drag ghost is at rest within this many px of the pointer.
pub const DRAG_REST_PX: f32 = 0.5;
/// Capture's start offset.
pub const RISE_PX: f32 = 40.0;
/// The rising sheet is at rest within this many px.
pub const SHEET_REST_PX: f32 = 0.5;
/// The alpha of the black scrim over the tab while the capture panel is open.
pub const SCRIM_ALPHA: f32 = 0.14;
/// A cascading list row's rise.
pub const ROW_RISE_PX: f32 = 4.0;
/// The chosen row's flash starts at this alpha of the accent.
pub const FLASH_ALPHA: f32 = 0.28;
/// How long a moved heading waits for the sidebar rows that show its new place.
pub const MOVE_WAIT: u64 = 2_000;
/// The echo toast's start offset below its place.
pub const TOAST_RISE_PX: f32 = 8.0;
/// A realigned table's rows flash the accent at this alpha.
pub const TABLE_FLASH_ALPHA: f32 = 0.14;
/// Minibuffer drop-in.
pub const DROP_PX: f32 = 12.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_match_prototype() {
        assert_eq!((FAST, MID, SLOW), (120, 200, 320));
        assert_eq!(EASE_OUT, Bezier(0.2, 0.8, 0.2, 1.0));
        assert_eq!(EASE_SPRING, Bezier(0.34, 1.4, 0.5, 1.0));
        assert_eq!(EASE_IN, Bezier(0.5, 0.0, 0.75, 0.0));
        assert_eq!((PULSE, FLY, BURST), (620, 420, 520));
        assert_eq!((GLIDE.stiffness, GLIDE.damping, GLIDE.mass), (520.0, 38.0, 1.0));
    }

    #[test]
    fn bezier_endpoints_and_monotone() {
        for b in [EASE_OUT, EASE_SPRING, EASE_IN] {
            assert!(b.eval(0.0).abs() < 1e-3, "{b:?} at 0");
            assert!((b.eval(1.0) - 1.0).abs() < 1e-3, "{b:?} at 1");
        }
        for b in [EASE_OUT, EASE_IN] {
            let mut prev = -1.0;
            for i in 0..=200 {
                let v = b.eval(i as f32 / 200.0);
                assert!(v >= prev - 1e-4, "{b:?} not monotone at {i}");
                prev = v;
            }
        }
        assert!((0..=200).any(|i| EASE_SPRING.eval(i as f32 / 200.0) > 1.0), "spring overshoots");
    }
}

/// The alpha the text of an inline object eases up from when the caret leaves it.
pub const REVEAL_LEAVE_ALPHA: f32 = 0.35;

/// How long the quick-capture toast (Open, Undo) stays (#423), in ms.
pub const QUICK_TOAST: u64 = 4_000;
