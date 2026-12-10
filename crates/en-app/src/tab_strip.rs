//! The tab strip's scrolling, as numbers: when it overflows, where the arrows can take it, what a reveal moves,
//! how wide a tab may be. Scroll is a distance from the strip's start (0 at rest, never negative); tab bounds are
//! in the strip's own content coordinates.

/// The widest a tab grows; a longer title ends in an ellipsis.
pub const TAB_MAX_W: f32 = 180.;
/// The least a tab can be and still show its close button (padding plus the 16px button).
pub const CLOSE_MIN_W: f32 = 32.;
const EPS: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Left,
    Right,
}

/// Which arrows the strip wears: both while it overflows, each live only while there is more that way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Arrows {
    pub show: bool,
    pub left: bool,
    pub right: bool,
}

pub fn overflows(content: f32, view: f32) -> bool {
    content > view + EPS
}

pub fn max_scroll(content: f32, view: f32) -> f32 {
    (content - view).max(0.)
}

pub fn clamp_scroll(scroll: f32, content: f32, view: f32) -> f32 {
    if scroll.is_nan() {
        return 0.;
    }
    scroll.clamp(0., max_scroll(content, view))
}

pub fn arrows(scroll: f32, content: f32, view: f32) -> Arrows {
    if !overflows(content, view) {
        return Arrows { show: false, left: false, right: false };
    }
    Arrows { show: true, left: scroll > EPS, right: scroll < max_scroll(content, view) - EPS }
}

/// The scroll that shows `lo..hi` whole with the least movement (its start first, if it is wider than the view).
pub fn reveal_scroll(lo: f32, hi: f32, scroll: f32, content: f32, view: f32) -> f32 {
    let target = if lo < scroll {
        lo
    } else if hi > scroll + view {
        (hi - view).min(lo)
    } else {
        scroll
    };
    clamp_scroll(target, content, view)
}

/// Where an arrow takes the strip: the nearest tab clipped on that side, shown whole.
pub fn arrow_target(tabs: &[(f32, f32)], scroll: f32, view: f32, content: f32, dir: Dir) -> f32 {
    let clipped = match dir {
        Dir::Left => tabs.iter().rev().find(|t| t.0 < scroll - EPS),
        Dir::Right => tabs.iter().find(|t| t.1 > scroll + view + EPS),
    };
    match clipped {
        Some(&(lo, hi)) => reveal_scroll(lo, hi, scroll, content, view),
        None => scroll,
    }
}

/// A tab's width cap: the constant, or the pane when that is narrower, never below what shows the close button.
pub fn tab_max_width(view: f32) -> f32 {
    if view <= 0. || !view.is_finite() {
        return TAB_MAX_W;
    }
    view.clamp(CLOSE_MIN_W, TAB_MAX_W)
}

/// A new active tab is scrolled into view; the same one is left where the writer scrolled it.
pub fn needs_reveal<T: PartialEq>(prev: &Option<T>, now: &Option<T>) -> bool {
    now.is_some() && prev != now
}

/// What a reveal was done for: the active tab and the strip's width (to the pixel). A different tab, or a pane
/// that has since been resized, re-arms the reveal; the same pair leaves a hand-scrolled strip alone.
pub fn reveal_key<T>(active: Option<T>, view: f32) -> Option<(T, i32)> {
    active.map(|a| (a, view.round() as i32))
}
