//! Caret styles (plan-free, issue #113 part 5a): what the Org editor draws at point. Blink and smooth motion
//! are stored settings only for now; they have no runtime effect yet.
use gpui_kit::*;

/// The caret's shape (the `cursor_style` setting).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaretStyle {
    /// A 2 px vertical bar before the character.
    #[default]
    Bar,
    /// A filled box over the character; the glyph is drawn inverted.
    Block,
    /// The box's outline.
    Hollow,
    /// A line under the character.
    Underline,
}

impl CaretStyle {
    pub const ALL: [CaretStyle; 4] = [CaretStyle::Bar, CaretStyle::Block, CaretStyle::Hollow, CaretStyle::Underline];

    pub fn id(self) -> &'static str {
        match self {
            CaretStyle::Bar => "bar",
            CaretStyle::Block => "block",
            CaretStyle::Hollow => "hollow",
            CaretStyle::Underline => "underline",
        }
    }

    pub fn from_id(s: &str) -> Option<CaretStyle> {
        Self::ALL.into_iter().find(|c| c.id() == s)
    }
}

/// How the caret blinks (the `cursor_blink` setting; names are VS Code's). Stored only, in 5a.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaretBlink {
    #[default]
    Off,
    Blink,
    Smooth,
    Phase,
    Expand,
}

impl CaretBlink {
    pub const ALL: [CaretBlink; 5] =
        [CaretBlink::Off, CaretBlink::Blink, CaretBlink::Smooth, CaretBlink::Phase, CaretBlink::Expand];

    pub fn id(self) -> &'static str {
        match self {
            CaretBlink::Off => "off",
            CaretBlink::Blink => "blink",
            CaretBlink::Smooth => "smooth",
            CaretBlink::Phase => "phase",
            CaretBlink::Expand => "expand",
        }
    }

    pub fn from_id(s: &str) -> Option<CaretBlink> {
        Self::ALL.into_iter().find(|c| c.id() == s)
    }
}

/// Thickness of the bar and the underline.
pub const CARET_THICKNESS: f32 = 2.0;

/// The shape drawn for `style`: an unfocused editor (or window) always shows a hollow box, like Emacs.
pub fn caret_shape(style: CaretStyle, focused: bool) -> CaretStyle {
    if focused {
        style
    } else {
        CaretStyle::Hollow
    }
}

/// The caret's rectangle for `shape` at the character cell whose top-left is `(x, y)`, `advance` wide, `lh` tall.
pub fn caret_rect(shape: CaretStyle, x: Pixels, y: Pixels, advance: Pixels, lh: Pixels) -> Bounds<Pixels> {
    let t = px(CARET_THICKNESS);
    match shape {
        CaretStyle::Bar => Bounds::new(point(x, y), size(t, lh)),
        CaretStyle::Block | CaretStyle::Hollow => Bounds::new(point(x, y), size(advance, lh)),
        CaretStyle::Underline => Bounds::new(point(x, y + lh - t), size(advance, t)),
    }
}

// ---- Blink and smooth motion (issue #113 part 5b): pure, so the state machine is tested without a clock. ----

/// The caret stays solid this long after the last edit or move, then the blink resumes.
pub const IDLE_RESUME_MS: u64 = 500;
/// Half a blink period (on, then off), like Emacs and VS Code's `blink`.
pub const BLINK_HALF_MS: u64 = 530;
/// Length of the glide from the old caret place to the new one.
pub const SMOOTH_MS: u64 = 80;
/// A frame slower than this turns the glide off.
pub const FRAME_BUDGET_MS: f32 = 16.0;

/// True when a timer must drive the blink: a mode is set and the window is active.
pub fn blink_active(mode: CaretBlink, window_active: bool) -> bool {
    mode != CaretBlink::Off && window_active
}

/// Position in the on/off cycle as 0..1 of a full period, after the idle wait; `None` while still solid.
fn cycle(mode: CaretBlink, idle_ms: u64) -> Option<f32> {
    if mode == CaretBlink::Off || idle_ms < IDLE_RESUME_MS {
        return None;
    }
    let period = 2 * BLINK_HALF_MS;
    Some(((idle_ms - IDLE_RESUME_MS) % period) as f32 / period as f32)
}

/// Raised cosine: 1 at the start of the cycle, 0 half a period later.
fn wave(c: f32) -> f32 {
    0.5 + 0.5 * (std::f32::consts::TAU * c).cos()
}

/// The caret's opacity `idle_ms` after the last edit or move. Solid while typing and for `off`;
/// `blink` is on/off, `smooth` a cosine fade, `phase` a smoother-step fade, `expand` keeps full opacity.
pub fn caret_alpha(mode: CaretBlink, idle_ms: u64) -> f32 {
    let Some(c) = cycle(mode, idle_ms) else { return 1.0 };
    match mode {
        CaretBlink::Off | CaretBlink::Expand => 1.0,
        CaretBlink::Blink => {
            if c < 0.5 {
                1.0
            } else {
                0.0
            }
        }
        CaretBlink::Smooth => wave(c).clamp(0.0, 1.0),
        CaretBlink::Phase => {
            let w = wave(c);
            (w * w * w * (w * (6.0 * w - 15.0) + 10.0)).clamp(0.0, 1.0)
        }
    }
}

/// The caret's width factor (1 = full): `expand` grows and shrinks it, every other mode keeps it.
pub fn caret_width_scale(mode: CaretBlink, idle_ms: u64) -> f32 {
    match (mode, cycle(mode, idle_ms)) {
        (CaretBlink::Expand, Some(c)) => wave(c),
        _ => 1.0,
    }
}

/// The glide is on only when the setting is and the last frame fit its budget.
pub fn smooth_enabled(setting: bool, last_frame_ms: f32) -> bool {
    setting && last_frame_ms <= FRAME_BUDGET_MS
}

/// Cubic ease-out of `t` (clamped to 0..1).
pub fn ease_out(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Where the glide from `from` to `to` is `elapsed_ms` after it began.
pub fn glide_pos(from: (f32, f32), to: (f32, f32), elapsed_ms: u64) -> (f32, f32) {
    let k = ease_out(elapsed_ms as f32 / SMOOTH_MS as f32);
    (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)
}

/// The painted caret's glide state, shared by the rows.
#[derive(Debug, Clone, Default)]
pub struct Glide {
    from: (f32, f32),
    to: (f32, f32),
    start: Option<std::time::Instant>,
    /// Set by a point move; the next target change glides (a scroll or resize jumps).
    pub armed: bool,
    /// The setting is on and the last frame fit the budget.
    pub enabled: bool,
    seen: bool,
}

impl Glide {
    fn shown(&self, now: std::time::Instant) -> (f32, f32) {
        match self.start {
            Some(s) => glide_pos(self.from, self.to, now.saturating_duration_since(s).as_millis() as u64),
            None => self.to,
        }
    }

    /// The origin to paint for a caret whose real origin is `target`.
    pub fn at(&mut self, target: (f32, f32), now: std::time::Instant) -> (f32, f32) {
        if !self.seen || target != self.to {
            if self.seen && self.armed && self.enabled {
                self.from = self.shown(now);
                self.start = Some(now);
            } else {
                self.from = target;
                self.start = None;
            }
            self.to = target;
            self.seen = true;
        }
        self.armed = false;
        self.shown(now)
    }
}
