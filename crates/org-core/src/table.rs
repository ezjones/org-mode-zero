//! Org tables: where one is and where its cells are.
use crate::display_width;
use crate::document::Document;
use crate::drawer::line_bounds;
use crate::ops::splice::{OpError, OpResult, Splice};
use crate::list::{line_index, scan_entry};
use crate::scan::bom_len;
use std::ops::Range;

/// One row of a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableRow {
    /// Byte ranges of the text between the delimiting `|`s (unterminated last cell included).
    Cells(Vec<Range<usize>>),
    /// A `|-...` rule line.
    Rule,
}

/// A table: its rows' lines and the `#+TBLFM:` lines right after them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// From the first row's line start to after the last row's line ending.
    pub range: Range<usize>,
    pub rows: Vec<TableRow>,
    /// Content ranges (without line ending) of the `#+TBLFM:` lines after the last row.
    pub formulas: Vec<Range<usize>>,
}

/// The table whose row holds `offset`; `None` on any other line (a heading, text, a `#+TBLFM:` line,
/// a line in a closed block or drawer). Scans the entry around `offset`, as `context_at` does.
pub fn table_at(doc: &Document, offset: usize) -> Option<Table> {
    let text = &doc.text;
    let scan = scan_entry(doc, offset)?;
    let at = line_index(doc, &scan, offset.min(text.len()).max(bom_len(text)))?;
    if !scan.lines[at].table {
        return None;
    }
    let mut first = at;
    while first > 0 && scan.lines[first - 1].table {
        first -= 1;
    }
    let mut last = at;
    while scan.lines.get(last + 1).is_some_and(|l| l.table) {
        last += 1;
    }
    let rows = scan.lines[first..=last].iter().map(|l| row_of(text, l.start, l.end)).collect();
    let mut formulas = Vec::new();
    for l in scan.lines[last + 1..].iter() {
        let p = l.start + text[l.start..l.end].len() - text[l.start..l.end].trim_start_matches([' ', '\t']).len();
        let rest = &text[p..l.end];
        let is_formula = !l.opaque && rest.len() >= 8 && rest.is_char_boundary(8) && rest[..8].eq_ignore_ascii_case("#+tblfm:");
        if !is_formula {
            break;
        }
        formulas.push(p..l.end);
    }
    Some(Table { range: scan.lines[first].start..scan.lines[last].next, rows, formulas })
}

fn row_of(text: &str, start: usize, end: usize) -> TableRow {
    let line = &text[start..end];
    let p = start + line.len() - line.trim_start_matches([' ', '\t']).len();
    if text[p..end].starts_with("|-") {
        return TableRow::Rule;
    }
    let mut cells = Vec::new();
    let mut pos = p + 1;
    while let Some(n) = text[pos..end].find('|') {
        cells.push(pos..pos + n);
        pos += n + 1;
    }
    if !text[pos..end].trim_matches([' ', '\t']).is_empty() {
        cells.push(pos..end);
    }
    TableRow::Cells(cells)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Right,
    Center,
}

/// `<l>`, `<r10>`, `<c>`, `<12>`: the cookie a cell may hold (trimmed text, nothing else).
fn cookie(s: &str) -> Option<Option<Align>> {
    let inner = s.strip_prefix('<')?.strip_suffix('>')?;
    let (a, digits) = match inner.as_bytes().first() {
        Some(b'l') => (Some(Align::Left), &inner[1..]),
        Some(b'r') => (Some(Align::Right), &inner[1..]),
        Some(b'c') => (Some(Align::Center), &inner[1..]),
        _ => (None, inner),
    };
    digits.bytes().all(|b| b.is_ascii_digit()).then_some(a)
}

/// Org's `org-table-number-regexp`.
fn is_number(s: &str) -> bool {
    let a = |c: char| matches!(c, '-' | '+' | '^' | '.' | '0'..='9');
    let b = |c: char| a(c) || matches!(c, 'e' | 'E' | 'd' | 'D' | 'x' | '(' | ')' | '%' | ':');
    let body = s.strip_prefix(['<', '>']).unwrap_or(s);
    for (k, c) in body.char_indices() {
        if c.is_ascii_digit() && body[k + 1..].chars().all(b) {
            return true;
        }
        if !a(c) {
            break;
        }
    }
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"));
    if hex.is_some_and(|h| !h.is_empty() && h.bytes().all(|b| b.is_ascii_hexdigit())) {
        return true;
    }
    s == "nan" || matches!(s.strip_prefix(['-', '+']).unwrap_or(s), "inf" | "INF")
}

fn trim_cell(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

/// Realigns the table holding `offset`: every cell padded to its column's widest (by display
/// width), numbers right-aligned in mostly-numeric columns, `<l>`/`<r>`/`<c>` cookies honoured,
/// short rows filled, rules redrawn. Only rows whose text changes get a splice. The caret goes where
/// Emacs puts point: the start of the text of the field it was in.
pub fn realign(doc: &Document, offset: usize) -> Result<OpResult, OpError> {
    let offset = crate::table_ops::floor_boundary(&doc.text, offset);
    let tb = table_at(doc, offset).ok_or(OpError::NotInTable)?;
    let text = &doc.text;
    // Columns: widths, alignment, the numeric fraction.
    let cell_rows = || tb.rows.iter().filter_map(|r| if let TableRow::Cells(c) = r { Some(c) } else { None });
    let mut ncols = cell_rows().map(Vec::len).max().unwrap_or(0);
    let rule_text = |start: usize| -> usize {
        let (ce, _) = line_bounds(text, start);
        text[start..ce].matches('+').count() + 1
    };
    // Line starts of the rows, in one walk.
    let mut lines = Vec::with_capacity(tb.rows.len());
    let mut pos = tb.range.start;
    while pos < tb.range.end && lines.len() < tb.rows.len() {
        let (ce, nx) = line_bounds(text, pos);
        let p = pos + (ce - pos) - text[pos..ce].trim_start_matches([' ', '\t']).len();
        lines.push((pos, p, ce));
        pos = nx;
    }
    if ncols == 0 {
        ncols = tb.rows.iter().zip(&lines).map(|(_, l)| rule_text(l.1)).max().unwrap_or(1);
    }
    let mut width = vec![1usize; ncols];
    let mut align: Vec<Option<Align>> = vec![None; ncols];
    let mut nums = vec![0usize; ncols];
    let mut filled = vec![0usize; ncols];
    for cells in cell_rows() {
        for (j, r) in cells.iter().enumerate() {
            let c = trim_cell(&text[r.clone()]);
            width[j] = width[j].max(display_width(c));
            if c.is_empty() {
                continue;
            }
            filled[j] += 1;
            if let Some(a) = cookie(c) {
                if align[j].is_none() {
                    align[j] = a;
                }
            } else if is_number(c) {
                nums[j] += 1;
            }
        }
    }
    let align: Vec<Align> = (0..ncols)
        .map(|j| align[j].unwrap_or(if filled[j] > 0 && nums[j] * 2 >= filled[j] { Align::Right } else { Align::Left }))
        .collect();
    let mut splices = Vec::new();
    let mut caret = None;
    let offset = offset.max(tb.range.start);
    let mut shift = 0isize;
    for (row, &(ls, p, ce)) in tb.rows.iter().zip(&lines) {
        let mut new = String::with_capacity(ce - ls + 8);
        new.push_str(&text[ls..p]);
        new.push('|');
        match row {
            TableRow::Rule => {
                for j in 0..ncols {
                    if j > 0 {
                        new.push('+');
                    }
                    new.extend(std::iter::repeat_n('-', width[j] + 2));
                }
                new.push('|');
            }
            TableRow::Cells(cells) => {
                for j in 0..ncols {
                    let c = cells.get(j).map_or("", |r| trim_cell(&text[r.clone()]));
                    let fill = width[j] - display_width(c);
                    let (l, r) = match align[j] {
                        Align::Left => (0, fill),
                        Align::Right => (fill, 0),
                        Align::Center => (fill / 2, fill - fill / 2),
                    };
                    new.push(' ');
                    new.extend(std::iter::repeat_n(' ', l));
                    new.push_str(c);
                    new.extend(std::iter::repeat_n(' ', r));
                    new.push_str(" |");
                }
            }
        }
        let new_row = &new[p - ls..];
        let new_ls = (ls as isize + shift) as usize;
        if caret.is_none() && (offset < lines_next(text, ce) || std::ptr::eq(row, tb.rows.last().unwrap())) {
            let at = offset.min(ce).max(ls);
            let seps = text[p.min(at)..at].bytes().filter(|&b| b == b'|' || (b == b'+' && *row == TableRow::Rule)).count();
            let rel = if seps == 0 {
                0
            } else {
                let mut pipes = new.match_indices('|').map(|(i, _)| i);
                match pipes.nth(seps - 1) {
                    Some(i) => i + 1 + usize::from(new[i + 1..].starts_with(' ')),
                    None => new.len(),
                }
            };
            caret = Some(new_ls + rel);
        }
        if new_row != &text[p..ce] {
            shift += new_row.len() as isize - (ce - p) as isize;
            splices.push(Splice { from: p, to: ce, insert: new_row.to_string() });
        }
    }
    Ok(OpResult { splices, caret: caret.unwrap_or(tb.range.start) })
}

/// Start of the line after the one whose content ends at `ce`.
fn lines_next(text: &str, ce: usize) -> usize {
    let rest = &text[ce..];
    if rest.starts_with("\r\n") {
        ce + 2
    } else if rest.starts_with('\n') {
        ce + 1
    } else {
        ce
    }
}
