//! Outline commands: promote, demote, move and insert a heading, one undo step each (plan 5, Task 8).
use crate::edit::EditKind;
use crate::editor::{EditorEvent, OrgEditor};
use gpui_kit::*;
use org_core::{heading_index_at, map_offset, Dest, LineContext, MoveOp, OpError, OpResult};
use org_view::Local;

const BOUNDARY: &str = "Cannot move past superior level or boundary";

impl OrgEditor {
    pub(crate) fn say(&self, m: &str, cx: &mut Context<Self>) {
        cx.emit(EditorEvent::Message(m.into()));
    }

    pub(crate) fn refuse(&self, e: OpError, cx: &mut Context<Self>) {
        self.say(e.message(), cx);
    }

    /// Fold the headings `heads` (an arriving subtree is shown folded).
    pub fn fold_heads(&mut self, heads: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let n = heads.len();
        if n == 0 {
            return;
        }
        let folds = vec![org_view::HeadFold { local: Local::Folded }; n];
        let ch = self.view.set_head_folds(self.document(cx), self.lines(cx), &[(heads.start, folds)]);
        self.finish_rows(ch, cx);
    }

    /// Patch the list after a fold rebuild and keep the point on a visible row.
    fn finish_rows(&mut self, ch: org_view::RowsChange, cx: &mut Context<Self>) {
        self.fold_rebuilds += 1;
        self.list.splice(ch.old, ch.new_len);
        let p = self.view.visible_point(self.lines(cx), self.point);
        self.move_to(p, cx);
        cx.emit(EditorEvent::ViewChanged);
    }

    /// Heading `idx` when the point is on its headline.
    fn outline_head(&self, cx: &App) -> Option<usize> {
        let idx = heading_index_at(&self.document(cx).outline, self.point)?;
        let h = &self.document(cx).outline.headlines[idx];
        (self.point >= h.line_start && self.point <= h.line_end).then_some(idx)
    }

    /// Whether an op may run: not read-only (plan 4's message).
    pub(crate) fn outline_writable(&mut self, cx: &mut Context<Self>) -> bool {
        if self.read_only(cx) {
            self.say("Buffer is read-only", cx);
            return false;
        }
        true
    }

    /// Whether `op` stays inside the narrowed range (always true when not narrowed).
    fn inside_narrowing(&self, op: &OpResult, cx: &App) -> bool {
        op.splices.iter().all(|s| self.splice_inside_narrowing(s, cx))
    }

    /// Whether one splice stays inside the narrowed range (always true when not narrowed).
    pub(crate) fn splice_inside_narrowing(&self, s: &org_core::Splice, cx: &App) -> bool {
        let Some(range) = self.view.narrowed() else { return true };
        let root_level = self.view.narrow_root().and_then(|r| self.document(cx).outline.headlines.get(r)).map_or(0, |h| h.level);
        if s.from < range.start || s.to > range.end {
            return false;
        }
        if s.from == range.end && s.to == range.end {
            let stars = s.insert.trim_start_matches(['\r', '\n']).chars().take_while(|&c| c == '*').count();
            if stars > 0 && stars <= root_level {
                return false;
            }
        }
        true
    }

    /// Apply a move op as one undo step, carrying each moved heading's fold state. Refused (false)
    /// when it reaches outside a narrowing.
    pub fn apply_moved(&mut self, m: MoveOp, cx: &mut Context<Self>) -> bool {
        if self.read_only(cx) {
            self.say("Buffer is read-only", cx);
            return false;
        }
        if !self.inside_narrowing(&m.op, cx) {
            self.say(BOUNDARY, cx);
            return false;
        }
        let carried: Vec<_> = m.moved.iter().map(|mv| (mv.to, self.view.head_folds(mv.from.clone()))).collect();
        let point = self.point;
        self.last_move = None;
        // For the motion event: where the moved heading was, and where it will be.
        let new_index = m.moved.first().map(|mv| mv.to);
        let old = m.moved.first().and_then(|mv| self.document(cx).outline.headlines.get(mv.from.start)).map_or(m.op.caret, |h| h.line_start);
        let old = (old, self.view.row_of_point(self.lines(cx), old));
        let new_start = m.op.caret;
        let changed = !m.op.splices.is_empty();
        let caret = if m.moved.is_empty() {
            map_offset(&m.op.splices, point)
        } else {
            // The moved text carries the point: it keeps its offset from the heading's line start.
            let start = heading_index_at(&self.document(cx).outline, point).map_or(point, |i| self.document(cx).outline.headlines[i].line_start);
            m.op.caret + point.saturating_sub(start)
        };
        if !self.apply_carrying(m.op.splices, caret, EditKind::Op, m.moved, cx) {
            return false;
        }
        if !carried.is_empty() {
            let ch = self.view.set_head_folds(self.document(cx), self.lines(cx), &carried);
            self.finish_rows(ch, cx);
        }
        if changed {
            let to = new_index.and_then(|i| self.document(cx).outline.headlines.get(i)).map_or(new_start, |h| h.line_start);
            self.last_move = Some((old, to));
        }
        cx.emit(EditorEvent::OutlineChanged);
        true
    }

    /// Emits `HeadingMoved` for the move `apply_moved` just made, and lets its rows slide. Move,
    /// refile and `M-↑/↓` on a heading call it after a successful `apply_moved`.
    pub fn announce_move(&mut self, cx: &mut Context<Self>) {
        if let Some((from, to)) = self.last_move.take() {
            self.heading_moved(Some(from), to, cx);
        }
    }

    /// Applies the insert of a subtree arriving from another file as one `Arrival` step. Undoing it puts the
    /// removed text on the kill ring and the clipboard and echoes `note`. Refused (false) when read-only.
    pub fn apply_arrival(&mut self, op: OpResult, note: String, cx: &mut Context<Self>) -> bool {
        let at = op.caret;
        if !self.apply(op.splices, op.caret, EditKind::Arrival, cx) {
            return false;
        }
        self.buffer.update(cx, |b, _| b.set_note(note));
        if let Some(to) = heading_index_at(&self.document(cx).outline, at).map(|i| self.document(cx).outline.headlines[i].line_start) {
            self.heading_moved(None, to, cx);
        }
        true
    }

    /// Apply a re-level op: the point keeps its place in the text; fold state stays.
    fn apply_relevel(&mut self, op: OpResult, cx: &mut Context<Self>) {
        if !self.inside_narrowing(&op, cx) {
            self.say(BOUNDARY, cx);
            return;
        }
        // Like Emacs' `save-excursion`, a point at the line start stays before the added stars.
        let p = self.point;
        let caret = if op.splices.iter().any(|s| s.from == p && s.to == p) { p } else { map_offset(&op.splices, p) };
        if self.apply(op.splices, caret, EditKind::Op, cx) {
            cx.emit(EditorEvent::OutlineChanged);
        }
    }

    fn relevel(&mut self, cx: &mut Context<Self>, fallback: Option<bool>, (out, subtree): (bool, bool), f: fn(&org_core::Document, usize) -> Result<OpResult, OpError>) {
        if !self.outline_writable(cx) {
            return;
        }
        if matches!(self.line_context(cx), LineContext::ListItem(_)) {
            return self.indent_list_item(subtree, out, cx);
        }
        if matches!(self.line_context(cx), LineContext::TableRow) {
            // Plan 6's dispatch table: M-←/→ move the column, M-S-←/→ delete / insert one.
            return if subtree { self.table_column(!out, cx) } else { self.table_move_column(out, cx) };
        }
        if let (Some(left), None) = (fallback, self.outline_head(cx)) {
            // Org's fallback on a body line: word motion.
            return if left { self.word_left(cx) } else { self.word_right(cx) };
        }
        if self.outline_head(cx).is_none() {
            return self.refuse(OpError::NotOnHeading, cx);
        }
        match f(self.document(cx), self.point) {
            Ok(op) => self.apply_relevel(op, cx),
            Err(e) => self.refuse(e, cx),
        }
    }

    pub(crate) fn promote(&mut self, cx: &mut Context<Self>) {
        self.relevel(cx, Some(true), (true, false), org_core::promote);
    }

    pub(crate) fn demote(&mut self, cx: &mut Context<Self>) {
        self.relevel(cx, Some(false), (false, false), org_core::demote);
    }

    pub(crate) fn promote_subtree(&mut self, cx: &mut Context<Self>) {
        self.relevel(cx, None, (true, true), org_core::promote_subtree);
    }

    pub(crate) fn demote_subtree(&mut self, cx: &mut Context<Self>) {
        self.relevel(cx, None, (false, true), org_core::demote_subtree);
    }

    fn move_subtree(&mut self, up: bool, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        if matches!(self.line_context(cx), LineContext::ListItem(_)) {
            return self.move_list_item(!up, cx);
        }
        if matches!(self.line_context(cx), LineContext::TableRow) {
            return self.table_move_row(up, cx);
        }
        let Some(idx) = self.outline_head(cx) else { return self.refuse(OpError::NotOnHeading, cx) };
        let h = &self.document(cx).outline.headlines[idx];
        let dest = if up { h.prev_sibling.map(Dest::Before) } else { h.next_sibling.map(Dest::After) };
        let Some(dest) = dest else { return self.refuse(OpError::NoSibling, cx) };
        match org_core::move_to(self.document(cx), idx, dest) {
            Ok(m) => {
                if self.apply_moved(m, cx) {
                    self.announce_move(cx);
                }
            }
            Err(e) => self.refuse(e, cx),
        }
    }

    pub(crate) fn move_subtree_up(&mut self, cx: &mut Context<Self>) {
        self.move_subtree(true, cx);
    }

    pub(crate) fn move_subtree_down(&mut self, cx: &mut Context<Self>) {
        self.move_subtree(false, cx);
    }

    fn insert_new(&mut self, todo: bool, items: bool, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        // Question 1's default: `C-RET` / `C-S-RET` on a list item make an item (`C-c RET` and M-x have their own command).
        if items && matches!(self.line_context(cx), LineContext::ListItem(_)) {
            return self.insert_list_item(todo, cx);
        }
        let op = if todo {
            match org_core::insert_todo_heading(self.document(cx), self.point) {
                Ok(op) => op,
                Err(e) => return self.refuse(e, cx),
            }
        } else {
            org_core::insert_heading(self.document(cx), self.point)
        };
        if !self.inside_narrowing(&op, cx) {
            return self.say(BOUNDARY, cx);
        }
        if self.apply(op.splices, op.caret, EditKind::Op, cx) {
            // The new heading's row must be visible.
            if let Some(ch) = self.view.reveal(self.document(cx), self.lines(cx), self.point) {
                self.list.splice(ch.old, ch.new_len);
                cx.emit(EditorEvent::ViewChanged);
            }
            cx.emit(EditorEvent::OutlineChanged);
        }
    }

    pub(crate) fn insert_heading(&mut self, cx: &mut Context<Self>) {
        self.insert_new(false, true, cx);
    }

    /// `C-c RET` / M-x `org-insert-heading-respect-content`: always a heading, never an item.
    pub(crate) fn insert_heading_always(&mut self, cx: &mut Context<Self>) {
        self.insert_new(false, false, cx);
    }

    pub(crate) fn insert_todo_heading(&mut self, cx: &mut Context<Self>) {
        self.insert_new(true, true, cx);
    }
}

impl OrgEditor {
    /// `org-refile`: ask the app for a target for the heading owning the point.
    pub(crate) fn refile(&mut self, cx: &mut Context<Self>) {
        if self.role() == crate::role::Role::Capture {
            return cx.emit(EditorEvent::CaptureRefile);
        }
        if !self.outline_writable(cx) {
            return;
        }
        match heading_index_at(&self.document(cx).outline, self.point) {
            Some(heading) => cx.emit(EditorEvent::Refile { heading }),
            None => self.say("Not on a heading", cx),
        }
    }
}

impl OrgEditor {
    /// The target text of the link at raw `offset`: the link's path bytes, or a bare URL's whole text.
    fn link_target_at(&mut self, offset: usize, cx: &App) -> Option<String> {
        let o = self.styler.link_at(self.document(cx), self.lines(cx), offset)?;
        let r = o.target.unwrap_or(o.raw);
        self.document(cx).text.get(r).map(str::to_string)
    }

    /// The mouse is on raw `offset` (`None`: on no text). Emits `LinkHover` only when the link under it changes;
    /// `anchor` places the link that starts at the offset it is given.
    pub fn hover_link_at(&mut self, offset: Option<usize>, anchor: impl FnOnce(usize) -> Point<Pixels>, cx: &mut Context<Self>) {
        if offset.is_some_and(|o| self.hover_link.as_ref().is_some_and(|r| r.contains(&o))) {
            return;
        }
        let (doc, lines) = (self.document(cx), self.lines(cx));
        let link = offset.and_then(|o| self.styler.link_at(doc, lines, o)).map(|o| o.raw);
        let Some(raw) = link else { return self.drop_link_hover(cx) };
        let Some(target) = self.link_target_at(raw.start, cx) else { return self.drop_link_hover(cx) };
        let anchor = anchor(raw.start);
        self.hover_link = Some(raw);
        cx.emit(EditorEvent::LinkHover { target: Some(target), anchor });
    }

    /// No link is hovered any more; says so only if one was. The next move over a link reports it again.
    pub(crate) fn drop_link_hover(&mut self, cx: &mut Context<Self>) {
        if self.hover_link.take().is_some() {
            cx.emit(EditorEvent::LinkHover { target: None, anchor: Point::default() });
        }
    }

    /// Like `drop_link_hover` without the event: for a host that has dismissed the card itself.
    pub fn forget_link_hover(&mut self) {
        self.hover_link = None;
    }

    /// Emits `FollowLink` for a link at `offset`; false when there is none. Moves nothing.
    pub(crate) fn follow_link_at(&mut self, offset: usize, cx: &mut Context<Self>) -> bool {
        match self.link_target_at(offset, cx) {
            Some(target) => {
                cx.emit(EditorEvent::FollowLink { target });
                true
            }
            None => false,
        }
    }

    /// `org-open-at-point`: follow the link at the point.
    pub(crate) fn follow_link(&mut self, cx: &mut Context<Self>) {
        if !self.follow_link_at(self.point, cx) {
            self.say("No link found", cx);
        }
    }
}
