//! A scrollbar's view of a row list. The thumb's place is the share of rows above the top row and its
//! length the share of rows on screen, so it costs O(log rows) on any file and never asks the list to
//! measure rows that are off screen.

use gpui_kit::component::scroll::ScrollbarHandle;
use gpui_kit::*;

/// The most rows looked at to count the ones on screen.
const SHOWN_MAX: usize = 1024;

/// `list` as a scrollbar sees it. `row_h` is a row's usual height, used until the list has drawn.
#[derive(Clone)]
pub struct RowScroll {
    list: ListState,
    row_h: Pixels,
}

/// The top row for a scrollbar offset of `y` (zero or negative) px over
/// rows `unit` px tall; `None` means the list's very end.
pub fn row_for_offset(y: f32, unit: f32, max_top: f32) -> Option<usize> {
    let row = (-y / unit).max(0.);
    (row < max_top - 0.5).then_some(row.round() as usize)
}

impl RowScroll {
    pub fn new(list: &ListState, row_h: Pixels) -> RowScroll {
        RowScroll { list: list.clone(), row_h: row_h.max(px(1.)) }
    }

    /// The rows on screen (drawn ones counted, else guessed from `row_h`), never more than there are.
    fn shown(&self) -> f32 {
        let view = self.list.viewport_bounds();
        let count = self.list.item_count();
        let top = self.list.logical_scroll_top().item_ix;
        let guess = f32::from(view.size.height) / f32::from(self.row_h);
        let on_screen = |ix: usize| self.list.bounds_for_item(ix).is_some_and(|b| b.top() < view.bottom());
        let shown = if top < count && on_screen(top) {
            // Rows are drawn top down, so "on screen" is true for a run from the top row: bisect its end.
            let (mut lo, mut hi) = (top, (top + SHOWN_MAX).min(count - 1));
            while lo < hi {
                let mid = (lo + hi).div_ceil(2);
                if on_screen(mid) {
                    lo = mid;
                } else {
                    hi = mid - 1;
                }
            }
            (lo - top + 1) as f32
        } else {
            guess
        };
        shown.clamp(1., (count as f32).max(1.))
    }

    /// (px one row stands for, the highest row that can be the top one).
    fn scale(&self) -> (f32, f32) {
        let shown = self.shown();
        let h = f32::from(self.list.viewport_bounds().size.height).max(1.);
        (h / shown, (self.list.item_count() as f32 - shown).max(0.))
    }
}

impl ScrollbarHandle for RowScroll {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.list.viewport_bounds()
    }

    fn offset(&self) -> Point<Pixels> {
        let (unit, max_top) = self.scale();
        let top = self.list.logical_scroll_top();
        let part = match self.list.bounds_for_item(top.item_ix) {
            Some(b) if b.size.height > px(0.) => (top.offset_in_item / b.size.height).clamp(0., 1.),
            _ => 0.,
        };
        point(px(0.), px(-unit * (top.item_ix as f32 + part).min(max_top)))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let (unit, max_top) = self.scale();
        match row_for_offset(f32::from(offset.y), unit, max_top) {
            Some(item_ix) => self.list.scroll_to(ListOffset { item_ix, offset_in_item: px(0.) }),
            None => self.list.scroll_to_end(),
        }
    }

    fn content_size(&self) -> Size<Pixels> {
        let view = self.list.viewport_bounds().size;
        let (unit, max_top) = self.scale();
        size(view.width, view.height + px(unit * max_top))
    }
}
