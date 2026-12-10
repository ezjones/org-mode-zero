//! Folding animates: the maths, with no GPUI in it. A fold is a `Tween` from where the children
//! were (0 hidden .. 1 shown) to where they are going, read off a start time; a click during one
//! reverses it from the value it has reached; a big change snaps. The sidebar only asks for frames
//! while some tween is not done.
use std::collections::{BTreeMap, BTreeSet};

pub const DURATION_MS: u64 = crate::motion::tokens::FOLD;
/// More rows than this change at once (Expand all on a long book) and the change snaps.
pub const SNAP_ROWS: usize = crate::motion::tokens::SNAP_ROWS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub start_ms: u64,
    pub dur_ms: u64,
}

/// Ease-out (cubic) on 0..=1.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3)
}

impl Tween {
    /// Unfolding from nothing, or folding from everything.
    pub fn new(opening: bool, now_ms: u64) -> Tween {
        let (from, to) = if opening { (0., 1.) } else { (1., 0.) };
        Tween { from, to, start_ms: now_ms, dur_ms: DURATION_MS }
    }

    /// 0..=1 along the time axis, before easing.
    pub fn time_fraction(&self, now_ms: u64) -> f32 {
        if self.dur_ms == 0 {
            return 1.;
        }
        (now_ms.saturating_sub(self.start_ms) as f32 / self.dur_ms as f32).clamp(0., 1.)
    }

    /// How shown the children are at `now_ms`: 0 hidden, 1 fully shown.
    pub fn value(&self, now_ms: u64) -> f32 {
        let t = self.time_fraction(now_ms);
        if t >= 1. {
            return self.to;
        }
        self.from + (self.to - self.from) * ease_out(t)
    }

    /// This tween's height of a `full`-tall row at `now_ms`.
    pub fn height(&self, now_ms: u64, full: f32) -> f32 {
        row_px(full, self.value(now_ms))
    }

    pub fn done(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.start_ms) >= self.dur_ms
    }

    /// True when it is heading for shown.
    pub fn opening(&self) -> bool {
        self.to == 1.
    }

    /// A click during the animation: turn round from the value reached now, taking time in
    /// proportion to the distance left to go.
    pub fn reversed(&self, now_ms: u64) -> Tween {
        let here = self.value(now_ms);
        let to = if self.opening() { 0. } else { 1. };
        let dur_ms = ((to - here as f32).abs() * DURATION_MS as f32).round() as u64;
        Tween { from: here, to, start_ms: now_ms, dur_ms }
    }
}

/// A folding row's height `elapsed_ms` after the click, out of its laid-out `full`: a pure function
/// of elapsed time, so a slow frame skips ahead rather than slowing the fold, and exactly 0 or
/// `full` once `dur_ms` has passed.
pub fn fold_height(opening: bool, elapsed_ms: u64, dur_ms: u64, full: f32) -> f32 {
    let t = Tween { from: if opening { 0. } else { 1. }, to: if opening { 1. } else { 0. }, start_ms: 0, dur_ms };
    row_px(full, t.value(elapsed_ms))
}

/// The pixels a row of laid-out height `full` shows at `factor` (0..=1 of it): `full` itself, with
/// no arithmetic, when the factor is 1, so a finished row is the laid-out row.
pub fn row_px(full: f32, factor: f32) -> f32 {
    if factor >= 1. {
        full
    } else {
        full * factor.max(0.)
    }
}

/// Whether a change of `changed_rows` rows is too big to animate.
pub fn snaps(changed_rows: usize) -> bool {
    changed_rows > SNAP_ROWS
}

/// The rows whose keys are in one list and not the other.
pub fn changed_rows(before: &[String], after: &[String]) -> usize {
    let (b, a): (BTreeSet<&String>, BTreeSet<&String>) = (before.iter().collect(), after.iter().collect());
    b.symmetric_difference(&a).count()
}

/// A fold gesture happened: parents (by row key) that flipped, `true` when now opening. A snap
/// forgets their tweens; otherwise each starts (or, if still running, reverses).
pub fn apply(anims: &mut BTreeMap<String, Tween>, now_ms: u64, flips: &[(String, bool)], changed: usize) {
    for (key, opening) in flips {
        if snaps(changed) {
            anims.remove(key);
            continue;
        }
        let next = match anims.get(key) {
            Some(t) if !t.done(now_ms) => t.reversed(now_ms),
            _ => Tween::new(*opening, now_ms),
        };
        anims.insert(key.clone(), next);
    }
}

/// Per row, how much of its height shows: the product of the running tweens of the rows above it
/// that it is nested under (a row is under row `i` when it follows it with a greater depth).
pub fn row_factors(keys: &[String], depths: &[usize], anims: &BTreeMap<String, Tween>, now_ms: u64) -> Vec<f32> {
    // Ancestors still open to the current row: (depth, factor of that row's own tween).
    let mut stack: Vec<(usize, f32)> = Vec::new();
    let mut out = Vec::with_capacity(keys.len());
    for (key, &d) in keys.iter().zip(depths) {
        while stack.last().is_some_and(|&(sd, _)| sd >= d) {
            stack.pop();
        }
        out.push(stack.iter().map(|&(_, f)| f).product::<f32>());
        let own = anims.get(key).map(|t| t.value(now_ms)).unwrap_or(1.);
        stack.push((d, own));
    }
    out
}

/// Whether a parent's children are still in the list: it is open, or it is folding and its tween
/// has not finished (the rows must stay for the clip to shrink).
pub fn drawn_open(open: bool, tween: Option<&Tween>, now_ms: u64) -> bool {
    open || tween.is_some_and(|t| !t.opening() && !t.done(now_ms))
}

/// Whether any tween still needs frames.
pub fn running(anims: &BTreeMap<String, Tween>, now_ms: u64) -> bool {
    anims.values().any(|t| !t.done(now_ms))
}

