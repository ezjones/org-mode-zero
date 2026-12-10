//! Plan 8, Task 8: the moved heading's slide, wired to `motion::fx` (paint only). The editor decides
//! which drawn rows to ask about; this says how they move. Every duration is a token.
use crate::motion::{fx, tokens};
use en_editor::MoveFxHook;
use std::rc::Rc;

/// The hook every editor tab gets.
pub fn hook() -> MoveFxHook {
    MoveFxHook {
        window_ms: tokens::MID + tokens::FAST,
        drop_px: (tokens::DROP_PX * 2.0) as i32,
        row: Rc::new(|req, el, cx| {
            let key = ("move-fx", ((req.serial as usize) << 24) | (req.row & 0xff_ffff));
            fx::moved(el, key, req.dy as f32, req.accent, cx)
        }),
    }
}
