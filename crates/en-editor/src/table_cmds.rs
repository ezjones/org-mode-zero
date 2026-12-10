//! Table commands (plan 6, Task 12): cell motion, rows, columns, rules and making a table. Every op is an
//! `OpResult` from org-core applied by `apply_op` (one undo step); an op that changed a row emits one
//! `TableRealigned`. Dispatch is by command id (the callers in `outline.rs`, `input.rs`, `editor.rs`,
//! `list_cmds.rs`), never by key.
use crate::editor::{EditorEvent, OrgEditor};
use crate::motion::MotionEvent;
use gpui_kit::*;
use org_core::{LineContext, OpError, OpResult, Splice};

/// Byte offsets, in the text after `splices`, of the starts of the first and last changed lines.
/// `None` when there is nothing to change.
fn changed_line_starts(text: &str, splices: &[Splice]) -> Option<(usize, usize)> {
    let mut sp: Vec<&Splice> = splices.iter().collect();
    sp.sort_by_key(|s| (s.from, s.to));
    let (first, last) = (sp.first()?, sp.last()?);
    let ws = text[..first.from].rfind('\n').map_or(0, |i| i + 1);
    let max_to = sp.iter().map(|s| s.to).max()?;
    let we = text[max_to..].find('\n').map_or(text.len(), |i| max_to + i + 1);
    // The window after the splices, and each splice's span in it.
    let mut out = String::new();
    let mut spans = Vec::with_capacity(sp.len());
    let mut cursor = ws;
    for s in &sp {
        out.push_str(&text[cursor..s.from]);
        let nf = out.len();
        out.push_str(&s.insert);
        spans.push((nf, out.len()));
        cursor = s.to;
    }
    out.push_str(&text[cursor.min(we)..we]);
    let line_start = |x: usize| out.as_bytes()[..x.min(out.len())].iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let (nf, ne) = spans[0];
    let lead = if last.insert.is_empty() && sp.len() == 1 { 0 } else { newline_len(&sp[0].insert) };
    let p = if ne > nf + lead { nf + lead } else { nf };
    let (lf, le) = spans[spans.len() - 1];
    let q = if le > lf { le - 1 } else { lf };
    Some((ws + line_start(p), ws + line_start(q)))
}

fn newline_len(insert: &str) -> usize {
    if insert.starts_with("\r\n") {
        2
    } else {
        usize::from(insert.starts_with('\n'))
    }
}

impl OrgEditor {
    fn on_table_row(&self, cx: &App) -> bool {
        matches!(self.line_context(cx), LineContext::TableRow)
    }

    /// Apply a table op: the caret moves even when no byte changes; one `TableRealigned` when a row did.
    fn run_table(&mut self, r: Result<OpResult, OpError>, realign_event: bool, cx: &mut Context<Self>) {
        let op = match r {
            Ok(op) => op,
            Err(e) => return self.refuse(e, cx),
        };
        if op.splices.is_empty() {
            return self.set_point(op.caret, cx);
        }
        let mut events = Vec::new();
        if let (true, Some(file), Some((first_row, last_row))) =
            (realign_event, self.path(cx), changed_line_starts(&self.document(cx).text, &op.splices))
        {
            events.push(MotionEvent::TableRealigned { file: file.clone(), first_row, last_row });
        }
        self.apply_op(op, events, cx);
    }

    /// Tab / S-Tab in a table row. False (nothing done) when the caret is not in a table or the buffer is read-only.
    pub(crate) fn table_cell(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        if self.read_only(cx) || !self.on_table_row(cx) {
            return false;
        }
        let r = org_core::next_cell(self.document(cx), self.point, back);
        self.run_table(r, true, cx);
        true
    }

    /// RET in a table row: realign and go to the next row. False when plain RET applies.
    pub(crate) fn table_ret(&mut self, cx: &mut Context<Self>) -> bool {
        if self.read_only(cx) || self.marked.is_some() || self.selection().is_some() || !self.on_table_row(cx) {
            return false;
        }
        let r = org_core::next_row(self.document(cx), self.point);
        self.run_table(r, true, cx);
        true
    }

    /// `C-c C-c` in a table: realign.
    pub(crate) fn table_realign(&mut self, cx: &mut Context<Self>) {
        let r = org_core::realign(self.document(cx), self.point);
        self.run_table(r, true, cx);
    }

    /// `C-c -` in a table: a rule below the row.
    pub(crate) fn table_hline(&mut self, cx: &mut Context<Self>) {
        let r = org_core::insert_hline(self.document(cx), self.point, false);
        self.run_table(r, true, cx);
    }

    /// `C-c M-RET`: a rule below the row, then the first cell of the row after it.
    pub(crate) fn table_hline_move(&mut self, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        let r = org_core::insert_hline(self.document(cx), self.point, true);
        self.run_table(r, true, cx);
    }

    /// `M-↑/↓` (`move_subtree_up/down`) on a table row.
    pub(crate) fn table_move_row(&mut self, up: bool, cx: &mut Context<Self>) {
        let r = org_core::move_row(self.document(cx), self.point, up);
        self.run_table(r, true, cx);
    }

    /// `M-←/→` (`promote`/`demote`): move the column left or right.
    pub(crate) fn table_move_column(&mut self, left: bool, cx: &mut Context<Self>) {
        let r = org_core::move_column(self.document(cx), self.point, left);
        self.run_table(r, true, cx);
    }

    /// `M-S-←` (`promote_subtree`) deletes the column, `M-S-→` (`demote_subtree`) inserts one left of it.
    pub(crate) fn table_column(&mut self, insert: bool, cx: &mut Context<Self>) {
        let r = if insert { org_core::insert_column(self.document(cx), self.point) } else { org_core::delete_column(self.document(cx), self.point) };
        self.run_table(r, true, cx);
    }

    /// `M-S-↑` deletes the row, `M-S-↓` inserts one above; anywhere else `Not in a table`.
    pub(crate) fn shift_meta(&mut self, delete: bool, cx: &mut Context<Self>) {
        if !self.on_table_row(cx) {
            return self.refuse(OpError::NotInTable, cx);
        }
        if !self.outline_writable(cx) {
            return;
        }
        let r = if delete { org_core::delete_row(self.document(cx), self.point) } else { org_core::insert_row(self.document(cx), self.point, false) };
        self.run_table(r, true, cx);
    }

    /// `C-c |`: the region becomes a table; without one the app is asked for a size.
    pub(crate) fn table_create(&mut self, cx: &mut Context<Self>) {
        if !self.outline_writable(cx) {
            return;
        }
        if let Some(region) = self.selection() {
            let r = org_core::create_table(self.document(cx), self.point, None, Some(region));
            return self.run_table(r, true, cx);
        }
        self.ask_at = self.point;
        cx.emit(EditorEvent::AskTableSize { version: self.version(cx), at: self.point });
    }

    /// The app's answer to `AskTableSize`: a `cols` x `rows` table where the ask was made.
    pub fn apply_table_size(&mut self, cols: usize, rows: usize, version: u64, cx: &mut Context<Self>) {
        if self.stale(version, cx) || !self.outline_writable(cx) {
            return;
        }
        let at = self.ask_at.min(self.document(cx).text.len());
        let r = org_core::create_table(self.document(cx), at, Some((cols, rows)), None);
        self.run_table(r, false, cx);
    }
}
