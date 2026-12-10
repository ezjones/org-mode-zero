//! Dragging a heading from one pane to another to refile it (plan 10, Task 8). The editors only report; this
//! decides what a drop does and which mark is drawn. A drop goes through `move_heading` and nothing else writes.
use crate::dock::TabPanel;
use crate::outline_move::{Basis, DestRef, HeadingRef, MoveOutcome};
use crate::sidebar_drag::{zone, Zone};
use crate::workspace::Workspace;
use en_editor::{Mark, OrgEditor};
use gpui_kit::*;
use org_core::Document;
use org_view::LineKind;
use std::path::Path;

/// A heading drag in flight.
pub(crate) struct PaneDrag {
    /// The source as it was when the drag began: the move engine refuses it if the text has changed since.
    from: HeadingRef,
    /// The panel, view row and place within the row last hovered.
    hover: Option<(EntityId, usize, f32)>,
}

/// What dropping `from` on heading `heading` of `target` (at `frac` of its row, 0 top, 1 bottom) would do; None
/// for a drop on itself or inside its own subtree.
pub fn resolve(from: &HeadingRef, target: &Document, target_path: &Path, heading: usize, frac: f32, basis: Basis) -> Option<DestRef> {
    let heads = &target.outline.headlines;
    let h = heads.get(heading)?;
    if from.path == target_path {
        let own = org_core::heading_matching(&target.outline, &target.text, from.offset, &from.olpath).map(|i| &heads[i]);
        if own.is_some_and(|s| (s.line_start..s.subtree_end).contains(&h.line_start)) {
            return None;
        }
    }
    let olpath = org_core::outline_path(&target.outline, &target.text, heading).into_iter().map(String::from).collect();
    let to = HeadingRef { path: target_path.to_path_buf(), offset: h.line_start, olpath, basis };
    Some(match zone(frac) {
        Zone::Top => DestRef::Before(to),
        Zone::Middle => DestRef::Into(to),
        Zone::Bottom => DestRef::After(to),
    })
}

/// The heading drawn on view row `row`, as an outline index.
fn heading_on(e: &OrgEditor, row: usize, cx: &App) -> Option<usize> {
    let r = e.view().rows().get(row)?;
    match e.buffer().read(cx).lines().lines.get(r.line)?.kind {
        LineKind::Heading(i) => Some(i),
        _ => None,
    }
}

/// The mark for `dest`, whose target heading is `heading` on view row `row`.
fn mark_for(e: &OrgEditor, row: usize, heading: usize, dest: &DestRef, cx: &App) -> Option<Mark> {
    let h = e.document(cx).outline.headlines.get(heading)?;
    let depth = h.level.saturating_sub(1);
    Some(match dest {
        DestRef::Before(_) => Mark::Line { row, below: false, depth },
        DestRef::After(_) => {
            // Under the last row the target's subtree shows.
            let lines = &e.buffer().read(cx).lines().lines;
            let under = e.view().rows()[row + 1..].iter().take_while(|r| lines[r.line].start < h.subtree_end).count();
            Mark::Line { row: row + under, below: true, depth }
        }
        DestRef::Into(_) | DestRef::FileTop { .. } => Mark::Into { row },
    })
}

impl Workspace {
    /// Where a release on row `row` of `panel` would put the carried heading, and the heading under it.
    fn pane_dest(&self, panel: &Entity<TabPanel>, row: usize, frac: f32, cx: &App) -> Option<(usize, DestRef)> {
        let from = &self.pane_drag.as_ref()?.from;
        let e = panel.read(cx).editor()?.read(cx);
        let heading = heading_on(e, row, cx)?;
        let dest = resolve(from, e.document(cx), e.path(cx)?, heading, frac, Basis::Buffer(e.version(cx)))?;
        Some((heading, dest))
    }

    /// Draws `mark` in `target`'s view and nothing in every other view.
    fn pane_marks(&self, target: Option<EntityId>, mark: Option<Mark>, cx: &mut Context<Self>) {
        for p in self.live(cx) {
            let Some(ed) = p.read(cx).editor().cloned() else { continue };
            let mark = mark.filter(|_| Some(p.entity_id()) == target);
            ed.update(cx, |e, cx| e.set_drop_mark(mark, cx));
        }
    }

    /// A bullet of heading `heading` (an outline index) in `panel` became a drag.
    pub fn pane_drag_start(&mut self, panel: &Entity<TabPanel>, heading: usize, cx: &mut Context<Self>) -> bool {
        self.pane_drag_cancel(cx);
        let Some(path) = panel.read(cx).editor().and_then(|e| e.read(cx).path(cx).cloned()) else { return false };
        self.pane_drag = self.buffer_heading_ref(&path, heading, cx).map(|from| PaneDrag { from, hover: None });
        self.pane_drag.is_some()
    }

    /// The carried heading is over row `row` of `panel`, `frac` of the way down it.
    pub fn pane_hover(&mut self, panel: &Entity<TabPanel>, row: usize, frac: f32, cx: &mut Context<Self>) {
        let Some(d) = self.pane_drag.as_mut() else { return };
        d.hover = Some((panel.entity_id(), row, frac));
        let mark = self.pane_dest(panel, row, frac, cx).and_then(|(heading, dest)| {
            let e = panel.read(cx).editor()?.read(cx);
            mark_for(e, row, heading, &dest, cx)
        });
        self.pane_marks(Some(panel.entity_id()), mark, cx);
    }

    /// Released over row `row` of `panel`. The move engine checks and echoes; a drop on no target does nothing.
    pub fn pane_drop(&mut self, panel: &Entity<TabPanel>, row: usize, cx: &mut Context<Self>) -> Task<MoveOutcome> {
        let hover = self.pane_drag.as_ref().and_then(|d| d.hover).filter(|h| h.0 == panel.entity_id() && h.1 == row);
        let dest = hover.and_then(|(_, _, frac)| self.pane_dest(panel, row, frac, cx));
        let from = self.pane_drag.as_ref().map(|d| d.from.clone());
        self.pane_drag_cancel(cx);
        match (from, dest) {
            (Some(from), Some((_, to))) => self.move_heading(from, to, cx),
            _ => Task::ready(MoveOutcome::Unchanged),
        }
    }

    /// The drag is over: nothing is done and no mark stays.
    pub fn pane_drag_cancel(&mut self, cx: &mut Context<Self>) {
        if self.pane_drag.take().is_some() {
            self.pane_marks(None, None, cx);
        }
    }

    /// Escape: cancels the drag and drops GPUI's own, ghost included. True if one was in flight.
    pub(crate) fn pane_drag_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.pane_drag.is_none() {
            return false;
        }
        self.pane_drag_cancel(cx);
        cx.stop_active_drag(window);
        true
    }
}
