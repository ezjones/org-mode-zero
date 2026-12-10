//! Plan 8, Task 6: the editor's inline-reveal motion, wired to `motion::fx` (paint only). Every
//! duration is a token.
use crate::motion::{fx, tokens};
use en_editor::{RevealFxHook, RevealFxKind};
use std::rc::Rc;

/// The hook every editor tab gets. Revealed markers fade in from nothing; the text left of an
/// object the caret left starts at `REVEAL_LEAVE_ALPHA`.
pub fn hook() -> RevealFxHook {
    RevealFxHook {
        window_ms: tokens::MID + tokens::FAST,
        row: Rc::new(|req, build, cx| {
            let from = match req.kind {
                RevealFxKind::Enter => 0.0,
                RevealFxKind::Leave => tokens::REVEAL_LEAVE_ALPHA,
            };
            fx::ink_in(("reveal-fx", req.key), cx, move |d| build(from + (1.0 - from) * d.clamp(0.0, 1.0)))
        }),
    }
}
