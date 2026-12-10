use org_core::*;

fn d() -> Defaults {
    Defaults::default()
}

fn parse(t: &str) -> Document {
    Document::parse(t.to_string(), &d())
}

fn sp(from: usize, to: usize, insert: &str) -> Splice {
    Splice { from, to, insert: insert.to_string() }
}

/// Apply one edit and check the incremental result against a full parse.
fn edit(doc: &mut Document, splices: &[Splice]) -> Reparse {
    let expect_text = apply_splices(&doc.text, splices);
    let r = doc.edit(splices, &d());
    assert_eq!(doc.text, expect_text);
    let full = Document::parse(expect_text, &d());
    assert_eq!(doc.outline, full.outline);
    assert_eq!(doc.settings, full.settings);
    assert_eq!(doc.settings, file_settings(&doc.text, &d()));
    assert_eq!(doc.outline, parse_outline(&doc.text, &doc.settings));
    r
}

#[test]
fn typing_in_body_shifts_offsets() {
    let mut doc = parse("* A\nbody\n* B\n");
    let r = edit(&mut doc, &[sp(5, 5, "x")]);
    assert_eq!(r, Reparse { old: 0..9, new_len: 10, heads: 0..1, new_heads: 1, full: false });
    assert_eq!(doc.outline.headlines[1].line_start, 10);
}

#[test]
fn typing_star_space_makes_heading() {
    let mut doc = parse("* A\nbody\n* B\n");
    let r = edit(&mut doc, &[sp(4, 4, "* ")]);
    assert_eq!(r.new_heads, 2);
    assert_eq!(doc.outline.headlines.len(), 3);
}

#[test]
fn deleting_heading_line_merges() {
    let t = "* A\nx\n* B\ny\n* C\n";
    let mut doc = parse(t);
    let from = t.find("* B").unwrap();
    edit(&mut doc, &[sp(from, from + 4, "")]);
    assert_eq!(doc.outline.headlines.len(), 2);
}

#[test]
fn deleting_heading_stars_merges_open_drawer() {
    // A's unclosed drawer is cut by B; once B is no heading, it runs on and closes.
    let t = "* A\n:PROPERTIES:\n:ID: a\n* B\n:END:\n";
    let mut doc = parse(t);
    let from = t.find("* B").unwrap();
    edit(&mut doc, &[sp(from, from + 3, ":ID: b")]);
    assert_eq!(doc.outline.headlines.len(), 1);
    assert!(doc.outline.headlines[0].properties.is_some());
}

#[test]
fn deep_child_becomes_sibling() {
    let mut doc = parse("* A\n*** deep\n** mid\n");
    edit(&mut doc, &[sp(4, 5, "")]);
    assert_eq!(doc.outline.headlines[1].next_sibling, Some(2));
}

#[test]
fn edit_in_preamble_rescans_file_drawer() {
    let mut doc = parse("* A\n");
    edit(&mut doc, &[sp(0, 0, ":PROPERTIES:\n:ID: f1\n:END:\n")]);
    assert_eq!(doc.id(None), Some("f1"));
}

#[test]
fn todo_line_edit_is_full() {
    let t = "#+TODO: A | B\n* A x\n";
    let mut doc = parse(t);
    assert!(doc.outline.headlines[0].keyword.is_some());
    let r = edit(&mut doc, &[sp(8, 13, "X | Y")]);
    assert!(r.full);
    assert!(doc.outline.headlines[0].keyword.is_none());
}

#[test]
fn title_line_edit_not_full() {
    let mut doc = parse("#+TITLE: one\n* A\n");
    let r = edit(&mut doc, &[sp(12, 12, "s")]);
    assert!(!r.full);
    assert_eq!(doc.settings.title.as_deref(), Some("ones"));
}

#[test]
fn crlf_first_line_change_is_full() {
    let mut doc = parse("* A\n* B\n");
    let r = edit(&mut doc, &[sp(3, 3, "\r")]);
    assert!(r.full);
    assert!(doc.outline.crlf);
}

#[test]
fn bom_file_edit() {
    let mut doc = parse("\u{FEFF}* A\nx\n");
    edit(&mut doc, &[sp(7, 7, "y")]);
    assert!(doc.outline.bom);
}

#[test]
fn several_splices_one_edit() {
    let t = "* A\na\n* B\nb\n* C\nc\n* D\nd\n";
    let mut doc = parse(t);
    let r = edit(&mut doc, &[sp(5, 5, "x"), sp(t.find("* C").unwrap(), t.find("c\n").unwrap(), "")]);
    assert_eq!(r.heads, 0..3);
}

fn run_oracle(start: String, n: usize, seed: u64) {
    let mut doc = parse(&start);
    let mut state = seed;
    for step in 0..n {
        let (range, insert) = org_fixtures::random_edit(&doc.text, &mut state);
        let before = doc.text.clone();
        let s = [sp(range.start, range.end, &insert)];
        let expect = apply_splices(&before, &s);
        doc.edit(&s, &d());
        let full = Document::parse(expect.clone(), &d());
        assert_eq!(doc.text, expect, "step {step}");
        assert_eq!(doc.settings, full.settings, "settings, step {step}, edit {range:?} {insert:?} on {before:?}");
        assert_eq!(doc.outline, full.outline, "outline, step {step}, edit {range:?} {insert:?}");
        if doc.text.len() > 4 * start.len().max(1000) {
            doc = parse(&start);
        }
    }
}

#[test]
fn oracle_random_edits() {
    for (name, text) in org_fixtures::edge_cases() {
        eprintln!("edge case {name}");
        run_oracle(text, 200, 7);
    }
    run_oracle(org_fixtures::journal(60_000, 3), 200, 7);
}

#[test]
#[ignore]
fn oracle_random_edits_long() {
    run_oracle(org_fixtures::journal(400_000, 11), 5_000, 7);
}
