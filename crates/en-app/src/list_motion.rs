//! Plan 8, Tasks 5 and 9: checkbox, TODO, finished-list and table-realign motion, wired to `motion::fx` (paint only). The
//! editor decides which drawn rows to ask about; this says how they move. Every duration is a token.
use crate::motion::{fx, tokens};
use en_editor::{ListFxHook, ListFxKind};
use gpui_kit::component::ActiveTheme;
use gpui_kit::Hsla;
use std::rc::Rc;

/// The hook every editor tab gets.
pub fn hook() -> ListFxHook {
    ListFxHook {
        // The longest effect (the burst) has finished by then.
        window_ms: tokens::BURST,
        row: Rc::new(|req, el, cx| {
            let (x, w, lh) = (req.x as f32, req.w as f32, req.line_height as f32);
            match req.kind {
                ListFxKind::Tick { checked } => fx::tick(el, ("lfx-tick", req.key), checked, x, lh, cx),
                ListFxKind::Press => fx::press(el, ("lfx-press", req.key), x, w, lh, cx),
                ListFxKind::Crossfade => fx::crossfade(el, ("lfx-cross", req.key), x, w, lh, cx),
                ListFxKind::Sweep { reverse } => fx::strike(el, ("lfx-strike", req.key), x, w, reverse, cx),
                ListFxKind::ClosedSlide { show: true } => fx::closed_in(el, ("lfx-closed", req.key), cx),
                ListFxKind::ClosedSlide { show: false } => fx::closed_out(el, ("lfx-closed", req.key), lh, cx),
                ListFxKind::Burst => fx::burst_over(el, ("lfx-burst", req.key), x, lh, cx),
                // One effect per drawn row of the realign (`req.key` is the realign's).
                ListFxKind::Flash { .. } => {
                    let key = ("lfx-flash", (req.key << 24) | (req.row & 0xff_ffff));
                    // `theme::install` puts the palette's accent in `primary`, on every theme change.
                    let accent = Hsla { a: tokens::TABLE_FLASH_ALPHA, ..cx.theme().primary };
                    fx::flash(el, key, accent, cx)
                }
            }
        }),
    }
}
