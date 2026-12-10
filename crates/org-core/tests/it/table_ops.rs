use org_core::*;

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

/// Byte offset of 1-based `line`, 0-based character `col`.
fn off(t: &str, line: usize, col: usize) -> usize {
    let mut o = 0;
    for _ in 1..line {
        o += t[o..].find('\n').unwrap() + 1;
    }
    o + t[o..].chars().take(col).map(char::len_utf8).sum::<usize>()
}

type Op = fn(&Document, usize) -> Result<OpResult, OpError>;

fn run(t: &str, line: usize, col: usize, f: Op) -> (String, usize) {
    let r = f(&doc(t), off(t, line, col)).unwrap();
    (apply_splices(t, &r.splices), r.caret)
}

fn tab(d: &Document, o: usize) -> Result<OpResult, OpError> {
    next_cell(d, o, false)
}
fn s_tab(d: &Document, o: usize) -> Result<OpResult, OpError> {
    next_cell(d, o, true)
}
fn ret(d: &Document, o: usize) -> Result<OpResult, OpError> {
    next_row(d, o)
}
fn row_above(d: &Document, o: usize) -> Result<OpResult, OpError> {
    insert_row(d, o, false)
}
fn row_below(d: &Document, o: usize) -> Result<OpResult, OpError> {
    insert_row(d, o, true)
}
fn hline(d: &Document, o: usize) -> Result<OpResult, OpError> {
    insert_hline(d, o, false)
}
fn hline_move(d: &Document, o: usize) -> Result<OpResult, OpError> {
    insert_hline(d, o, true)
}

fn ins_col(d: &Document, o: usize) -> Result<OpResult, OpError> {
    insert_column(d, o)
}
fn del_col(d: &Document, o: usize) -> Result<OpResult, OpError> {
    delete_column(d, o)
}
fn row_up(d: &Document, o: usize) -> Result<OpResult, OpError> {
    move_row(d, o, true)
}
fn row_down(d: &Document, o: usize) -> Result<OpResult, OpError> {
    move_row(d, o, false)
}
fn col_left(d: &Document, o: usize) -> Result<OpResult, OpError> {
    move_column(d, o, true)
}
fn col_right(d: &Document, o: usize) -> Result<OpResult, OpError> {
    move_column(d, o, false)
}

const T3: &str = "| a | b | c |\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n";

#[test]
fn tab_moves_and_realigns() {
    // Unaligned table: realigned, caret at the next cell's text.
    let (t, c) = run("|a|bbb|\n|cc|d|\n", 1, 1, tab);
    assert_eq!((t.as_str(), c), ("| a  | bbb |\n| cc | d   |\n", 7));
    assert_eq!(run(T3, 1, 2, tab), (T3.to_string(), 6));
    // End of a row goes to the next row's first cell, the rule is jumped over.
    assert_eq!(run(T3, 1, 10, tab), (T3.to_string(), 16));
    let r = "| a | b |\n|---+---|\n| 1 | 2 |\n";
    assert_eq!(run(r, 1, 10, tab), (r.to_string(), 22));
    // Short rows are filled.
    assert_eq!(run("| a | b | c |\n| 1 |\n| 2 | 3 |\n", 2, 2, tab).1, 20);
}

#[test]
fn tab_at_end_adds_row() {
    let (t, c) = run(T3, 3, 10, tab);
    assert_eq!(t, format!("{T3}|   |   |   |\n"));
    assert_eq!(c, 44);
    // Only rules follow: the row goes above them.
    let (t, c) = run("| a | b |\n|---+---|\n", 1, 6, tab);
    assert_eq!((t.as_str(), c), ("| a | b |\n|   |   |\n|---+---|\n", 12));
    // No final newline: the new row ends with one.
    let (t, c) = run("| a | b |\n| 1 | 22 |", 2, 8, tab);
    assert_eq!((t.as_str(), c), ("| a |  b |\n| 1 | 22 |\n|   |    |\n", 24));
}

#[test]
fn s_tab_first_cell_message() {
    let e = s_tab(&doc(T3), 2).unwrap_err();
    assert_eq!(e, OpError::NoPreviousField);
    assert_eq!(e.message(), "Cannot move to previous table field");
    // Before the first pipe of the first row too.
    assert_eq!(s_tab(&doc("  | a | b |\n"), 0), Err(OpError::NoPreviousField));
    // Mid row, first cell of a later row, after a rule.
    assert_eq!(run(T3, 1, 10, s_tab), (T3.to_string(), 6));
    assert_eq!(run(T3, 2, 2, s_tab), (T3.to_string(), 10));
    let r = "| a | b |\n|---+---|\n| 1 | 2 |\n";
    assert_eq!(run(r, 3, 2, s_tab), (r.to_string(), 6));
    assert_eq!(s_tab(&doc("|---+---|\n| 1 | 2 |\n"), 1), Err(OpError::NoPreviousField));
    assert_eq!(s_tab(&doc("x\n"), 0), Err(OpError::NotInTable));
}

#[test]
fn ret_next_row_column_per_golden() {
    // Same column in the next row; the table is realigned.
    let t = "| a | b |\n| 1 | 22 |\n";
    assert_eq!(run(t, 1, 6, ret), ("| a |  b |\n| 1 | 22 |\n".to_string(), 17));
    assert_eq!(run(t, 1, 8, ret).1, 17);
    assert_eq!(run(T3, 1, 2, ret), (T3.to_string(), 16));
    // Before a rule: a new row is added above it.
    let (t, c) = run("| a | b |\n|---+---|\n| 1 | 2 |\n", 1, 2, ret);
    assert_eq!((t.as_str(), c), ("| a | b |\n|   |   |\n|---+---|\n| 1 | 2 |\n", 12));
    // Caret on a rule: the next data row.
    let (_, c) = run("| a | b |\n|---+---|\n| 1 | 22 |\n", 2, 5, ret);
    assert_eq!(c, 24);
}

#[test]
fn ret_at_end_adds_row() {
    let (t, c) = run(T3, 3, 4, ret);
    assert_eq!(t, format!("{T3}|   |   |   |\n"));
    assert_eq!(c, 44);
    let (t, c) = run("| a | b |\n| 1 | 22 |", 2, 4, ret);
    assert_eq!((t.as_str(), c), ("| a |  b |\n| 1 | 22 |\n|   |    |\n", 24));
    // After the last pipe, or before the first, RET only splits the line.
    let t = "| a | b |\n| 1 | 22 |\n";
    assert_eq!(run(t, 1, 9, ret), ("| a | b |\n\n| 1 | 22 |\n".to_string(), 10));
    assert_eq!(run(t, 2, 10, ret), ("| a | b |\n| 1 | 22 |\n\n".to_string(), 21));
    let ind = "  | a | b |\n  | 1 | 22 |\n";
    assert_eq!(run(ind, 1, 1, ret), (" \n | a | b |\n  | 1 | 22 |\n".to_string(), 2));
    // A rule last: a row after it.
    let (t, c) = run("| a | b |\n|---+---|\n", 2, 5, ret);
    assert_eq!((t.as_str(), c), ("| a | b |\n|---+---|\n|   |   |\n", 22));
}

#[test]
fn insert_row_above() {
    let (t, c) = run(T3, 1, 2, row_above);
    assert_eq!(t, format!("|   |   |   |\n{T3}"));
    assert_eq!(c, 2);
    let (t, c) = run(T3, 3, 2, row_above);
    assert_eq!(t, "| a | b | c |\n| 1 | 2 | 3 |\n|   |   |   |\n| 4 | 5 | 6 |\n");
    assert_eq!(c, 30);
    // Indentation is kept, and a row above a rule.
    let (t, c) = run("  | a | b |\n  | 1 | 2 |\n", 1, 4, row_above);
    assert_eq!((t.as_str(), c), ("  |   |   |\n  | a | b |\n  | 1 | 2 |\n", 4));
    let (t, c) = run("| a | b |\n|---+---|\n| 1 | 2 |\n", 2, 1, row_above);
    assert_eq!((t.as_str(), c), ("| a | b |\n|   |   |\n|---+---|\n| 1 | 2 |\n", 12));
    // Below, and a short row: every row filled to the widest.
    let (t, c) = run(T3, 2, 2, row_below);
    assert_eq!(t, "| a | b | c |\n| 1 | 2 | 3 |\n|   |   |   |\n| 4 | 5 | 6 |\n");
    assert_eq!(c, 30);
    let (t, c) = run("| a | b | c |\n| 1 |\n", 2, 2, row_above);
    assert_eq!((t.as_str(), c), ("| a | b | c |\n|   |   |   |\n| 1 |   |   |\n", 16));
    // The table is realigned, with the new row as wide as the columns.
    let (t, c) = run("| a | b |\n| 1 | 22 |", 2, 2, row_below);
    assert_eq!((t.as_str(), c), ("| a |  b |\n| 1 | 22 |\n|   |    |\n", 24));
}

#[test]
fn delete_only_row_deletes_table_or_message() {
    // Golden: the only row goes and the table with it.
    assert_eq!(run("| a | b |\n", 1, 2, delete_row), (String::new(), 0));
    // The caret goes to the same column of the next row, else of the previous line.
    assert_eq!(run(T3, 2, 2, delete_row), ("| a | b | c |\n| 4 | 5 | 6 |\n".to_string(), 16));
    assert_eq!(run(T3, 3, 2, delete_row), ("| a | b | c |\n| 1 | 2 | 3 |\n".to_string(), 16));
    assert_eq!(run(T3, 1, 2, delete_row), ("| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n".to_string(), 2));
    assert_eq!(run("| a | b |\n| 1 | 22 |", 2, 2, delete_row), ("| a | b |\n".to_string(), 2));
    // Not realigned; a rule row can be deleted.
    let (t, _) = run("| aaa | b |\n| 1 | 22 |\n| 3 | 4 |\n", 2, 2, delete_row);
    assert_eq!(t, "| aaa | b |\n| 3 | 4 |\n");
    assert_eq!(run("| a | b |\n|---+---|\n| 1 | 2 |\n", 2, 1, delete_row).1, 11);
    // Under a list: the table's own line before it.
    let t = "- item\n  | a | b |\n  | 1 | 22 |\n- next\n";
    assert_eq!(run(t, 3, 4, delete_row), ("- item\n  | a | b |\n- next\n".to_string(), 11));
    // Text before the lone row: the caret goes to that line.
    assert_eq!(run("text here\n| a |\nnext\n", 2, 2, delete_row), ("text here\nnext\n".to_string(), 2));
    assert_eq!(delete_row(&doc("x\n"), 0), Err(OpError::NotInTable));
}

#[test]
fn hline_below() {
    let (t, c) = run(T3, 2, 2, hline);
    assert_eq!(t, "| a | b | c |\n| 1 | 2 | 3 |\n|---+---+---|\n| 4 | 5 | 6 |\n");
    assert_eq!(c, 16);
    // The rule is made from the row's own cells: no realign.
    let (t, c) = run("| aaa | b |\n| 1 | 22 |\n| 3 | 4 |\n", 2, 2, hline);
    assert_eq!((t.as_str(), c), ("| aaa | b |\n| 1 | 22 |\n|---+----|\n| 3 | 4 |\n", 14));
    // Below a rule, indented, at the end of the file.
    let (t, _) = run("| a | b |\n|---+---|\n| 1 | 2 |\n", 2, 1, hline);
    assert_eq!(t, "| a | b |\n|---+---|\n|---+---|\n| 1 | 2 |\n");
    let (t, _) = run("  | a | b |\n  | 1 | 22 |\n", 2, 0, hline);
    assert_eq!(t, "  | a | b |\n  | 1 | 22 |\n  |---+----|\n");
    let (t, c) = run("| a | b |\n| 1 | 22 |", 2, 2, hline);
    assert_eq!((t.as_str(), c), ("| a | b |\n| 1 | 22 |\n|---+----|\n", 12));
}

#[test]
fn hline_and_move_caret() {
    // The caret goes to the first cell of the row after the new rule; the table is realigned.
    let (t, c) = run("| aaa | b |\n| 1 | 22 |\n| 3 | 4 |\n", 1, 2, hline_move);
    assert_eq!(t, "| aaa |  b |\n|-----+----|\n|   1 | 22 |\n|   3 |  4 |\n");
    assert_eq!(c, 28);
    assert_eq!(run(T3, 1, 2, hline_move).1, 30);
    // At the end: a new row.
    let (t, c) = run(T3, 3, 2, hline_move);
    assert_eq!(t, format!("{T3}|---+---+---|\n|   |   |   |\n"));
    assert_eq!(c, 58);
    // Another rule follows: the row goes between the two.
    let (t, c) = run("| a | b |\n|---+---|\n", 1, 2, hline_move);
    assert_eq!((t.as_str(), c), ("| a | b |\n|---+---|\n|   |   |\n|---+---|\n", 22));
    // On a rule.
    let (t, c) = run("| a | b |\n|---+---|\n| 1 | 2 |\n", 2, 1, hline_move);
    assert_eq!((t.as_str(), c), ("| a | b |\n|---+---|\n|---+---|\n| 1 | 2 |\n", 32));
    let (t, c) = run("  | a | b |\n  | 1 | 22 |\n", 2, 1, hline_move);
    assert_eq!((t.as_str(), c), ("  | a |  b |\n  | 1 | 22 |\n  |---+----|\n  |   |    |\n", 43));
}

#[test]
fn crlf_new_rows_use_crlf() {
    let t = "| a | b |\r\n| 1 | 22 |\r\n";
    let (n, c) = run(t, 1, 2, row_below);
    assert_eq!((n.as_str(), c), ("| a |  b |\r\n|   |    |\r\n| 1 | 22 |\r\n", 14));
    let (n, _) = run(t, 2, 2, row_below);
    assert_eq!(n, "| a |  b |\r\n| 1 | 22 |\r\n|   |    |\r\n");
    let (n, _) = run(t, 1, 2, hline);
    assert_eq!(n, "| a | b |\r\n|---+---|\r\n| 1 | 22 |\r\n");
    let (n, _) = run(t, 2, 8, tab);
    assert_eq!(n, "| a |  b |\r\n| 1 | 22 |\r\n|   |    |\r\n");
    let (n, c) = run(t, 1, 9, ret);
    assert_eq!((n.as_str(), c), ("| a | b |\r\n\r\n| 1 | 22 |\r\n", 11));
    // The last row without a line ending takes the file's.
    let (n, _) = run("| a |\r\n| b |", 2, 2, row_below);
    assert_eq!(n, "| a |\r\n| b |\r\n|   |\r\n");
    // A BOM stays, the caret is after it.
    let b = "\u{feff}| a | b |\n| 1 | 2 |\n";
    let r = tab(&doc(b), 5).unwrap();
    assert_eq!(r.caret, 3 + 6);
    let r = row_above(&doc(b), 3).unwrap();
    assert_eq!(apply_splices(b, &r.splices), "\u{feff}|   |   |\n| a | b |\n| 1 | 2 |\n");
    assert_eq!(r.caret, 3 + 2);
}

#[test]
fn insert_column_left() {
    // The new column goes left of the caret's column; the caret lands in its cell on the same row.
    let (t, c) = run(T3, 2, 6, ins_col);
    assert_eq!((t.as_str(), c), ("| a |   | b | c |\n| 1 |   | 2 | 3 |\n| 4 |   | 5 | 6 |\n", 24));
    assert_eq!(run(T3, 1, 2, ins_col).1, 2);
    // Past the last pipe it appends a column; short rows are filled; rules are redrawn.
    let (t, c) = run("| a | b |\n| 1 | 2 |\n", 1, 9, ins_col);
    assert_eq!((t.as_str(), c), ("| a | b |   |\n| 1 | 2 |   |\n", 10));
    let (t, _) = run("| a | b | c |\n| 1 |\n", 1, 6, ins_col);
    assert_eq!(t, "| a |   | b | c |\n| 1 |   |   |   |\n");
    let r = "| a | b |\n|---+---|\n| 1 | 2 |\n";
    assert_eq!(run(r, 1, 2, ins_col).0, "|   | a | b |\n|---+---+---|\n|   | 1 | 2 |\n");
    // On a rule the caret moves to the data row below, at the same column.
    assert_eq!(run(r, 2, 1, ins_col), ("|   | a | b |\n|---+---+---|\n|   | 1 | 2 |\n".to_string(), 30));
    assert_eq!(ins_col(&doc("|---+---|\n|---+---|\n"), 12), Err(OpError::NoDataRow));
    assert_eq!(ins_col(&doc("text\n"), 0), Err(OpError::NotInTable));
    // Indented, CRLF.
    assert_eq!(run("  | a | b |\n  | 1 | 2 |\n", 1, 4, ins_col).1, 4);
    let (t, _) = run("| a | b |\r\n| 1 | 22 |\r\n", 1, 2, ins_col);
    assert_eq!(t, "|   | a |  b |\r\n|   | 1 | 22 |\r\n");
}

#[test]
fn delete_last_column() {
    let (t, c) = run(T3, 1, 10, del_col);
    assert_eq!((t.as_str(), c), ("| a | b |\n| 1 | 2 |\n| 4 | 5 |\n", 9));
    assert_eq!(run(T3, 2, 6, del_col), ("| a | c |\n| 1 | 3 |\n| 4 | 6 |\n".to_string(), 16));
    assert_eq!(run(T3, 1, 2, del_col).1, 2);
    // Short rows keep what they have, and are filled.
    assert_eq!(run("| a | b | c |\n| 1 |\n", 1, 10, del_col), ("| a | b |\n| 1 |   |\n".to_string(), 9));
    // The only column leaves empty rows, unaligned.
    assert_eq!(run("| a |\n| 1 |\n", 1, 2, del_col), ("||\n||\n".to_string(), 1));
    assert_eq!(run("| a |\n|---|\n| 1 |\n", 1, 2, del_col).0, "||\n||\n||\n");
    // A rule is not a data field, the next data row stands in for it.
    let r = "| a | b |\n|---+---|\n| 1 | 2 |\n";
    assert_eq!(run(r, 2, 5, del_col), ("| a |\n|---|\n| 1 |\n".to_string(), 17));
    // Before the first pipe is not in a data field.
    assert_eq!(del_col(&doc(T3), 0), Err(OpError::NotInDataField));
    assert_eq!(del_col(&doc("  | a | b |\n"), 2), Err(OpError::NotInDataField));
    assert_eq!(del_col(&doc("| a |\n|---|\n"), 8), Err(OpError::NoDataRow));
    assert_eq!(OpError::NotInDataField.message(), "Not in table data field");
}

#[test]
fn move_row_edges_message() {
    assert_eq!(row_up(&doc(T3), 2), Err(OpError::CannotMoveRow));
    assert_eq!(row_down(&doc(T3), off(T3, 3, 2)), Err(OpError::CannotMoveRow));
    assert_eq!(OpError::CannotMoveRow.message(), "Cannot move row further");
    assert_eq!(row_up(&doc("x\n| a |\ny\n"), 3), Err(OpError::CannotMoveRow));
    // Lines swap whole; the caret keeps its column on the moved row.
    assert_eq!(run(T3, 2, 2, row_down), ("| a | b | c |\n| 4 | 5 | 6 |\n| 1 | 2 | 3 |\n".to_string(), 30));
    assert_eq!(run(T3, 2, 2, row_up), ("| 1 | 2 | 3 |\n| a | b | c |\n| 4 | 5 | 6 |\n".to_string(), 2));
    // A rule moves like a row, and nothing is realigned.
    let r = "| a | b |\n|---+---|\n| 1 | 2 |\n";
    assert_eq!(run(r, 1, 2, row_down), ("|---+---|\n| a | b |\n| 1 | 2 |\n".to_string(), 12));
    assert_eq!(run("| a |\n| bbb |\n", 1, 2, row_down).0, "| bbb |\n| a |\n");
    // CRLF, a last row without a line ending (the file's ending is added).
    assert_eq!(run("| a | b |\r\n| 1 | 22 |\r\n", 1, 2, row_down).0, "| 1 | 22 |\r\n| a | b |\r\n");
    assert_eq!(run("| a | b |\n| 1 | 22 |", 1, 2, row_down), ("| 1 | 22 |\n| a | b |\n".to_string(), 13));
    assert_eq!(run("| a | b |\r\n| 1 | 22 |", 1, 2, row_down).0, "| 1 | 22 |\r\n| a | b |\r\n");
}

#[test]
fn move_column_with_rules() {
    let r = "| a | b |\n|---+---|\n| 1 | 2 |\n";
    assert_eq!(run(r, 1, 2, col_right), ("| b | a |\n|---+---|\n| 2 | 1 |\n".to_string(), 6));
    assert_eq!(run(r, 1, 7, col_left), ("| b | a |\n|---+---|\n| 2 | 1 |\n".to_string(), 2));
    assert_eq!(run(T3, 2, 6, col_left), ("| b | a | c |\n| 2 | 1 | 3 |\n| 5 | 4 | 6 |\n".to_string(), 16));
    assert_eq!(run(T3, 2, 6, col_right), ("| a | c | b |\n| 1 | 3 | 2 |\n| 4 | 6 | 5 |\n".to_string(), 24));
    // Edges, and the places that are not data fields.
    assert_eq!(col_left(&doc(T3), 2), Err(OpError::CannotMoveColumnLeft));
    assert_eq!(col_right(&doc(T3), 10), Err(OpError::CannotMoveColumnRight));
    assert_eq!(col_right(&doc(T3), 0), Err(OpError::NotInDataField));
    assert_eq!(col_right(&doc(T3), 13), Err(OpError::NotInDataField));
    assert_eq!(OpError::CannotMoveColumnLeft.message(), "Cannot move column further left");
    assert_eq!(OpError::CannotMoveColumnRight.message(), "Cannot move column further right");
    // Short rows are filled, wide cells realign, CRLF stays.
    assert_eq!(run("| a | b | c |\n| 1 |\n", 1, 2, col_right).0, "| b | a | c |\n| 1 |   |   |\n");
    assert_eq!(run("| a | b |\r\n| 1 | 22 |\r\n", 1, 2, col_right), ("|  b | a |\r\n| 22 | 1 |\r\n".to_string(), 7));
}

#[test]
fn create_default_5x2() {
    let t = "\n";
    let r = create_table(&doc(t), 0, None, None).unwrap();
    assert_eq!(
        apply_splices(t, &r.splices),
        "|   |   |   |   |   |\n|---+---+---+---+---|\n|   |   |   |   |   |\n\n"
    );
    assert_eq!(r.caret, 0);
    assert_eq!(DEFAULT_TABLE_SIZE, (5, 2));
    assert_eq!(parse_table_size("3x2"), Some((3, 2)));
    assert_eq!(parse_table_size(" 4 x 1 "), Some((4, 1)));
    assert_eq!(parse_table_size("x"), None);
    assert_eq!(parse_table_size("3"), None);
    assert_eq!(create_table(&doc(t), 0, Some((0, 2)), None), Err(OpError::BadTableSize));
    assert_eq!(create_table(&doc(t), 0, Some((2, 0)), None), Err(OpError::BadTableSize));
    // One row has no rule; text on the line goes below; an indent follows the caret; mid-line splits.
    let r = create_table(&doc("text\n"), 0, Some((2, 1)), None).unwrap();
    assert_eq!(apply_splices("text\n", &r.splices), "|   |   |\ntext\n");
    let r = create_table(&doc("  \n"), 2, Some((2, 2)), None).unwrap();
    assert_eq!(apply_splices("  \n", &r.splices), "  |   |   |\n  |---+---|\n  |   |   |\n  \n");
    let r = create_table(&doc(""), 0, Some((2, 1)), None).unwrap();
    assert_eq!(apply_splices("", &r.splices), "|   |   |\n");
    let t = "text more\n";
    let r = create_table(&doc(t), 4, Some((2, 2)), None).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "text\n|---+---|\n|   |   |\n|   |   |\n more\n");
}

#[test]
fn convert_region_csv_and_tabs() {
    let conv = |t: &str, from: usize, to: usize| {
        let r = create_table(&doc(t), from, None, Some(from..to)).unwrap();
        (apply_splices(t, &r.splices), r.caret)
    };
    assert_eq!(conv("a,b,c\n1,2,3\n", 0, 12), ("| a | b | c |\n| 1 | 2 | 3 |\n".to_string(), 0));
    assert_eq!(conv("a\tb\tc\n1\t2\t3\nx\n", 0, 14), ("| a | b | c |\n| 1 | 2 | 3 |\n| x |   |   |\n".to_string(), 2));
    assert_eq!(conv("a\t\tc\n1\t2\t\n", 0, 11).0, "| a |   | c |\n| 1 | 2 |   |\n");
    assert_eq!(conv("one two  three\n1 2 3\n", 0, 21).0, "| one | two | three |\n|   1 |   2 |     3 |\n");
    assert_eq!(conv("a,\"b,c\",d\n1,2,3\n", 0, 16).0, "| a | b,c | d |\n| 1 |   2 | 3 |\n");
    // Only the named lines, and the caret is at the first one.
    assert_eq!(conv("x\na,b\ny\n", 2, 6), ("x\n| a | b |\ny\n".to_string(), 2));
    // Indent is dropped, CRLF and a missing final newline are kept or completed.
    assert_eq!(conv("  a,b\n  1,2\n", 0, 12).0, "| a | b |\n| 1 | 2 |\n");
    assert_eq!(conv("a,b\r\n1,2\r\n", 0, 10).0, "| a | b |\r\n| 1 | 2 |\r\n");
    // A table next to the region is realigned with it.
    assert_eq!(conv("| a | b |\n| 1 | 2 |\n", 0, 20), ("|   |   | a |   |   | b |   |\n|   |   | 1 |   |   | 2 |   |\n".to_string(), 2));
    assert_eq!(create_table(&doc(""), 0, None, Some(0..0)), Err(OpError::NothingToConvert));
}

#[test]
fn create_uses_file_line_ending() {
    let t = "text\r\n\r\n";
    let r = create_table(&doc(t), 6, Some((2, 2)), None).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "text\r\n|   |   |\r\n|---+---|\r\n|   |   |\r\n\r\n");
    assert_eq!(r.caret, 6);
    // Converted CRLF lines keep theirs, and a BOM stays first.
    let b = "\u{feff}a,b\n1,2\n";
    let r = create_table(&doc(b), 3, None, Some(3..11)).unwrap();
    assert_eq!(apply_splices(b, &r.splices), "\u{feff}| a | b |\n| 1 | 2 |\n");
    assert!(r.caret >= 3);
    let r = create_table(&doc("\u{feff}"), 3, Some((1, 1)), None).unwrap();
    assert_eq!(apply_splices("\u{feff}", &r.splices), "\u{feff}|   |\n");
    assert_eq!(r.caret, 3);
}

/// Every op, from every offset of generated tables (indented, ruled, short rows, wide characters,
/// CRLF, BOM, a missing final newline): the splices touch only the table's lines, and the text
/// around the table is byte for byte the same.
#[test]
fn splices_stay_in_table() {
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let cell = ["a", "bbb", "12", "日本", "é", "", "3.5", "<r>"];
    let ops: [(&str, Op); 14] = [
        ("insert column", ins_col),
        ("delete column", del_col),
        ("row up", row_up),
        ("row down", row_down),
        ("column left", col_left),
        ("column right", col_right),
        ("tab", tab),
        ("s-tab", s_tab),
        ("ret", ret),
        ("row above", row_above),
        ("row below", row_below),
        ("delete", delete_row),
        ("hline", hline),
        ("hline+move", hline_move),
    ];
    let mut ran = 0;
    for _ in 0..250 {
        let bom = next(4) == 0;
        let mut text = String::from(if bom { "\u{feff}" } else { "" });
        text.push_str("intro\n");
        if next(3) == 0 {
            text.push_str("- item\n");
        }
        let indent = " ".repeat(next(3) as usize * 2);
        for _ in 0..next(5) + 1 {
            if next(4) == 0 {
                text.push_str(&format!("{indent}|---+---|\n"));
                continue;
            }
            text.push_str(&indent);
            for _ in 0..next(4) + 1 {
                text.push_str(&format!("| {} ", cell[next(cell.len() as u64) as usize]));
            }
            if next(5) != 0 {
                text.push('|');
            }
            text.push('\n');
        }
        let end = text.len();
        text.push_str("#+TBLFM: $2=1\nafter\n");
        if next(3) == 0 {
            // Table at the end of the file, maybe without a final newline.
            text.truncate(end);
            if next(2) == 0 {
                text.pop();
            }
        }
        if next(4) == 0 {
            text = text.replace('\n', "\r\n");
        }
        let d = doc(&text);
        for at in 0..=text.len() {
            let mut fl = at;
            while !text.is_char_boundary(fl) {
                fl -= 1;
            }
            let Some(tb) = table_at(&d, fl) else { continue };
            for size in [None, Some((2, 3))] {
                let r = create_table(&d, at, size, None).unwrap();
                assert!(r.splices.iter().all(|s| s.from == s.to), "create at {at}");
                apply_splices(&text, &r.splices);
            }
            if at + 4 <= text.len() {
                let _ = convert_region(&d, at..at + 4);
            }
            let _ = convert_region(&d, 0..at);
            for (name, f) in &ops {
                let Ok(r) = f(&d, at) else { continue };
                ran += 1;
                for s in &r.splices {
                    assert!(
                        s.from >= tb.range.start && s.to <= tb.range.end,
                        "{name} at {at} in {text:?}: splice {s:?} outside {:?}",
                        tb.range
                    );
                }
                let out = apply_splices(&text, &r.splices);
                assert_eq!(&out[..tb.range.start], &text[..tb.range.start], "{name} at {at}: head");
                let tail = &text[tb.range.end..];
                assert!(out.ends_with(tail), "{name} at {at}: tail");
                assert!(out.is_char_boundary(r.caret), "{name} at {at}: caret not on a boundary");
                // Deleting the only row leaves the caret on the line before the table.
                let low = if *name == "delete" { 0 } else { tb.range.start };
                assert!(r.caret >= low && r.caret <= out.len(), "{name} at {at}: caret");
                if bom {
                    assert!(out.starts_with('\u{feff}') && r.caret >= 3, "{name} at {at}: BOM");
                }
            }
        }
    }
    assert!(ran > 2000, "only {ran} runs");
}

#[test]
fn delete_column_unterminated_row() {
    let cases = [
        ("| a | b | c\n| 1 | 2 | 3 |\n", (1, 11), "| a | b |\n| 1 | 2 |\n"),
        ("| a | b\n| 1 | 2 |\n", (1, 7), "| a |\n| 1 |\n"),
        ("| a | b |  x\n", (1, 11), "| a | b |\n"),
    ];
    for (t, (l, c), want) in cases {
        let (out, _) = run(t, l, c, del_col);
        assert_eq!(out, want, "{t:?}");
    }
}

#[test]
fn non_boundary_offsets_do_not_panic() {
    let t = "| é | 日本 |\n| 1 | 2 |\n";
    let d = doc(t);
    for at in 0..=t.len() {
        let _ = (realign(&d, at), tab(&d, at), s_tab(&d, at), ret(&d, at), ins_col(&d, at), del_col(&d, at));
        let _ = (row_up(&d, at), row_down(&d, at), col_left(&d, at), col_right(&d, at), row_above(&d, at));
        let _ = (row_below(&d, at), delete_row(&d, at), hline(&d, at), hline_move(&d, at));
        let _ = (convert_region(&d, at..t.len()), convert_region(&d, 0..at));
    }
}
