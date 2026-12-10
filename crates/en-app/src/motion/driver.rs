//! The motion driver (plan 8, Task 2): the level, the running-effect count and the OS probe poll.
//!
//! Spike result (measured in `tests/motion_driver.rs::frames_stop_when_idle`): a finished GPUI
//! `with_animation` requests no further frame, and so does our `fx` element once its deadline has
//! passed, so no `until` wrapper is needed. The count is how the tests (and the plan's "idle means
//! idle" rule) observe it.
use super::{level, Level, MotionSetting};
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

/// Reads the OS reduce-motion switch; runs on a background thread, never the UI thread.
pub type Probe = Arc<dyn Fn() -> bool + Send + Sync>;

/// The motion global: the effective level and how many effects run.
pub struct Motion {
    setting: MotionSetting,
    os_reduced: bool,
    level: Level,
    running: Rc<Cell<usize>>,
    probe: Probe,
}

impl Global for Motion {}

/// One running effect. Ends on drop; ending twice counts once.
pub struct Token {
    counter: Option<Rc<Cell<usize>>>,
}

impl Token {
    /// Ends the effect now; later calls (and the drop) do nothing.
    pub fn end(&mut self) {
        if let Some(c) = self.counter.take() {
            c.set(c.get().saturating_sub(1));
        }
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        self.end();
    }
}

impl Motion {
    /// Sets the global from the setting (keeping the count and probe of an earlier install).
    pub fn install(cx: &mut App, setting: MotionSetting) {
        if cx.has_global::<Motion>() {
            Self::set_setting(cx, setting);
            return;
        }
        cx.set_global(Motion {
            setting,
            os_reduced: false,
            level: level(setting, false),
            running: Rc::new(Cell::new(0)),
            probe: Arc::new(super::os::os_reduced_motion),
        });
        Self::mirror(cx);
    }

    pub fn set_setting(cx: &mut App, setting: MotionSetting) {
        if cx.has_global::<Motion>() {
            let m = cx.global_mut::<Motion>();
            m.setting = setting;
            m.level = level(setting, m.os_reduced);
        }
        Self::mirror(cx);
    }

    pub fn set_os_reduced(cx: &mut App, reduced: bool) {
        if cx.has_global::<Motion>() {
            let m = cx.global_mut::<Motion>();
            m.os_reduced = reduced;
            m.level = level(m.setting, reduced);
        }
        Self::mirror(cx);
    }

    /// Replaces the OS probe (tests).
    pub fn set_probe(cx: &mut App, probe: Probe) {
        if cx.has_global::<Motion>() {
            let m = cx.global_mut::<Motion>();
            m.probe = probe;
        }
    }

    /// Reads the OS switch on a background task and applies it; call at start and on window activation.
    pub fn poll_os(cx: &mut App) {
        let Some(probe) = cx.try_global::<Motion>().map(|m| m.probe.clone()) else { return };
        cx.spawn(async move |cx| {
            let reduced = cx.background_executor().spawn(async move { probe() }).await;
            cx.update(|cx| Motion::set_os_reduced(cx, reduced));
        })
        .detach();
    }

    /// GPUI's own animations (spinners, springs) follow the effective level.
    fn mirror(cx: &mut App) {
        let reduced = Self::level(cx) != Level::Full;
        if cx.reduce_motion() != reduced {
            cx.set_reduce_motion(reduced);
        }
    }

    /// The effective level; full motion before the driver is installed.
    pub fn level(cx: &App) -> Level {
        cx.try_global::<Motion>().map_or(Level::Full, |m| m.level)
    }

    /// An effect starts: `running += 1`. Ends when the token drops.
    pub fn begin(cx: &mut App) -> Token {
        Self::count(cx)
    }

    /// Ends `t` (the same as dropping it).
    pub fn end(_cx: &mut App, mut t: Token) {
        t.end();
    }

    pub fn running(cx: &App) -> usize {
        cx.try_global::<Motion>().map_or(0, |m| m.running.get())
    }

    /// Like [`Motion::begin`], but `None` at the cap (`MAX_EFFECTS`): the caller snaps instead.
    pub fn try_begin(cx: &App) -> Option<Token> {
        (Self::running(cx) < super::tokens::MAX_EFFECTS).then(|| Self::count(cx))
    }

    fn count(cx: &App) -> Token {
        let Some(m) = cx.try_global::<Motion>() else { return Token { counter: None } };
        m.running.set(m.running.get() + 1);
        Token { counter: Some(m.running.clone()) }
    }
}
