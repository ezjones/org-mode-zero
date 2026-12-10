//! Plan 8, Task 4: the editor's fold motion, wired to `motion::fx` (paint only). Unfolded rows are
//! drawn at once (no fade, no cascade); only the gutter chevron of the folded heading turns.
use crate::motion::{fx, tokens};
use en_editor::FoldFxHook;
use std::rc::Rc;

/// The hook every editor tab gets.
pub fn hook() -> FoldFxHook {
    FoldFxHook {
        window_ms: tokens::MID + tokens::FAST,
        chevron: Rc::new(|req, cx| fx::chevron_turn(req.opening, ("fold-chevron", req.serial as usize), cx)),
    }
}
