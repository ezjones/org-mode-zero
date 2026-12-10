//! Shift-arrows in Org's `org-shiftup` order (plan 6, Task 10a): a selection selects; a timestamp under
//! the caret changes (`S-↑/↓` the field, `S-←/→` the day); a heading changes its priority (`S-↑/↓`) or its
//! TODO state (`S-←/→`); an item's first line cycles its bullet; anything else selects. Ops go through
//! `apply_op`, so each is one undo step. No motion events.
use crate::editor::{DatePurpose, EditorEvent, OrgEditor};
use gpui_kit::*;
use org_core::{heading_index_at, list_item_at, timestamp_at, DateAnswer, LineContext, OpError, OpResult, PlanKind, TodoHow};

impl OrgEditor {
    fn run_shift_op(&mut self, r: Result<OpResult, OpError>, cx: &mut Context<Self>) {
        match r {
            Ok(op) => {
                self.apply_op(op, Vec::new(), cx);
            }
            Err(e) => self.refuse(e, cx),
        }
    }

    fn on_timestamp(&self, cx: &App) -> bool {
        timestamp_at(self.document(cx), self.point).is_some()
    }

    /// `S-↑` (`up`) and `S-↓`.
    pub(crate) fn shift_vertical(&mut self, up: bool, cx: &mut Context<Self>) {
        let select = |t: &mut Self, cx: &mut Context<Self>| t.shifted_motion(cx, |t, cx| t.vertical(if up { -1 } else { 1 }, cx));
        if self.mark.is_some() {
            return select(self, cx);
        }
        let r = if self.on_timestamp(cx) {
            if !self.outline_writable(cx) {
                return;
            }
            org_core::change_field(self.document(cx), self.point, if up { 1 } else { -1 })
        } else if let LineContext::Heading(i) = self.line_context(cx) {
            if !self.outline_writable(cx) {
                return;
            }
            org_core::priority_step(self.document(cx), i, up)
        } else {
            return select(self, cx);
        };
        self.run_shift_op(r, cx);
    }

    /// `S-←` and `S-→` (`right`).
    pub(crate) fn shift_horizontal(&mut self, right: bool, cx: &mut Context<Self>) {
        let select = |t: &mut Self, cx: &mut Context<Self>| t.shifted_motion(cx, |t, cx| if right { t.right(cx) } else { t.left(cx) });
        if self.mark.is_some() {
            return select(self, cx);
        }
        if self.on_timestamp(cx) {
            if !self.outline_writable(cx) {
                return;
            }
            let r = org_core::shift_day(self.document(cx), self.point, if right { 1 } else { -1 });
            return self.run_shift_op(r, cx);
        }
        match self.line_context(cx) {
            LineContext::Heading(_) => {
                let how = if right { TodoHow::Right } else { TodoHow::Left };
                self.shift_todo(how, cx, |t, cx| if right { t.right(cx) } else { t.left(cx) });
            }
            LineContext::ListItem(_) if self.on_item_first_line(cx) => {
                if !self.outline_writable(cx) {
                    return;
                }
                // org-core has one direction (`C-c -`); `S-←` cycles it too.
                let r = org_core::cycle_bullet(self.document(cx), self.point);
                self.run_shift_op(r, cx);
            }
            _ => select(self, cx),
        }
    }

    fn on_item_first_line(&self, cx: &App) -> bool {
        let Some(lr) = list_item_at(self.document(cx), self.point) else { return false };
        let line = |o: usize| self.document(cx).text[..o.min(self.document(cx).text.len())].rfind('\n').map_or(0, |i| i + 1);
        line(lr.items[lr.index].range.start) == line(self.point)
    }

    /// `C-c .`, `C-c !`, `C-c C-s`, `C-c C-d`: ask the app for a date. A stamp under the caret is edited by
    /// the answer (the app reads it with `timestamp_at(at)` for its default).
    pub(crate) fn ask_date(&mut self, purpose: DatePurpose, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        if matches!(purpose, DatePurpose::Schedule | DatePurpose::Deadline)
            && heading_index_at(&self.document(cx).outline, self.point).is_none()
        {
            return self.refuse(OpError::NotOnHeading, cx);
        }
        self.ask_at = self.point;
        cx.emit(EditorEvent::AskDate { purpose, version: self.version(cx), at: self.point });
    }

    pub(crate) fn stale(&self, version: u64, cx: &mut Context<Self>) -> bool {
        if version == self.version(cx) {
            return false;
        }
        self.say("Buffer changed while the prompt was open", cx);
        true
    }

    /// The app's answer to `AskDate`; `version` is the one the ask carried.
    pub fn apply_date(&mut self, ans: DateAnswer, purpose: DatePurpose, version: u64, cx: &mut Context<Self>) {
        if self.stale(version, cx) || !self.outline_writable(cx) {
            return;
        }
        let at = self.ask_at.min(self.document(cx).text.len());
        let r = match purpose {
            DatePurpose::Insert { active } => Ok(org_core::insert_timestamp(self.document(cx), at, &ans, active)),
            DatePurpose::Schedule | DatePurpose::Deadline => {
                let kind = if purpose == DatePurpose::Schedule { PlanKind::Scheduled } else { PlanKind::Deadline };
                org_core::set_planning(self.document(cx), heading_index_at(&self.document(cx).outline, at), at, kind, Some(&ans))
            }
        };
        self.run_shift_op(r, cx);
    }

    fn remove_planning(&mut self, kind: PlanKind, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        let h = heading_index_at(&self.document(cx).outline, self.point);
        let r = org_core::set_planning(self.document(cx), h, self.point, kind, None);
        self.run_shift_op(r, cx);
    }

    /// `org-remove-schedule`: at once.
    pub fn remove_schedule(&mut self, cx: &mut Context<Self>) {
        self.remove_planning(PlanKind::Scheduled, cx);
    }

    /// `org-remove-deadline`: at once.
    pub fn remove_deadline(&mut self, cx: &mut Context<Self>) {
        self.remove_planning(PlanKind::Deadline, cx);
    }

    /// `C-c ,`: ask for a priority letter for the heading owning the caret.
    pub(crate) fn ask_priority(&mut self, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        match heading_index_at(&self.document(cx).outline, self.point) {
            Some(heading) => cx.emit(EditorEvent::AskPriority { heading, version: self.version(cx) }),
            None => self.refuse(OpError::NotOnHeading, cx),
        }
    }

    /// The app's answer to `AskPriority`: a letter, or a space to remove the cookie.
    pub fn apply_priority(&mut self, letter: char, version: u64, cx: &mut Context<Self>) {
        if self.stale(version, cx) || !self.outline_writable(cx) {
            return;
        }
        let Some(heading) = heading_index_at(&self.document(cx).outline, self.point) else {
            return self.refuse(OpError::NotOnHeading, cx);
        };
        match org_core::set_priority(self.document(cx), heading, Some(letter)) {
            Err(OpError::NoSuchPriority { highest, lowest }) => {
                self.say(&format!("Priority must be between `{highest}' and `{lowest}'"), cx)
            }
            r => self.run_shift_op(r, cx),
        }
    }
}
