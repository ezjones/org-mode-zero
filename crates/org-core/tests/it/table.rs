use org_core::*;

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}
fn at(t: &str, needle: &str) -> usize {
    t.find(needle).unwrap_or_else(|| panic!("{needle:?} not in text"))
}
fn table(t: &str, needle: &str) -> Option<Table> {
    table_at(&doc(t), at(t, needle))
}
fn cells<'a>(t: &'a str, row: &TableRow) -> Vec<&'a str> {
    match row {
        TableRow::Cells(c) => c.iter().map(|r| &t[r.clone()]).collect(),
        TableRow::Rule => panic!("rule"),
    }
}

#[test]
fn table_range_stops_at_non_table_line() {
    let t = "intro\n| a | b |\n| c | d |\nafter\n| e |\n";
    let tb = table(t, "| c").unwrap();
    assert_eq!(&t[tb.range.clone()], "| a | b |\n| c | d |\n");
    assert_eq!(tb.rows.len(), 2);
    assert_eq!(table(t, "intro"), None);
    assert_eq!(table(t, "after"), None);
    // Any offset on a row's line, its end included, finds the same table.
    let first = at(t, "| a");
    for o in first..first + 12 {
        assert_eq!(table_at(&doc(t), o).unwrap().range, tb.range, "offset {o}");
    }
    let last = table(t, "| e").unwrap();
    assert_eq!(&t[last.range.clone()], "| e |\n");
    // No trailing newline.
    let t2 = "| a |\n| b |";
    let tb2 = table(t2, "| b").unwrap();
    assert_eq!(tb2.range, 0..t2.len());
}

#[test]
fn rule_rows_recognised() {
    let t = "| h1 | h2 |\n|----+----|\n| a | b |\n|-\n";
    let tb = table(t, "|--").unwrap();
    assert_eq!(tb.rows.len(), 4);
    assert_eq!(tb.rows[1], TableRow::Rule);
    assert_eq!(tb.rows[3], TableRow::Rule);
    assert_eq!(cells(t, &tb.rows[2]), vec![" a ", " b "]);
}

#[test]
fn tblfm_kept_outside_rows() {
    let t = "| 1 | 2 |\n| 3 | 4 |\n#+TBLFM: $2=$1*2\n#+tblfm: @1$1=7\ntext\n";
    let tb = table(t, "| 3").unwrap();
    assert_eq!(tb.rows.len(), 2);
    assert_eq!(&t[tb.range.clone()], "| 1 | 2 |\n| 3 | 4 |\n");
    let f: Vec<&str> = tb.formulas.iter().map(|r| &t[r.clone()]).collect();
    assert_eq!(f, vec!["#+TBLFM: $2=$1*2", "#+tblfm: @1$1=7"]);
    // Not found from the formula line itself.
    assert_eq!(table(t, "#+TBLFM"), None);
    // A TBLFM line that does not follow a table belongs to nothing.
    let t = "| 1 |\ntext\n#+TBLFM: $1=2\n";
    assert!(table(t, "| 1").unwrap().formulas.is_empty());
}

#[test]
fn indented_table() {
    let t = "  | a | b |\n\t|---|\n  | c |\n";
    let tb = table(t, "| c").unwrap();
    assert_eq!(tb.range, 0..t.len());
    assert_eq!(tb.rows.len(), 3);
    assert_eq!(cells(t, &tb.rows[0]), vec![" a ", " b "]);
    assert_eq!(tb.rows[1], TableRow::Rule);
}

#[test]
fn short_row_cells() {
    let t = "| a | b | c |\n| d |\n| e | f\n|\n| g | h |  i\n";
    let tb = table(t, "| d").unwrap();
    assert_eq!(tb.rows.len(), 5);
    assert_eq!(cells(t, &tb.rows[0]).len(), 3);
    assert_eq!(cells(t, &tb.rows[1]), vec![" d "]);
    assert_eq!(cells(t, &tb.rows[2]), vec![" e ", " f"]);
    assert_eq!(cells(t, &tb.rows[3]), Vec::<&str>::new());
    assert_eq!(cells(t, &tb.rows[4]), vec![" g ", " h ", "  i"]);
    // Empty cells are cells.
    let t = "||x||\n";
    assert_eq!(cells(t, &table(t, "x").unwrap().rows[0]), vec!["", "x", ""]);
}

#[test]
fn table_in_src_block_is_text() {
    let t = "#+begin_src org\n| a | b |\n#+end_src\n| c |\n:PROPERTIES:\n| d |\n:END:\n# | e |\n#+begin_example\n| f |\n";
    let d = doc(t);
    assert_eq!(table_at(&d, at(t, "| a")), None);
    assert_eq!(table_at(&d, at(t, "| d")), None);
    assert_eq!(table_at(&d, at(t, "# | e")), None);
    assert!(table_at(&d, at(t, "| c")).is_some());
    // An unclosed block is plain text, so its table line is a table.
    let tb = table_at(&d, at(t, "| f")).unwrap();
    assert_eq!(&t[tb.range.clone()], "| f |\n");
}

#[test]
fn context_table_row_agrees_with_table_at() {
    let t = "#+title: x\n| pre | amble |\n* H\n| a | b |\n|---|\n| c |\n#+TBLFM: $1=1\ntext | not\n- item\n  | in item |\n#+begin_src\n| code |\n#+end_src\n\n| after | blank |\n** Sub\n  | indented |\n";
    let d = doc(t);
    let mut seen = 0;
    for o in 0..=t.len() {
        if !t.is_char_boundary(o) {
            continue;
        }
        let is_row = context_at(&d, o) == LineContext::TableRow;
        let tb = table_at(&d, o);
        assert_eq!(tb.is_some(), is_row, "offset {o} in {:?}", t[..o].lines().last());
        if let Some(tb) = tb {
            assert!(tb.range.contains(&o) || o == t.len() || o == tb.range.end - 1, "offset {o}");
            seen += 1;
        }
    }
    assert!(seen > 20);
    // Every line a table covers is a TableRow.
    for needle in ["| pre", "| a", "|---", "| c", "| in item", "| after", "| indented"] {
        let tb = table(t, needle).unwrap_or_else(|| panic!("{needle}"));
        let mut p = tb.range.start;
        while p < tb.range.end {
            assert_eq!(context_at(&d, p), LineContext::TableRow, "line at {p}");
            p += t[p..].find('\n').unwrap() + 1;
        }
    }
}

#[test]
fn crlf_and_bom_cell_ranges() {
    let t = "\u{feff}| a | b |\r\n|---|\r\n| c |  d\r\n#+TBLFM: $1=1\r\nx\r\n";
    let tb = table(t, "| c").unwrap();
    assert_eq!(tb.range.start, 3);
    assert_eq!(&t[tb.range.clone()], "| a | b |\r\n|---|\r\n| c |  d\r\n");
    assert_eq!(cells(t, &tb.rows[0]), vec![" a ", " b "]);
    assert_eq!(tb.rows[1], TableRow::Rule);
    assert_eq!(cells(t, &tb.rows[2]), vec![" c ", "  d"]);
    assert_eq!(&t[tb.formulas[0].clone()], "#+TBLFM: $1=1");
    // The first line counts as starting after the BOM; offset 0 is still on it.
    assert_eq!(table_at(&doc(t), 0).unwrap().range, tb.range);
}

#[test]
fn display_width_matches_emacs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/table");
    let mut n = 0;
    for e in std::fs::read_dir(&dir).unwrap() {
        let f = e.unwrap().file_name().into_string().unwrap();
        let Some(stem) = f.strip_suffix(".answer") else { continue };
        let cmd = std::fs::read_to_string(dir.join(format!("{stem}.cmd"))).unwrap();
        let Some(arg) = cmd.trim_end_matches('\n').split_once("op=width:").map(|x| x.1) else {
            continue;
        };
        let want: usize = std::fs::read_to_string(dir.join(&f))
            .unwrap()
            .trim_end()
            .strip_prefix("width=")
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(display_width(arg), want, "{stem}: {arg:?}");
        n += 1;
    }
    assert!(n >= 20, "only {n} width goldens");
}

// ---- realign ----

/// Realigns the table holding `needle`'s first occurrence; returns the new text and the caret.
fn align(t: &str, needle: &str) -> (String, usize) {
    let r = realign(&doc(t), at(t, needle)).unwrap();
    (apply_splices(t, &r.splices), r.caret)
}
fn aligned(t: &str) -> String {
    align(t, "|").0
}

#[test]
fn realign_pads_to_widest() {
    assert_eq!(aligned("| a | bbb |\n| cc | d |\n"), "| a  | bbb |\n| cc | d   |\n");
    // Cells are trimmed and re-padded; an unterminated last cell is closed.
    assert_eq!(aligned("|a|b|\n|cc|d\n"), "| a  | b |\n| cc | d |\n");
    // Indentation is kept; rule rows are rebuilt to the new widths; an empty column is one wide.
    assert_eq!(aligned("  | a | bb |\n  |-+-|\n  | ccc | | \n"), "  | a   | bb |\n  |-----+----|\n  | ccc |    |\n");
    assert_eq!(aligned("| abc | |\n| a | 1 |\n"), "| abc |   |\n| a   | 1 |\n");
    // A rule-only table; a lone `|` row becomes empty cells.
    assert_eq!(aligned("|-+-|\n|-----|\n"), "|---+---|\n|---+---|\n");
    assert_eq!(aligned("|\n| a | b |\n"), "|   |   |\n| a | b |\n");
    // Trailing blanks after the last `|` go; `#+TBLFM:` lines are not rows.
    assert_eq!(aligned("| a | b |   \n| ccc | d |\t\n#+TBLFM: $2=1\n"), "| a   | b |\n| ccc | d |\n#+TBLFM: $2=1\n");
}

#[test]
fn numbers_right_aligned_over_fraction() {
    // Half of the non-empty cells being numbers is enough; the rule is `>=`.
    assert_eq!(aligned("| a | 1 |\n| b | 2 |\n| c | xx |\n| d | yy |\n"), "| a |  1 |\n| b |  2 |\n| c | xx |\n| d | yy |\n");
    // Fewer than half: left.
    assert_eq!(aligned("| a | 1 |\n| b | xx |\n| c | yy |\n"), "| a | 1  |\n| b | xx |\n| c | yy |\n");
    // Empty and missing cells and rule rows do not count.
    assert_eq!(aligned("| a | 1 |\n|---+---|\n| b | xx |\n| c |\n"), "| a |  1 |\n|---+----|\n| b | xx |\n| c |    |\n");
    // A cookie does count (as a non-number).
    assert_eq!(aligned("| <5> |\n| 1 |\n| xx |\n"), "| <5> |\n| 1   |\n| xx  |\n");
    // What counts as a number.
    assert_eq!(aligned("| 0x1F |\n| 22 |\n| a |\n"), "| 0x1F |\n|   22 |\n|    a |\n");
    assert_eq!(aligned("| 1e5 |\n| -3.5 |\n| 12abc |\n| 1,5 |\n"), "|   1e5 |\n|  -3.5 |\n| 12abc |\n|   1,5 |\n");
    assert_eq!(aligned("| 1 | x |\n| 22 | y |\n| a | zzz |\n"), "|  1 | x   |\n| 22 | y   |\n|  a | zzz |\n");
}

#[test]
fn cookie_width_and_align() {
    // `<10>` is text of width 4: it neither widens nor truncates; the numbers under it go right.
    assert_eq!(aligned("| <10> | b |\n| 1 | 2 |\n"), "| <10> | b |\n|    1 | 2 |\n");
    assert_eq!(aligned("| <3> | b |\n| abcdefgh | y |\n"), "| <3>      | b |\n| abcdefgh | y |\n");
    // `<r>` and `<l>` force the side, over the numbers rule; `<c>` centres, the left gets the smaller half.
    assert_eq!(aligned("| <r> | <l> | b |\n| 1 | 2 | x |\n| aa | bb | y |\n"), "| <r> | <l> | b |\n|   1 | 2   | x |\n|  aa | bb  | y |\n");
    assert_eq!(aligned("| <c8> | b |\n| ab | y |\n"), "| <c8> | b |\n|  ab  | y |\n");
    assert_eq!(aligned("| <l> | <c> |\n| 12 | 12 |\n| 1 | 1 |\n| xxxx | xxxx |\n"), "| <l>  | <c>  |\n| 12   |  12  |\n| 1    |  1   |\n| xxxx | xxxx |\n");
    // The cookie row is aligned like any row, and may be in any row; the first letter in a column wins.
    assert_eq!(aligned("| <r> | b |\n| 1 | x |\n| xxxxx | y |\n"), "|   <r> | b |\n|     1 | x |\n| xxxxx | y |\n");
    assert_eq!(aligned("| a |\n| <r> |\n| <l> |\n| xxxxx |\n"), "|     a |\n|   <r> |\n|   <l> |\n| xxxxx |\n");
    assert_eq!(aligned("| a |\n| <l> |\n| <r> |\n| xxxxx |\n"), "| a     |\n| <l>   |\n| <r>   |\n| xxxxx |\n");
}

#[test]
fn wide_chars_use_display_width() {
    assert_eq!(aligned("| 名前 | n |\n| 日本語 | 1 |\n| ab | 22 |\n"), "| 名前   |  n |\n| 日本語 |  1 |\n| ab     | 22 |\n");
    // Combining marks take no column, an emoji two, a tab eight.
    assert_eq!(aligned("| e\u{301} | x |\n| ab | y |\n"), "| e\u{301}  | x |\n| ab | y |\n");
    assert_eq!(aligned("| \u{1F600} | x |\n| abcd | y |\n"), "| \u{1F600}   | x |\n| abcd | y |\n");
    assert_eq!(aligned("| a\tb | c |\n| d | e |\n"), "| a\tb | c |\n| d          | e |\n");
}

#[test]
fn short_row_padded() {
    assert_eq!(aligned("| a | b | c |\n| 1 |\n| 2 | 3 |\n"), "| a | b | c |\n| 1 |   |   |\n| 2 | 3 |   |\n");
    assert_eq!(aligned("| a | b | c\n| 1 |\n"), "| a | b | c |\n| 1 |   |   |\n");
}

#[test]
fn realign_changes_only_changed_rows() {
    let t = "x\n| a  | b |\n| cc | d |\n| e |  f |\n| g  | h |\ny\n";
    let r = realign(&doc(t), at(t, "| e")).unwrap();
    assert_eq!(r.splices.len(), 1);
    let s = &r.splices[0];
    assert_eq!(&t[s.from..s.to], "| e |  f |");
    assert_eq!(s.insert, "| e  | f |");
    assert_eq!(apply_splices(t, &r.splices), "x\n| a  | b |\n| cc | d |\n| e  | f |\n| g  | h |\ny\n");
    // A widened column changes the rows it widens, not the one that already fits.
    let t = "| a | b |\n| cc | dd |\n|---+---|\n";
    let r = realign(&doc(t), 0).unwrap();
    assert_eq!(r.splices.len(), 2);
    assert_eq!(apply_splices(t, &r.splices), "| a  | b  |\n| cc | dd |\n|----+----|\n");
}

#[test]
fn aligned_table_gives_no_splices() {
    let t = "| a   | b |\n|-----+---|\n| ccc | d |\n#+TBLFM: $2=1\n";
    let r = realign(&doc(t), at(t, "cc") + 1).unwrap();
    assert!(r.splices.is_empty());
    // The caret still goes to the start of its field's text, as in Emacs.
    assert_eq!(r.caret, at(t, "ccc"));
    assert!(realign(&doc("| a |\n"), 0).unwrap().splices.is_empty());
}

#[test]
fn crlf_table_keeps_crlf() {
    let t = "\u{feff}| a | b |\r\n|---+---|\r\n| 1 | 22 |\r\n#+TBLFM: $2=1\r\ntext\r\n";
    let (out, _) = align(t, "| 1");
    assert_eq!(out, "\u{feff}| a |  b |\r\n|---+----|\r\n| 1 | 22 |\r\n#+TBLFM: $2=1\r\ntext\r\n");
    let t2 = "| a | b |\r\n| 1 | 22 |\r\n";
    let r = realign(&doc(t2), 0).unwrap();
    assert!(!r.splices.is_empty());
    for s in &r.splices {
        assert!(!s.insert.contains(['\r', '\n']));
        assert!(!t2[s.from..s.to].contains(['\r', '\n']));
    }
}

#[test]
fn eof_no_newline() {
    assert_eq!(aligned("| a | b |\n| 1 | 22 |"), "| a |  b |\n| 1 | 22 |");
    assert_eq!(aligned("| a | b |\n| 1 | 22"), "| a |  b |\n| 1 | 22 |");
}

#[test]
fn caret_cell_and_offset_in_cell_kept() {
    // Emacs 30.2 puts point at the start of the text of the field the caret was in (after the
    // blank), whatever the offset in the cell; a caret on the line's end stays on its end, one
    // before the first `|` goes to the line's start; on a rule row `+` counts when reading the
    // caret and only `|` when placing it.
    let t = "| a | bb |\n|ccc| d  |\n|-+-|\n";
    // New text: "| a   | bb |\n| ccc | d  |\n|-----+----|\n"; line 2 starts at 13, line 3 at 26.
    let line2 = at(t, "|ccc");
    for (col, want) in [(0, 13), (1, 15), (4, 15), (5, 21), (7, 21), (9, 21), (10, 25)] {
        assert_eq!(realign(&doc(t), line2 + col).unwrap().caret, want, "col {col}");
    }
    let rule = at(t, "|-+-|");
    for (col, want) in [(0, 26), (1, 27), (2, 27), (3, 38), (4, 38), (5, 38)] {
        assert_eq!(realign(&doc(t), rule + col).unwrap().caret, want, "rule col {col}");
    }
    // Indentation before the first `|`: the line's start.
    let t = "x\n  | a | b |\n  | cc | d |\n";
    let r = realign(&doc(t), at(t, "  | cc")).unwrap();
    let out = apply_splices(t, &r.splices);
    assert_eq!(r.caret, out.find("  | cc").unwrap());
    // Earlier rows that change shift the caret.
    let r = realign(&doc(t), at(t, "| d") + 2).unwrap();
    let out = apply_splices(t, &r.splices);
    assert_eq!(&out[r.caret..r.caret + 1], "d");
    // BOM and CRLF.
    let t = "\u{feff}| a | b |\r\n| 1 | 22 |\r\n";
    let r = realign(&doc(t), at(t, "| 1") + 3).unwrap();
    let out = apply_splices(t, &r.splices);
    assert_eq!(&out[r.caret..r.caret + 1], "1");
    let r = realign(&doc(t), t.find("22 |").unwrap() + 4).unwrap();
    assert_eq!(&apply_splices(t, &r.splices)[r.caret..], "\r\n");
}

#[test]
fn realign_not_in_table() {
    let t = "text\n| a |\n#+TBLFM: $1=1\n* H\n";
    for needle in ["text", "#+TBLFM", "* H"] {
        assert_eq!(realign(&doc(t), at(t, needle)), Err(OpError::NotInTable), "{needle}");
    }
    let t = "#+begin_src\n| a |\n#+end_src\n";
    assert_eq!(realign(&doc(t), at(t, "| a")), Err(OpError::NotInTable));
}

/// Splices stay in the table's rows, one row's text each; the rest is byte for byte.
#[test]
fn realign_splices_stay_in_table() {
    let mut seed = 0x2545f4914f6cdd1du64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let words = ["", "a", "bb", "12", "3.5", "日本", "é", "x y", "<r>", "<c5>", "\u{1F600}"];
    let (mut ran, mut changed) = (0, 0);
    for _ in 0..400 {
        let mut text = String::from(if next(4) == 0 { "\u{feff}pre\n" } else { "pre\n" });
        let indent = " ".repeat(next(3) as usize);
        for _ in 0..next(6) + 1 {
            if next(5) == 0 {
                text.push_str(&format!("{indent}|-{}\n", ["", "+-", "+--+-"][next(3) as usize]));
                continue;
            }
            text.push_str(&indent);
            for _ in 0..next(4) {
                text.push_str(&format!("|{}{}{}", " ".repeat(next(3) as usize), words[next(words.len() as u64) as usize], " ".repeat(next(3) as usize)));
            }
            if next(3) != 0 {
                text.push('|');
            }
            text.push('\n');
        }
        text.push_str("#+TBLFM: $1=1\nafter | text\n* H\n| other |\n");
        if next(3) == 0 {
            text.pop();
        }
        if next(4) == 0 {
            text = text.replace('\n', "\r\n");
        }
        let d = doc(&text);
        let bom = if text.starts_with('\u{feff}') { 3 } else { 0 };
        for o in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
            let Ok(r) = realign(&d, o) else { continue };
            let tb = table_at(&d, o).unwrap();
            ran += 1;
            let mut sorted = r.splices.clone();
            sorted.sort_by_key(|s| (s.from, s.to));
            let mut prev_end = 0;
            for s in &sorted {
                assert!(s.from >= tb.range.start.max(bom) && s.to <= tb.range.end, "{text:?} at {o}: {s:?} outside {:?}", tb.range);
                assert!(s.from >= prev_end, "overlap");
                prev_end = s.to;
                assert!(!text[s.from..s.to].contains(['\n', '\r']) && !s.insert.contains(['\n', '\r']));
                // Whole row text: from the first `|` to the line's end without its line ending.
                assert!(text[s.from..].starts_with('|') && text[..s.from].ends_with([' ', '\n', '\u{feff}']) || s.from == 0);
                assert!(s.to == text.len() || text[s.to..].starts_with(['\n', '\r']), "{text:?} {s:?}");
                changed += 1;
            }
            let out = apply_splices(&text, &r.splices);
            assert!(out.is_char_boundary(r.caret) && r.caret <= out.len());
            assert_eq!(out.matches('\n').count(), text.matches('\n').count());
            assert_eq!(out.matches('\r').count(), text.matches('\r').count());
            assert_eq!(out.starts_with('\u{feff}'), bom == 3);
            // Idempotent.
            let again = realign(&doc(&out), r.caret).unwrap();
            assert!(again.splices.is_empty(), "not idempotent: {text:?} -> {out:?}");
            // Outside the table the text is the same.
            assert_eq!(out[..tb.range.start.max(bom)], text[..tb.range.start.max(bom)]);
            let tail = text.len() - tb.range.end;
            assert_eq!(out[out.len() - tail..], text[tb.range.end..]);
        }
    }
    assert!(ran > 5000 && changed > 500, "ran {ran}, changed {changed}");
}

#[test]
#[ignore]
fn realign_10000_rows_budget() {
    let mut t = String::from("* H\n");
    for i in 0..10_000 {
        t.push_str(&format!("| row{i} | {} | {} |\n", i * 7 % 1000, "x".repeat(i % 13)));
    }
    t.push_str("after\n");
    let d = doc(&t);
    let at = t.find("| row5000").unwrap();
    let mut ms: Vec<f64> = (0..9)
        .map(|_| {
            let s = std::time::Instant::now();
            let r = realign(std::hint::black_box(&d), at).unwrap();
            let e = s.elapsed().as_secs_f64() * 1e3;
            assert!(!r.splices.is_empty());
            e
        })
        .collect();
    ms.sort_by(f64::total_cmp);
    eprintln!("realign 10,000 rows median {:.2} ms", ms[4]);
    assert!(ms[4] < 50.0, "median {:.2} ms over budget 50 ms", ms[4]);
}
