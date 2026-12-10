//! Plan 8, Task 6: what the editor tells the motion layer about hidden inline text appearing or
//! going as the caret enters and leaves it. Pure data and one hook; durations, curves and colours are
//! `en-app`'s tokens. The row's display text is final at the keypress; an effect only says which of
//! its bytes ease in by colour alpha, and keeps no copy of text.
use gpui_kit::*;
use std::ops::Range;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevealFxKind {
    /// The caret entered an object on the row: its markers appeared.
    Enter,
    /// The caret left: the markers are gone, the object's remaining text eases.
    Leave,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevealFxReq {
    /// Unique per live effect; unchanged while the same effect keeps running.
    pub key: usize,
    pub row: usize,
    pub kind: RevealFxKind,
    /// Byte ranges of the row's (final) display text that ease: on enter the revealed markers, on
    /// leave what is left of the object (a link's label).
    pub spans: Vec<Range<usize>>,
}

/// The motion layer's side. Installed by the workspace; an editor without one never animates.
/// One effect waiting for its row to be drawn. Raw ranges, valid for `version` of the text.
#[derive(Debug, Clone)]
pub(crate) struct PendingReveal {
    pub line: usize,
    pub kind: RevealFxKind,
    pub ranges: Vec<Range<usize>>,
    pub serial: usize,
    pub at: std::time::Instant,
    pub version: u64,
}

#[derive(Clone)]
pub struct RevealFxHook {
    /// How long after the caret move its effects may still be requested.
    pub window_ms: u64,
    /// Given the row builder, which takes the alpha (0 to 1) to paint the spans at.
    pub row: Rc<dyn Fn(&RevealFxReq, RevealRow, &App) -> AnyElement>,
}

/// Builds the row's element with the effect's spans at the given alpha.
pub type RevealRow = Box<dyn FnOnce(f32) -> AnyElement>;

impl std::fmt::Debug for RevealFxHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RevealFxHook").field("window_ms", &self.window_ms).finish()
    }
}
