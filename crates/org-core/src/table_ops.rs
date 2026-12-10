//! Org table commands that move through, add or remove rows: `TAB`, `S-TAB`, `RET`,
//! `org-table-insert-row`, `org-table-kill-row`, `org-table-insert-hline` and
//! `org-table-hline-and-move`, matched to Emacs 30.2 (`tools/org-golden-table.el`).
//!
//! Each op returns `Splice`s over the table's own lines and the caret Org leaves point at. Only the
//! table's lines are scanned. Rows that are realigned get one splice each, and only when their text
//! changes; added rows end in the file's line ending, the other lines keep theirs.
use crate::display_width;
use crate::document::Document;
use crate::settings::Defaults;
use crate::drawer::line_bounds;
use crate::ops::splice::{OpError, OpResult, Splice, apply_splices};
use crate::table::{Table, realign, table_at};

/// `offset` moved back to the nearest char boundary (and into the text).
pub(crate) fn floor_boundary(text: &str, offset: usize) -> usize {
    let mut o = offset.min(text.len());
    while !text.is_char_boundary(o) {
        o -= 1;
    }
    o
}

/// A row's line in the original text.
struct Line {
    /// Line start, first non-blank byte, content end and next line start.
    ls: usize,
    p: usize,
    ce: usize,
    nx: usize,
}

/// A row of the table as it will be: its content (indentation included, no line ending) and its
/// line ending; `src` is the original row it comes from.
struct Row {
    content: String,
    eol: String,
    src: Option<usize>,
}

struct Work<'a> {
    text: &'a str,
    nl: &'static str,
    tb: Table,
    lines: Vec<Line>,
    /// The row the offset is on.
    cur: usize,
    rows: Vec<Row>,
    /// Row and byte column in `rows`.
    caret: (usize, usize),
}

const WS: [char; 2] = [' ', '\t'];

fn indent_end(s: &str) -> usize {
    s.len() - s.trim_start_matches(WS).len()
}

fn is_rule(content: &str) -> bool {
    content[indent_end(content)..].starts_with("|-")
}

/// Byte after the `j`th pipe, and one more for the space Org skips.
fn field_start(content: &str, j: usize) -> Option<usize> {
    let (i, _) = content.match_indices('|').nth(j)?;
    Some(i + 1 + usize::from(content[i + 1..].starts_with(' ')))
}

/// A row of empty cells as wide as the cells (or the columns of a rule) of `like`, which starts at its
/// first pipe.
fn empty_row(like: &str) -> String {
    if like.starts_with("|-") {
        return like.chars().map(|c| if c == '|' || c == '+' { '|' } else { ' ' }).collect();
    }
    let mut out = String::with_capacity(like.len());
    for (i, seg) in like.split('|').enumerate() {
        if i > 0 {
            out.push('|');
        }
        out.extend(std::iter::repeat_n(' ', display_width(seg)));
    }
    out
}

/// The rule under a row that starts at its first pipe: a rule is kept, cells give dashes as wide as
/// each cell (at least one), joined by `+`.
fn rule_like(like: &str) -> String {
    let like = like.trim_end_matches(WS);
    if like.starts_with("|-") {
        return like.to_string();
    }
    let mut segs: Vec<&str> = like.split('|').skip(1).collect();
    if segs.last().is_some_and(|s| s.trim_matches(WS).is_empty()) {
        segs.pop();
    }
    let body: Vec<String> = segs.iter().map(|s| "-".repeat(display_width(s).max(1))).collect();
    format!("|{}|", body.join("+"))
}

impl<'a> Work<'a> {
    fn new(doc: &'a Document, offset: usize) -> Result<Work<'a>, OpError> {
        let text = doc.text.as_str();
        let tb = table_at(doc, offset).ok_or(OpError::NotInTable)?;
        let mut lines = Vec::with_capacity(tb.rows.len());
        let mut pos = tb.range.start;
        while pos < tb.range.end && lines.len() < tb.rows.len() {
            let (ce, nx) = line_bounds(text, pos);
            let p = ce - text[pos..ce].trim_start_matches(WS).len();
            lines.push(Line { ls: pos, p, ce, nx });
            pos = nx;
        }
        let o = offset.clamp(tb.range.start, tb.range.end);
        let cur = lines.iter().position(|l| o < l.nx).unwrap_or(lines.len() - 1);
        let mut w = Work { text, nl: doc.newline(), tb, lines, cur, rows: Vec::new(), caret: (0, 0) };
        w.rows = w.rows_of(&text[w.tb.range.clone()]);
        let rel = o - w.tb.range.start;
        w.caret = w.place(rel);
        Ok(w)
    }

    /// The table's lines of `region` (which has as many lines as the table).
    fn rows_of(&self, region: &str) -> Vec<Row> {
        let mut rows = Vec::with_capacity(self.lines.len());
        let mut pos = 0;
        for i in 0..self.lines.len() {
            let (ce, nx) = line_bounds(region, pos);
            rows.push(Row { content: region[pos..ce].to_string(), eol: region[ce..nx].to_string(), src: Some(i) });
            pos = nx;
        }
        rows
    }

    /// Row and column of the byte `rel` into the rows' text.
    fn place(&self, rel: usize) -> (usize, usize) {
        let mut start = 0;
        for (i, r) in self.rows.iter().enumerate() {
            if rel <= start + r.content.len() || i + 1 == self.rows.len() {
                return (i, rel.saturating_sub(start).min(r.content.len()));
            }
            start += r.content.len() + r.eol.len();
        }
        (0, 0)
    }

    /// Realigns the rows as `realign` does (one table walk), leaving the caret where Org puts it.
    fn align(&mut self, doc: &Document, offset: usize) -> Result<(), OpError> {
        let ra = realign(doc, offset)?;
        let base = self.tb.range.start;
        let shifted: Vec<Splice> = ra
            .splices
            .iter()
            .map(|s| Splice { from: s.from - base, to: s.to - base, insert: s.insert.clone() })
            .collect();
        let region = apply_splices(&self.text[self.tb.range.clone()], &shifted);
        self.rows = self.rows_of(&region);
        self.caret = self.place(ra.caret - base);
        Ok(())
    }

    /// Realigns the rows as they are now (a table made of just these lines), keeping their count.
    fn align_rows(&mut self) -> Result<(), OpError> {
        let region: String = self.rows.iter().map(|r| format!("{}{}", r.content, r.eol)).collect();
        let mini = Document::parse(region.clone(), &Defaults::default());
        let ra = realign(&mini, 0)?;
        self.rows = self.rows_of(&apply_splices(&region, &ra.splices));
        Ok(())
    }

    fn indent(&self, row: usize) -> &str {
        let c = &self.rows[row].content;
        &c[..indent_end(c)]
    }

    /// Inserts an empty row (as wide as the table's columns) at `idx`; returns its caret, the start of
    /// its first cell.
    fn add_empty(&mut self, idx: usize, indent_of: usize) -> (usize, usize) {
        let like = self.rows.iter().find(|r| !is_rule(&r.content)).unwrap_or(&self.rows[0]);
        let like = &like.content[indent_end(&like.content)..];
        let content = format!("{}{}", self.indent(indent_of), empty_row(like));
        let caret = field_start(&content, 0).unwrap_or(content.len());
        self.insert(idx, content);
        (idx, caret)
    }

    fn insert(&mut self, idx: usize, content: String) {
        if idx == self.rows.len() {
            if let Some(last) = self.rows.last_mut() {
                if last.eol.is_empty() {
                    last.eol = self.nl.to_string();
                }
            }
        }
        self.rows.insert(idx, Row { content, eol: self.nl.to_string(), src: None });
    }

    fn done(self, caret: (usize, usize)) -> OpResult {
        let before: usize = self.rows[..caret.0].iter().map(|r| r.content.len() + r.eol.len()).sum();
        let caret = self.tb.range.start + before + caret.1;
        let mut splices = Vec::new();
        let mut i = 0;
        while i < self.rows.len() {
            if let Some(j) = self.rows[i].src {
                let l = &self.lines[j];
                // A row that moved brings its own indentation along.
                let ind = &self.text[l.ls..l.p];
                let content = &self.rows[i].content;
                let (from, new) = match content.strip_prefix(ind) {
                    Some(rest) => (l.p, rest),
                    None => (l.ls, content.as_str()),
                };
                if new != &self.text[from..l.ce] {
                    splices.push(Splice { from, to: l.ce, insert: new.to_string() });
                }
                i += 1;
                continue;
            }
            let mut ins = String::new();
            let mut k = i;
            while k < self.rows.len() && self.rows[k].src.is_none() {
                ins.push_str(&self.rows[k].content);
                ins.push_str(&self.rows[k].eol);
                k += 1;
            }
            let at = match self.rows.get(k).and_then(|r| r.src) {
                Some(j) => self.lines[j].ls,
                None => {
                    let last = self.lines.last().unwrap();
                    if last.nx == last.ce {
                        ins.insert_str(0, self.nl);
                        last.ce
                    } else {
                        last.nx
                    }
                }
            };
            splices.push(Splice { from: at, to: at, insert: ins });
            i = k;
        }
        OpResult { splices, caret }
    }
}

/// Position after the first pipe at or after `(r, c)`, across the following rows.
fn pipe_from(rows: &[Row], r: usize, c: usize) -> Option<(usize, usize)> {
    if let Some(i) = rows[r].content[c..].find('|') {
        return Some((r, c + i));
    }
    rows.iter().enumerate().skip(r + 1).find_map(|(k, row)| row.content.find('|').map(|i| (k, i)))
}

/// `org-table-next-field` on realigned rows, from the caret; may add a row.
fn forward(w: &mut Work) -> (usize, usize) {
    let (r, mut c) = w.caret;
    if is_rule(&w.rows[r].content) {
        c = w.rows[r].content.len();
    }
    let blank = |s: &str| s.trim_matches(WS).is_empty();
    let Some((mut r1, q)) = pipe_from(&w.rows, r, c) else {
        return w.add_empty(r + 1, r);
    };
    let mut pos = q + 1;
    if blank(&w.rows[r1].content[pos..]) {
        match pipe_from(&w.rows, r1, pos) {
            Some((r2, q2)) => (r1, pos) = (r2, q2 + 1),
            None => return w.add_empty(r1 + 1, r1),
        }
    }
    if w.rows[r1].content[pos..].starts_with('-') {
        // org-table-tab-jumps-over-hlines: the next row whose first cell does not start with `-`.
        let found = (r1 + 1..w.rows.len()).find_map(|k| {
            let s = &w.rows[k].content;
            let after = &s[indent_end(s) + 1..];
            let ok = match after.chars().next() {
                Some(ch) => ch != '-',
                None => !w.rows[k].eol.is_empty(),
            };
            ok.then_some((k, indent_end(s) + 1))
        });
        if let Some(f) = found {
            (r1, pos) = f;
        }
    }
    if w.rows[r1].content[pos..].starts_with('-') {
        // Only rules follow: a row goes below the line before.
        let above = r1.saturating_sub(1);
        return w.add_empty(above + 1, above);
    }
    if w.rows[r1].content[pos..].starts_with(' ') {
        pos += 1;
    }
    (r1, pos)
}

/// `org-table-previous-field` on realigned rows.
fn backward(w: &Work) -> Result<(usize, usize), OpError> {
    let (r, c) = w.caret;
    let content = &w.rows[r].content;
    let k = if is_rule(content) { 0 } else { content[..c].matches('|').count() };
    if k >= 2 {
        return Ok((r, field_start(content, k - 2).unwrap_or(c)));
    }
    for q in (0..r).rev() {
        let s = &w.rows[q].content;
        let pipes = s.matches('|').count();
        if !is_rule(s) && pipes >= 2 {
            return Ok((q, field_start(s, pipes - 2).unwrap()));
        }
    }
    Err(OpError::NoPreviousField)
}

/// `TAB` (`back` false) and `S-TAB`: realign the table and go to the next (previous) cell. `TAB`
/// past the last cell adds a row, and a `TAB` that would land on a rule jumps to the next data row.
pub fn next_cell(doc: &Document, offset: usize, back: bool) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let mut w = Work::new(doc, offset)?;
    w.align(doc, offset)?;
    let caret = if back { backward(&w)? } else { forward(&mut w) };
    Ok(w.done(caret))
}

/// `RET` in a table: realign and go to the same column of the next row (a new row if a rule or the
/// end follows). Before the first pipe or after the last one it splits the line instead.
pub fn next_row(doc: &Document, offset: usize) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let mut w = Work::new(doc, offset)?;
    let l = &w.lines[w.cur];
    let o = offset.clamp(l.ls, l.ce);
    if w.text[o..l.ce].trim_matches(WS).is_empty() || w.text[l.ls..o].trim_matches(WS).is_empty() {
        let nl = w.nl;
        return Ok(OpResult { splices: vec![Splice { from: o, to: o, insert: nl.to_string() }], caret: o + nl.len() });
    }
    let col = w.text[l.ls..o].matches('|').count().max(1);
    w.align(doc, offset)?;
    let r = w.cur;
    let target = if r + 1 < w.rows.len() && !is_rule(&w.rows[r + 1].content) {
        r + 1
    } else {
        w.add_empty(r + 1, r).0
    };
    let s = &w.rows[target].content;
    let j = (col - 1).min(s.matches('|').count().saturating_sub(2));
    let at = field_start(s, j).unwrap_or(s.len());
    Ok(w.done((target, at)))
}

/// `org-table-insert-row`: realign and add an empty row above (`below` false) or below the row the
/// offset is on; the caret goes to its first cell.
pub fn insert_row(doc: &Document, offset: usize, below: bool) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let mut w = Work::new(doc, offset)?;
    w.align(doc, offset)?;
    let r = w.cur;
    let caret = w.add_empty(r + usize::from(below), r);
    Ok(w.done(caret))
}

/// `org-table-kill-row`: removes the row's whole line (a rule too). Nothing is realigned. The caret
/// keeps its display column on the row that took the line's place, or on the line before when the
/// next line is not a row.
pub fn delete_row(doc: &Document, offset: usize) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let w = Work::new(doc, offset)?;
    let text = w.text;
    let l = &w.lines[w.cur];
    let o = offset.clamp(l.ls, l.ce);
    let col = display_width(&text[l.ls..o]);
    // The line the caret lands on: where it is now, and where it will start.
    let (from, to) = if w.cur + 1 < w.lines.len() {
        (l.nx, w.lines[w.cur + 1].ce)
    } else if w.cur > 0 {
        (w.lines[w.cur - 1].ls, w.lines[w.cur - 1].ce)
    } else if l.ls > 0 && l.ls > crate::scan::bom_len(text) {
        let ls = text[..l.ls - 1].rfind('\n').map_or(crate::scan::bom_len(text), |i| i + 1);
        (ls, line_bounds(text, ls).0)
    } else if l.nx < text.len() {
        (l.nx, line_bounds(text, l.nx).0)
    } else {
        (l.ls, l.ls)
    };
    let (mut pos, mut acc) = (from, 0);
    for ch in text[from..to].chars() {
        if acc >= col {
            break;
        }
        acc += display_width(ch.encode_utf8(&mut [0; 4]));
        pos += ch.len_utf8();
    }
    // Final coordinates: the rows after the removed line move up by its length.
    let caret = if from >= l.nx { l.ls + (pos - from) } else { pos };
    Ok(OpResult { splices: vec![Splice { from: l.ls, to: l.nx, insert: String::new() }], caret })
}

/// `org-table-insert-hline` (`and_move` false): a rule below the row, made from the row's own cells,
/// with nothing realigned; the caret stays. `org-table-hline-and-move` (`and_move`): the table is
/// realigned too and the caret goes to the first cell of the row after the rule, a new row when a
/// rule or the end follows.
pub fn insert_hline(doc: &Document, offset: usize, and_move: bool) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let mut w = Work::new(doc, offset)?;
    let r = w.cur;
    if !and_move {
        let l = &w.lines[r];
        let rule = format!("{}{}", &w.text[l.ls..l.p], rule_like(&w.text[l.p..l.ce]));
        let (at, ins) = if l.nx > l.ce {
            (l.nx, format!("{rule}{}", w.nl))
        } else {
            (l.ce, format!("{}{rule}{}", w.nl, w.nl))
        };
        let caret = offset.clamp(l.ls, l.ce);
        return Ok(OpResult { splices: vec![Splice { from: at, to: at, insert: ins }], caret });
    }
    w.align(doc, offset)?;
    let c = &w.rows[r].content;
    let rule = format!("{}{}", &c[..indent_end(c)], rule_like(&c[indent_end(c)..]));
    w.insert(r + 1, rule);
    let n = r + 2;
    let caret = if n < w.rows.len() && !is_rule(&w.rows[n].content) {
        (n, field_start(&w.rows[n].content, 0).unwrap_or(0))
    } else {
        w.add_empty(n, r)
    };
    Ok(w.done(caret))
}


/// Byte of `content` at display column `col` (the end of the line when it is shorter).
fn byte_at_col(content: &str, col: usize) -> usize {
    let (mut pos, mut acc) = (0, 0);
    for ch in content.chars() {
        if acc >= col {
            break;
        }
        acc += display_width(ch.encode_utf8(&mut [0; 4]));
        pos += ch.len_utf8();
    }
    pos
}

/// `org-table-find-dataline`: the row a column command works on and the caret's byte in it. On a data
/// row that is the caret; on a rule, the first row below that is a data row and as long as the caret's
/// column.
fn data_pos(w: &Work, offset: usize) -> Result<(usize, usize), OpError> {
    let l = &w.lines[w.cur];
    let o = offset.clamp(l.ls, l.ce);
    if !is_rule(&w.rows[w.cur].content) {
        return Ok((w.cur, o - l.ls));
    }
    let col = display_width(&w.text[l.ls..o]);
    (w.cur + 1..w.rows.len())
        .find(|&r| !is_rule(&w.rows[r].content) && display_width(&w.rows[r].content) >= col)
        .map(|r| (r, byte_at_col(&w.rows[r].content, col)))
        .ok_or(OpError::NoDataRow)
}

fn pipes_of(content: &str) -> Vec<usize> {
    content.match_indices('|').map(|(i, _)| i).collect()
}

/// The caret's cell at `field` (0-based pipe), or the end of the line when the row has no such field.
fn cell_caret(content: &str, field: usize) -> usize {
    field_start(content, field).unwrap_or(content.len())
}

/// Org's default table size, `COLUMNSxROWS`: `(5, 2)`.
pub const DEFAULT_TABLE_SIZE: (usize, usize) = (5, 2);

/// `COLUMNSxROWS` (spaces around the `x` allowed) as `(columns, rows)`.
pub fn parse_table_size(s: &str) -> Option<(usize, usize)> {
    let (c, r) = s.trim().split_once(['x', 'X'])?;
    Some((c.trim().parse().ok()?, r.trim().parse().ok()?))
}

/// `org-table-insert-column`: an empty column left of the caret's column (past the last pipe: after
/// the last column), the table realigned; the caret goes to the new cell of the row it was on (the
/// data row below a rule). Short rows are filled.
pub fn insert_column(doc: &Document, offset: usize) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let mut w = Work::new(doc, offset)?;
    let (r0, pos) = data_pos(&w, offset)?;
    let col = w.rows[r0].content[..pos].matches('|').count().max(1);
    for row in w.rows.iter_mut().filter(|r| !is_rule(&r.content)) {
        while row.content.matches('|').count() < col {
            row.content.push_str(" |");
        }
        let at = pipes_of(&row.content)[col - 1] + 1;
        row.content.insert(at, '|');
    }
    w.align_rows()?;
    let at = cell_caret(&w.rows[r0].content, col - 1);
    Ok(w.done((r0, at)))
}

/// `org-table-delete-column`: the caret's column is removed from every row that has it, the table
/// realigned (a table left with no column stays as empty rows). The caret keeps its column number on
/// its row, or goes to the end of the line when that column no longer exists.
pub fn delete_column(doc: &Document, offset: usize) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let mut w = Work::new(doc, offset)?;
    let (r0, pos) = data_pos(&w, offset)?;
    let c0 = &w.rows[r0].content;
    if c0[..pos].trim_matches(WS).is_empty() {
        return Err(OpError::NotInDataField);
    }
    // Cells of the caret's row: pipes - 1, plus the unterminated last cell when it has text.
    let pipes = c0.matches('|').count();
    let tail = c0.rfind('|').map_or("", |i| &c0[i + 1..]);
    let cells = pipes.saturating_sub(1) + usize::from(!tail.trim_matches(WS).is_empty());
    let col = c0[..pos].matches('|').count().max(1).min(cells.max(1));
    let mut single = true;
    for row in w.rows.iter_mut().filter(|r| !is_rule(&r.content)) {
        let ps = pipes_of(&row.content);
        single &= ps.len() <= 2;
        if ps.len() > col {
            row.content.replace_range(ps[col - 1] + 1..=ps[col], "");
        } else if ps.len() == col && !row.content[ps[col - 1] + 1..].trim_matches(WS).is_empty() {
            row.content.truncate(ps[col - 1] + 1);
        }
    }
    if single {
        // Org leaves empty rows as `||`, a rule too.
        for row in &mut w.rows {
            let at = indent_end(&row.content);
            if is_rule(&row.content) {
                row.content.replace_range(at.., "||");
            } else if row.content.matches('|').count() < 2 {
                row.content.push('|');
            }
        }
    } else {
        w.align_rows()?;
    }
    let at = cell_caret(&w.rows[r0].content, col - 1);
    Ok(w.done((r0, at)))
}

/// `org-table-move-row`: the caret's row swaps places with the line above (`up`) or below, a rule
/// included. Nothing is realigned; the caret keeps its column on the moved row. A last row without a
/// line ending takes the file's when it moves.
pub fn move_row(doc: &Document, offset: usize, up: bool) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let mut w = Work::new(doc, offset)?;
    let r = w.cur;
    let t = if up { r.checked_sub(1) } else { Some(r + 1).filter(|&n| n < w.rows.len()) }.ok_or(OpError::CannotMoveRow)?;
    let l = &w.lines[r];
    let col = display_width(&w.text[l.ls..offset.clamp(l.ls, l.ce)]);
    let (a, b) = (r.min(t), r.max(t));
    let moved = std::mem::take(&mut w.rows[b].content);
    w.rows[b].content = std::mem::replace(&mut w.rows[a].content, moved);
    let at = byte_at_col(&w.rows[t].content, col);
    let last = w.lines.last().map(|l| (l.ce, l.nx)).unwrap();
    let nl = w.nl;
    let involves_last = b + 1 == w.rows.len() && last.0 == last.1;
    let mut res = w.done((t, at));
    if involves_last {
        match res.splices.last_mut() {
            Some(sp) if sp.to == last.0 => sp.insert.push_str(nl),
            _ => res.splices.push(Splice { from: last.0, to: last.0, insert: nl.to_string() }),
        }
    }
    Ok(res)
}

/// `org-table-move-column`: the caret's column swaps with the one to its left (`left`) or right in
/// every row that has both, the table realigned; the caret follows the column.
pub fn move_column(doc: &Document, offset: usize, left: bool) -> Result<OpResult, OpError> {
    let offset = floor_boundary(&doc.text, offset);
    let mut w = Work::new(doc, offset)?;
    let (r0, pos) = data_pos(&w, offset)?;
    let c0 = &w.rows[r0].content;
    if c0[..pos].trim_matches(WS).is_empty() || c0[pos..].trim_matches(WS).is_empty() {
        return Err(OpError::NotInDataField);
    }
    let col = c0[..pos].matches('|').count().max(1);
    if left && col == 1 {
        return Err(OpError::CannotMoveColumnLeft);
    }
    if !left && c0[pos..].matches('|').count() == 1 {
        return Err(OpError::CannotMoveColumnRight);
    }
    // Swap cells `a` and `a + 1` (1-based).
    let a = if left { col - 1 } else { col };
    for row in w.rows.iter_mut().filter(|r| !is_rule(&r.content)) {
        let ps = pipes_of(&row.content);
        let c = &row.content;
        if ps.len() <= a || (ps.len() == a + 1 && c[ps[a] + 1..].trim_matches(WS).is_empty()) {
            continue;
        }
        let end_b = ps.get(a + 1).copied().unwrap_or(c.len());
        let (seg_a, seg_b) = (&c[ps[a - 1] + 1..ps[a]], &c[ps[a] + 1..end_b]);
        row.content = format!("{}{seg_b}|{seg_a}{}", &c[..=ps[a - 1]], &c[end_b..]);
    }
    w.align_rows()?;
    let at = cell_caret(&w.rows[r0].content, if left { col - 2 } else { col });
    Ok(w.done((r0, at)))
}

/// Current column of the end of `prefix` with tabs at multiples of 8, as Emacs's `current-column`.
fn column_of(prefix: &str) -> usize {
    prefix.chars().fold(0, |acc, ch| {
        if ch == '\t' { (acc / 8 + 1) * 8 } else { acc + display_width(ch.encode_utf8(&mut [0; 4])) }
    })
}

fn line_start_of(text: &str, pos: usize) -> usize {
    let b = crate::scan::bom_len(text);
    text[..pos].rfind('\n').map_or(b, |i| i + 1).max(b)
}

/// `org-table-create-or-convert-from-region`: with `region` (byte offsets), converts its lines into
/// table rows (see `convert_region`); otherwise inserts an empty table of `size` (columns, rows;
/// `DEFAULT_TABLE_SIZE` if `None`) at `offset`: the first row, a rule under it when there are more
/// rows, then the others, each as many cells wide as asked. At the start of a line (only blanks
/// before the caret) the table goes above the line, indented like the caret's column; elsewhere the
/// line is split first and, as in Org, the rule then comes first and the rows are not indented. The
/// caret goes to the table's first line.
pub fn create_table(
    doc: &Document,
    offset: usize,
    size: Option<(usize, usize)>,
    region: Option<std::ops::Range<usize>>,
) -> Result<OpResult, OpError> {
    if let Some(r) = region {
        return convert_region(doc, r);
    }
    let (cols, rows) = size.unwrap_or(DEFAULT_TABLE_SIZE);
    if cols == 0 || rows == 0 || cols.saturating_mul(rows) > 1_000_000 {
        return Err(OpError::BadTableSize);
    }
    let text = doc.text.as_str();
    let nl = doc.newline();
    let mut off = offset.clamp(crate::scan::bom_len(text), text.len());
    while !text.is_char_boundary(off) {
        off -= 1;
    }
    let ls = line_start_of(text, off);
    let blank = text[ls..off].trim_matches(WS).is_empty();
    let indent = " ".repeat(column_of(&text[ls..off]));
    let row_indent = if !blank && rows > 1 { "" } else { indent.as_str() };
    let line = format!("{row_indent}|{}{nl}", "  |".repeat(cols));
    let rule = format!("{}|-{nl}", if blank { indent.as_str() } else { "" });
    let mut raw = String::new();
    match (blank, rows) {
        (_, 1) => raw.push_str(&line),
        (true, _) => {
            raw.push_str(&line);
            raw.push_str(&rule);
            raw.push_str(&line.repeat(rows - 1));
        }
        (false, _) => {
            raw.push_str(&rule);
            raw.push_str(&line.repeat(rows));
        }
    }
    let mini = Document::parse(raw.clone(), &Defaults::default());
    let table = apply_splices(&raw, &realign(&mini, 0)?.splices);
    Ok(if blank {
        OpResult { splices: vec![Splice { from: ls, to: ls, insert: table }], caret: ls }
    } else {
        OpResult { splices: vec![Splice { from: off, to: off, insert: format!("{nl}{table}") }], caret: off + nl.len() }
    })
}

/// How `org-table-convert-region` splits a line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sep {
    Tab,
    Comma,
    Blank,
}

fn close_row(mut out: String) -> String {
    if !out.ends_with('|') {
        out.push('|');
    }
    out
}

/// A line cut at commas (a field may be quoted to hold commas), as one unaligned row.
fn csv_row(line: &str) -> String {
    let mut out = String::from("| ");
    let mut rest = line;
    let mut first = true;
    loop {
        if !first {
            out.push_str("| ");
        }
        first = false;
        let t = rest.trim_start_matches(WS);
        let quoted = t.strip_prefix('"').and_then(|q| {
            let mut field = String::new();
            let mut it = q.char_indices().peekable();
            while let Some((i, ch)) = it.next() {
                if ch != '"' {
                    field.push(ch);
                } else if it.peek().is_some_and(|&(_, n)| n == '"') {
                    field.push('"');
                    it.next();
                } else {
                    let after = q[i + 1..].trim_start_matches(WS);
                    return (after.is_empty() || after.starts_with(',')).then(|| (field, after));
                }
            }
            None
        });
        let after = if let Some((field, after)) = quoted {
            out.push_str(&field);
            after
        } else {
            let (f, after) = t.split_once(',').map_or((t, ""), |(f, a)| (f, a));
            out.push_str(f.trim_end_matches(WS));
            // `after` lost its comma: tell "last field" from "empty field after a comma".
            if t.contains(',') { rest = after; continue; }
            after
        };
        match after.strip_prefix(',') {
            Some(a) => rest = a,
            None => break,
        }
    }
    close_row(out)
}

/// A line cut at tabs, or at runs of blanks (blanks at the start dropped), as one unaligned row.
fn split_row(line: &str, sep: Sep) -> String {
    match sep {
        Sep::Comma => csv_row(line),
        Sep::Tab => close_row(format!("| {}", line.split('\t').collect::<Vec<_>>().join("| "))),
        Sep::Blank => {
            let mut out = String::from("| ");
            let mut chars = line.trim_start_matches(' ').chars().peekable();
            while let Some(ch) = chars.next() {
                if ch == ' ' || ch == '\t' {
                    while chars.next_if(|&c| c == ' ' || c == '\t').is_some() {}
                    out.push_str("| ");
                } else {
                    out.push(ch);
                }
            }
            close_row(out)
        }
    }
}

/// `org-table-convert-region`: the lines from the one holding `region.start` to the one holding its
/// end (a region ending at a line start stops before it) become rows, split at tabs when every
/// non-empty line has one, else at commas when every one has one, else at runs of blanks. The table
/// they make (neighbouring table rows included) is realigned. The caret goes to the first row, past
/// `| ` unless the split was at commas, as Emacs leaves it.
pub fn convert_region(doc: &Document, region: std::ops::Range<usize>) -> Result<OpResult, OpError> {
    let text = doc.text.as_str();
    let nl = doc.newline();
    let b = crate::scan::bom_len(text);
    let (rs, re) = (floor_boundary(text, region.start), floor_boundary(text, region.end));
    let (s, e) = (rs.min(re).clamp(b, text.len()), rs.max(re).min(text.len()));
    if e <= s {
        return Err(OpError::NothingToConvert);
    }
    let beg = line_start_of(text, s);
    let last_ls = if text[..e].ends_with('\n') { line_start_of(text, e - 1) } else { line_start_of(text, e) };
    if last_ls < beg || beg >= text.len() {
        return Err(OpError::NothingToConvert);
    }
    let mut lines = Vec::new();
    let mut pos = beg;
    while pos <= last_ls && pos < text.len() {
        let (ce, nx) = line_bounds(text, pos);
        lines.push((pos, ce, nx));
        pos = nx;
    }
    let contents: Vec<&str> = lines.iter().map(|&(p, ce, _)| &text[p..ce]).collect();
    let all = |ch: char| contents.iter().filter(|c| !c.is_empty()).all(|c| c.contains(ch));
    let sep = if all('\t') {
        Sep::Tab
    } else if all(',') {
        Sep::Comma
    } else {
        Sep::Blank
    };
    // The window: the lines and the table rows right above and below them.
    let table_like = |p: usize| text[p..line_bounds(text, p).0].trim_start_matches(WS).starts_with('|');
    let mut wstart = beg;
    while wstart > b {
        let p = line_start_of(text, wstart - 1);
        if !table_like(p) {
            break;
        }
        wstart = p;
    }
    let region_end = lines.last().unwrap().2;
    let mut wend = region_end;
    while wend < text.len() && table_like(wend) {
        wend = line_bounds(text, wend).1;
    }
    let mut mini = text[wstart..beg].to_string();
    let before_len = mini.len();
    for &(p, ce, nx) in &lines {
        mini.push_str(&split_row(&text[p..ce], sep));
        mini.push_str(if nx == ce { nl } else { &text[ce..nx] });
    }
    mini.push_str(&text[region_end..wend]);
    let doc2 = Document::parse(mini.clone(), &Defaults::default());
    let new = apply_splices(&mini, &realign(&doc2, before_len)?.splices);
    // Per-line splices, trimmed to the bytes that differ.
    let old = &text[wstart..wend];
    let (old_l, new_l): (Vec<&str>, Vec<&str>) = (old.split_inclusive('\n').collect(), new.split_inclusive('\n').collect());
    assert_eq!(old_l.len(), new_l.len(), "converting keeps the line count");
    let mut splices = Vec::new();
    let mut at = wstart;
    for (o, n) in old_l.iter().zip(&new_l) {
        if o != n {
            let mut pre = o.bytes().zip(n.bytes()).take_while(|(x, y)| x == y).count();
            while !o.is_char_boundary(pre) || !n.is_char_boundary(pre) {
                pre -= 1;
            }
            let mut suf = o.bytes().rev().zip(n.bytes().rev()).take_while(|(x, y)| x == y).count().min(o.len() - pre).min(n.len() - pre);
            while !o.is_char_boundary(o.len() - suf) || !n.is_char_boundary(n.len() - suf) {
                suf -= 1;
            }
            splices.push(Splice { from: at + pre, to: at + o.len() - suf, insert: n[pre..n.len() - suf].to_string() });
        }
        at += o.len();
    }
    let first = wstart + new_l[..lines_before(&text[wstart..beg])].iter().map(|l| l.len()).sum::<usize>();
    Ok(OpResult { splices, caret: first + if sep == Sep::Comma { 0 } else { 2 } })
}

fn lines_before(s: &str) -> usize {
    s.matches('\n').count()
}
