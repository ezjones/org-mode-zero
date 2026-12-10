//! Zen: the chrome hidden and the window full screen; the fade's dim ranges; the hint's clock.
use std::ops::Range;

/// How long the "Zen — Esc or F11 to leave" hint shows before it has faded.
pub const HINT_MS: u64 = 2200;
pub const HINT_TEXT: &str = "Zen \u{2014} Esc or F11 to leave";
/// The fade's alpha on the ink outside the caret's paragraph (the editor draws it).
pub use en_editor::FADE_ALPHA;

/// The corner toggle's text: it names the state it shows.
pub fn fade_label(on: bool) -> &'static str {
    if on { "Fade on" } else { "Fade off" }
}

/// Leaving zen puts the window back out of full screen only if zen put it in.
pub fn exit_fullscreen(entered_by_zen: bool) -> bool {
    entered_by_zen
}

/// The text outside the caret's paragraph, as byte ranges: what the fade dims.
pub fn dim_ranges(text: &str, caret: usize) -> Vec<Range<usize>> {
    let Some(lit) = org_view::fade::lit_range(text, caret) else { return Vec::new() };
    [0..lit.start, lit.end..text.len()].into_iter().filter(|r| r.start < r.end).collect()
}
