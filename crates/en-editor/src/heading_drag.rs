//! Dragging a heading by its gutter bullet (plan 10, Task 8). The editor only carries and reports: the bullet
//! starts a GPUI drag with a `HeadingDrag`, heading rows emit `HeadingHover` / `HeadingDrop`, and the workspace
//! decides what a drop does and which `Mark` is drawn. Nothing here changes text.
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// The payload of a bullet drag: the buffer, the heading's index and the buffer version the drag began at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadingDrag {
    pub buffer: EntityId,
    pub heading: usize,
    pub version: u64,
}

/// Where a drop would land, in view rows (the sidebar drag's marks).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// The row is washed: "drop into".
    Into { row: usize },
    /// An insertion line at the top of row `row`, or under it, indented `depth` steps.
    Line { row: usize, below: bool, depth: usize },
}

/// What row `ix` draws for `mark`, over its content; `pad` is the column's side margin.
pub(crate) fn mark_el(mark: Mark, ix: usize, pad: Pixels, cx: &App) -> Option<Div> {
    let accent = cx.theme().primary;
    let layer = div().absolute().top_0().left_0().size_full();
    match mark {
        Mark::Into { row } if row == ix => Some(layer.bg(accent.opacity(0.18))),
        Mark::Line { row, below, depth } if row == ix => {
            let bar = div().absolute().left(pad + px(12. * depth as f32)).right(pad).h(px(2.)).bg(accent);
            Some(layer.child(if below { bar.bottom_0() } else { bar.top_0() }))
        }
        _ => None,
    }
}

/// The chip under the pointer while a heading is carried.
pub(crate) struct DragGhost {
    pub title: SharedString,
    pub fg: Hsla,
    pub bg: Hsla,
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().px_2().py_1().rounded_md().bg(self.bg).text_color(self.fg).border_1().border_color(self.fg.opacity(0.2)).text_size(px(12.)).child(self.title.clone())
    }
}
