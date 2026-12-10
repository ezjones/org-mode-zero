//! Plan 8, Task 5: what the editor tells the motion layer about a ticked box, a changed TODO state or
//! a finished list. Pure data and one hook; durations, curves and colours are `en-app`'s tokens. The
//! text, the rows, the caret and the bytes are final when the op returns; a pending request only lets
//! the rows drawn next paint the change.
use gpui_kit::*;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListFxKind {
    /// The box fills (checked) or empties; the glyph draws in or fades.
    Tick { checked: bool },
    /// The keyword chip's keycap press.
    Press,
    /// The keyword's colour crossfade.
    Crossfade,
    /// The strike over the heading text; `reverse` when the heading left a done state.
    Sweep { reverse: bool },
    /// The `CLOSED:` line sliding in (`show`) or out.
    ClosedSlide { show: bool },
    /// The finished-list burst.
    Burst,
    /// A realigned table's changed rows; `to` is the last one's line start.
    Flash { to: usize },
}

impl ListFxKind {
    /// Effects of one class replace each other on one row (the retarget rule).
    pub fn class(&self) -> usize {
        match self {
            ListFxKind::Tick { .. } => 0,
            ListFxKind::Press => 1,
            ListFxKind::Crossfade => 2,
            ListFxKind::Sweep { .. } => 3,
            ListFxKind::ClosedSlide { .. } => 4,
            ListFxKind::Burst => 5,
            ListFxKind::Flash { .. } => 6,
        }
    }

    /// Whether the effect changes the measured height of its row. Only overlays are used, so none does.
    pub fn adds_height(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListFxReq {
    /// Unique per live effect: the byte offset and a generation, so a retargeted effect keeps its clock.
    pub key: usize,
    pub row: usize,
    pub offset: usize,
    pub kind: ListFxKind,
    /// Left edge and extent in px of the thing the effect is about, inside the row (estimated from the
    /// display column; paint only).
    pub x: i32,
    pub w: i32,
    pub line_height: i32,
}

/// The motion layer's side. Installed by the workspace; an editor without one never animates.
#[derive(Clone)]
pub struct ListFxHook {
    /// How long after the change its effects may still be requested.
    pub window_ms: u64,
    pub row: Rc<dyn Fn(&ListFxReq, AnyElement, &App) -> AnyElement>,
}

impl std::fmt::Debug for ListFxHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ListFxHook").field("window_ms", &self.window_ms).finish()
    }
}

/// A change waiting to be painted by the rows drawn next.
#[derive(Debug, Clone)]
pub(crate) struct PendingList {
    pub offset: usize,
    pub kind: ListFxKind,
    /// Keyword width in bytes (the press and crossfade extent).
    pub kw: usize,
    pub epoch: u64,
    pub at: std::time::Instant,
    /// The text version it was computed for; any later edit drops it.
    pub version: u64,
}
