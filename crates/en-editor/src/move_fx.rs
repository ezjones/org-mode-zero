//! Plan 8, Task 8: what the editor tells the motion layer about a moved heading. Pure data and one
//! hook; durations, curves and colours are `en-app`'s tokens. The text, the rows, the caret and the
//! bytes are final when the move returns; a pending move only lets the rows drawn next paint it.
use gpui_kit::*;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveFxKind {
    /// The old place was on screen: the row starts `dy` px from where it is now (negative: above).
    Slide,
    /// The old place was off screen, or in another file: a short drop in from above or below.
    DropIn,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveFxReq {
    /// One per move; a newer move replaces the older one's effects.
    pub serial: u64,
    pub row: usize,
    pub kind: MoveFxKind,
    /// The start offset in px.
    pub dy: i32,
    pub accent: Hsla,
}

/// The motion layer's side. Installed by the workspace; an editor without one never animates.
#[derive(Clone)]
pub struct MoveFxHook {
    /// How long after the move its effects may still be requested.
    pub window_ms: u64,
    /// The drop-in distance in px.
    pub drop_px: i32,
    pub row: Rc<dyn Fn(&MoveFxReq, AnyElement, &App) -> AnyElement>,
}

impl std::fmt::Debug for MoveFxHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MoveFxHook").field("window_ms", &self.window_ms).finish()
    }
}

/// The latest move, until its window passes, an edit lands or the next move replaces it.
#[derive(Debug, Clone)]
pub(crate) struct PendingMove {
    pub serial: u64,
    /// The moved heading's line start in the new text.
    pub head: usize,
    /// The row it was on before; `None` when it came from another file.
    pub from_row: Option<usize>,
    /// The text version it was computed for.
    pub version: u64,
    pub at: std::time::Instant,
}
