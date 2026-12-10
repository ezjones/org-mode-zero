//! Plan 8, Task 4: what the editor tells the motion layer about a fold. Pure data and one hook; the
//! editor keeps no duration, curve or colour here (they are `en-app`'s tokens). The text, the rows,
//! the caret and the bytes are final when a fold key returns, and the rows are drawn as they are:
//! unfolded text never fades or slides in. A [`PendingFx`] only lets the folded heading's gutter
//! chevron turn.
use gpui_kit::*;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChevronReq {
    pub serial: u64,
    pub row: usize,
    /// The heading is now open (the chevron turns from 0 to a quarter) or now closed (back).
    pub opening: bool,
}

/// What the editor asked the hook for last frame (test accessor).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxLog {
    Chevron(ChevronReq),
}

/// The motion layer's side: how to paint the gutter chevron. Installed by the workspace; an editor
/// without one never animates.
#[derive(Clone)]
pub struct FoldFxHook {
    /// How long after a fold its chevron may still be requested.
    pub window_ms: u64,
    pub chevron: Rc<dyn Fn(&ChevronReq, &App) -> AnyElement>,
}

impl std::fmt::Debug for FoldFxHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FoldFxHook").field("window_ms", &self.window_ms).finish()
    }
}

/// The latest Tab fold, until its window passes or the next one replaces it.
#[derive(Debug, Clone)]
pub(crate) struct PendingFx {
    pub serial: u64,
    /// The heading's row, and whether it opened.
    pub chevron: (usize, bool),
    pub at: std::time::Instant,
}
