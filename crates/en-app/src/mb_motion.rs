//! Motion for the minibuffer and the search overlay (plan 8, Task 3): the selection glide's pure
//! spring, the cascade window and the effect-key ledger. Paint only: nothing here feeds back into
//! state; the minibuffer acts on Enter in the same turn and these only decide how it is drawn.
use crate::motion::tokens::{Spring, MID, STAGGER_MAX_ROWS};
use crate::motion::{fx, Motion, Token};
use gpui_kit::*;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// One spring step of `dt` seconds, substepped at 4 ms (semi-implicit Euler: stable at 60 Hz for
/// the `GLIDE` constants). Velocity is part of the state so a retarget keeps it.
pub fn spring_step(s: Spring, mut pos: f32, mut vel: f32, target: f32, dt: f32) -> (f32, f32) {
    let mut left = dt.max(0.0);
    while left > 0.0 {
        let h = left.min(0.004);
        let force = -s.stiffness * (pos - target) - s.damping * vel;
        vel += force / s.mass * h;
        pos += vel * h;
        left -= h;
    }
    (pos, vel)
}

/// Records that the effect `key` runs. The same key never twice: a new trigger replaces the old
/// effect, it does not add one.
pub fn note(keys: &mut Vec<String>, key: String) {
    if !keys.contains(&key) {
        keys.push(key);
    }
}

/// The selection highlight's position, in rows from the top of the list.
#[derive(Default)]
pub struct Glide {
    pos: f32,
    vel: f32,
    target: Option<f32>,
    last: Option<Instant>,
    token: Option<Token>,
}

const REST_POS: f32 = 0.002;
const REST_VEL: f32 = 0.02;
/// A frame gap longer than this (a hidden window) counts as this much.
const MAX_DT: f32 = 0.05;

impl Glide {
    pub fn target(&self) -> f32 {
        self.target.unwrap_or(0.0)
    }

    pub fn pos(&self) -> f32 {
        self.pos
    }

    pub fn velocity(&self) -> f32 {
        self.vel
    }

    /// Aims at `target`. The first call, and every call with `snap`, jumps there. Returns true when
    /// a glide was (re)started, which keeps its velocity.
    pub fn retarget(&mut self, target: f32, snap: bool, now: Instant, cx: &App) -> bool {
        let first = self.target.is_none();
        let changed = self.target != Some(target);
        self.target = Some(target);
        if first || snap {
            self.pos = target;
            self.vel = 0.0;
            self.token = None;
            return false;
        }
        if changed && self.token.is_none() {
            self.token = Motion::try_begin(cx);
            self.last = Some(now);
        }
        changed
    }

    /// Moves to `now`; true while it still needs frames. The count falls when it settles.
    pub fn advance(&mut self, now: Instant) -> bool {
        let Some(target) = self.target else { return false };
        if self.token.is_none() && self.pos == target {
            return false;
        }
        let dt = self.last.map_or(0.0, |l| now.saturating_duration_since(l).as_secs_f32()).min(MAX_DT);
        self.last = Some(now);
        let (p, v) = spring_step(crate::motion::tokens::GLIDE, self.pos, self.vel, target, dt);
        self.pos = p;
        self.vel = v;
        if (self.pos - target).abs() < REST_POS && self.vel.abs() < REST_VEL {
            self.pos = target;
            self.vel = 0.0;
            self.token = None;
            return false;
        }
        true
    }
}

/// The cascade of a list: runs once per open and once per whole-list replacement.
#[derive(Default)]
pub struct Cascade {
    epoch: usize,
    until: Option<Instant>,
    /// (visible index, delay ms) of each row that got an effect.
    delays: BTreeMap<usize, u64>,
}

impl Cascade {
    pub fn restart(&mut self, now: Instant) {
        self.epoch += 1;
        self.until = Some(now + Duration::from_millis(fx::cascade_delay(STAGGER_MAX_ROWS) + MID + 60));
        self.delays.clear();
    }

    pub fn epoch(&self) -> usize {
        self.epoch
    }

    pub fn until(&self) -> Option<Instant> {
        self.until
    }

    pub fn active(&self, now: Instant) -> bool {
        self.until.is_some_and(|u| now < u)
    }

    pub fn row_started(&mut self, row: usize) -> u64 {
        let d = fx::cascade_delay(row);
        self.delays.insert(row, d);
        d
    }

    pub fn delays(&self) -> Vec<(usize, u64)> {
        self.delays.iter().map(|(i, d)| (*i, *d)).collect()
    }
}
