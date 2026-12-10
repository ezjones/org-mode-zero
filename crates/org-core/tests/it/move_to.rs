use org_core::*;

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}
fn mv(t: &str, idx: usize, dest: Dest) -> (String, MoveOp) {
    let d = doc(t);
    let m = move_to(&d, idx, dest).expect("move_to failed");
    (apply_splices(t, &m.op.splices), m)
}
fn mvd(from: std::ops::Range<usize>, to: usize) -> Moved {
    Moved { from, to }
}

#[test]
fn move_to_before_relevels() {
    let (t, m) = mv("* A\n** a1\n* B\n", 1, Dest::Before(0));
    assert_eq!(t, "* a1\n* A\n* B\n");
    assert_eq!(m.moved, vec![mvd(1..2, 0), mvd(0..1, 1)]);
}

#[test]
fn move_to_after_subtree() {
    let (t, m) = mv("* A\n** a\n* B\n** b\n* C\n", 0, Dest::After(2));
    assert_eq!(t, "* B\n** b\n* A\n** a\n* C\n");
    assert_eq!(m.moved, vec![mvd(0..2, 2), mvd(2..4, 0)]);
}

#[test]
fn move_to_into_equals_refile() {
    let text = org_fixtures::journal(200_000, 3);
    let d = doc(&text);
    let n = d.outline.headlines.len();
    assert!(n > 100);
    for j in 0..50 {
        let (i, t) = ((j * 37 + 5) % n, (j * 101 + 11) % n);
        let caret = d.outline.headlines[i].line_start;
        match refile(&d, caret, RefileTarget::Heading(t)) {
            Ok(r) => {
                let m = move_to(&d, i, Dest::Into(t)).expect("move_to");
                assert_eq!(apply_splices(&text, &m.op.splices), apply_splices(&text, &r.splices), "i={i} t={t}");
            }
            Err(_) => assert_eq!(move_to(&d, i, Dest::Into(t)).unwrap_err(), OpError::IntoOwnSubtree),
        }
    }
    for j in 0..10 {
        let i = (j * 53 + 1) % n;
        let r = refile(&d, d.outline.headlines[i].line_start, RefileTarget::FileTop).unwrap();
        let m = move_to(&d, i, Dest::FileTop).unwrap();
        assert_eq!(apply_splices(&text, &m.op.splices), apply_splices(&text, &r.splices), "i={i}");
    }
}

#[test]
fn move_up_down_equal_plan1() {
    let text = org_fixtures::journal(200_000, 3);
    let d = doc(&text);
    let (mut ups, mut downs) = (0, 0);
    for i in 0..d.outline.headlines.len() {
        let h = &d.outline.headlines[i];
        let caret = h.line_start;
        if let Some(p) = h.prev_sibling {
            let want = move_up(&d, caret).unwrap();
            let got = move_to(&d, i, Dest::Before(p)).unwrap();
            assert_eq!(apply_splices(&text, &got.op.splices), apply_splices(&text, &want.splices), "up {i}");
            ups += 1;
        }
        if let Some(n) = h.next_sibling {
            let want = move_down(&d, caret).unwrap();
            let got = move_to(&d, i, Dest::After(n)).unwrap();
            assert_eq!(apply_splices(&text, &got.op.splices), apply_splices(&text, &want.splices), "down {i}");
            downs += 1;
        }
    }
    assert!(ups > 10 && downs > 10);
}

#[test]
fn move_down_deep_is_no_sibling() {
    let d = doc("* A\n*** deep\n** mid\n");
    assert_eq!(d.outline.headlines[1].next_sibling, None);
}

#[test]
fn into_own_subtree_refused() {
    let d = doc("* A\n** a\n");
    assert_eq!(move_to(&d, 0, Dest::Into(1)).unwrap_err(), OpError::IntoOwnSubtree);
    assert_eq!(move_to(&d, 0, Dest::Into(0)).unwrap_err(), OpError::IntoOwnSubtree);
    assert_eq!(move_to(&d, 0, Dest::Before(1)).unwrap_err(), OpError::IntoOwnSubtree);
    assert_eq!(move_to(&d, 0, Dest::After(1)).unwrap_err(), OpError::IntoOwnSubtree);
    assert_eq!(move_to(&d, 0, Dest::Into(9)).unwrap_err(), OpError::InvalidTarget);
}

#[test]
fn noop_is_empty() {
    let t = "* A\n** a\n* B\n";
    let d = doc(t);
    let m = move_to(&d, 2, Dest::After(0)).unwrap();
    assert!(m.op.splices.is_empty() && m.moved.is_empty());
    assert_eq!(m.op.caret, d.outline.headlines[2].line_start);
}

#[test]
fn in_place_relevel() {
    let (t, m) = mv("* A\n* B\n", 1, Dest::Into(0));
    assert_eq!(t, "* A\n** B\n");
    assert!(m.moved.is_empty());
    assert_eq!(m.op.caret, 4);
}

#[test]
fn no_depth_cap() {
    let t = format!("* A\n{} deep\n* B\n", "*".repeat(40));
    let d = doc(&t);
    let m = move_to(&d, 2, Dest::Into(1)).unwrap();
    assert_eq!(apply_splices(&t, &m.op.splices), format!("* A\n{} deep\n{} B\n", "*".repeat(40), "*".repeat(41)));
}

#[test]
fn crlf_and_bom_kept() {
    let t = "\u{feff}* A\r\n** a\r\n* B\r\n";
    let (r, _) = mv(t, 2, Dest::Before(0));
    assert_eq!(r, "\u{feff}* B\r\n* A\r\n** a\r\n");
    let (r, _) = mv(t, 0, Dest::After(2));
    assert_eq!(r, "\u{feff}* B\r\n* A\r\n** a\r\n");
    let (r, _) = mv(t, 1, Dest::FileTop);
    assert_eq!(r, "\u{feff}* A\r\n* B\r\n* a\r\n");
    assert!(r.starts_with('\u{feff}'));
}

#[test]
fn eof_without_newline() {
    let (r, _) = mv("* A\n* B", 1, Dest::Before(0));
    assert_eq!(r, "* B\n* A\n");
    let (r, _) = mv("* A\n** a\n* B", 0, Dest::FileTop);
    assert_eq!(r, "* B\n* A\n** a\n");
    let (r, _) = mv("* A\n* B", 0, Dest::After(1));
    assert_eq!(r, "* B\n* A\n");
}

#[test]
fn insert_at_before_converts_newlines() {
    let d = doc("* X\n");
    let r = insert_at(&d, Dest::Before(0), "* S\r\n** s\r\n", 1).unwrap();
    assert_eq!(apply_splices("* X\n", &r.splices), "* S\n** s\n* X\n");
    let r = insert_at(&d, Dest::Into(0), "** S\r\n*** s\r\n", 2).unwrap();
    assert_eq!(apply_splices("* X\n", &r.splices), "* X\n** S\n*** s\n");
    let t = "* X\r\n";
    let r = insert_at(&doc(t), Dest::FileTop, "* S\n", 1).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "* X\r\n* S\r\n");
    assert_eq!(insert_at(&d, Dest::After(5), "* S\n", 1).unwrap_err(), OpError::InvalidTarget);
}

#[test]
fn insert_todo_heading_first_keyword() {
    let t = "#+TODO: NEXT WAIT | DONE\n* a\n";
    let r = insert_todo_heading(&doc(t), t.len() - 1).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "#+TODO: NEXT WAIT | DONE\n* a\n* NEXT \n");
    assert_eq!(r.caret, t.len() + "* NEXT ".len());

    let t = "#+TODO: A B | C\n#+TODO: X Y | Z\n* Y t\n";
    let r = insert_todo_heading(&doc(t), t.len() - 1).unwrap();
    assert_eq!(apply_splices(t, &r.splices), format!("{t}* X \n"));
    let t = "#+TODO: A B | C\n#+TODO: X Y | Z\n* t\n";
    let r = insert_todo_heading(&doc(t), t.len() - 1).unwrap();
    assert_eq!(apply_splices(t, &r.splices), format!("{t}* A \n"));
    // Before the first heading: level 1 at the end of the preamble.
    let t = "#+TODO: A | C\nprose\n";
    let r = insert_todo_heading(&doc(t), 0).unwrap();
    assert_eq!(apply_splices(t, &r.splices), format!("{t}* A \n"));
    let d = Document::parse("* a\n".into(), &Defaults { todo: vec![], ..Defaults::default() });
    assert_eq!(insert_todo_heading(&d, 0).unwrap_err(), OpError::NoTodoKeywords);
}

#[test]
fn map_offset_cases() {
    let s = |from, to, insert: &str| Splice { from, to, insert: insert.to_string() };
    // An insert before.
    assert_eq!(map_offset(&[s(2, 2, "abc")], 5), 8);
    assert_eq!(map_offset(&[s(2, 2, "abc")], 1), 1);
    // An insert at p pushes p.
    assert_eq!(map_offset(&[s(5, 5, "abc")], 5), 8);
    // A removal spanning p goes to its start.
    assert_eq!(map_offset(&[s(2, 8, "")], 5), 2);
    assert_eq!(map_offset(&[s(2, 8, "xy")], 5), 2);
    // At a removal's end: start plus insert length.
    assert_eq!(map_offset(&[s(2, 8, "")], 8), 2);
    assert_eq!(map_offset(&[s(2, 8, "xy")], 8), 4);
    // At a removal's start it stays; after it, shifts.
    assert_eq!(map_offset(&[s(2, 8, "")], 2), 2);
    assert_eq!(map_offset(&[s(2, 8, "")], 10), 4);
    // Unsorted input and several splices.
    assert_eq!(map_offset(&[s(10, 12, ""), s(0, 0, "ab")], 20), 20);
    assert_eq!(map_offset(&[s(10, 12, ""), s(0, 0, "ab")], 11), 10 + 2 - 0 - 0);
}

#[test]
fn headline_on_line_and_matching() {
    let t = "pre\n* A\nbody\n** b\n";
    let d = doc(t);
    let o = &d.outline;
    assert_eq!(headline_on_line(o, 0), None);
    assert_eq!(headline_on_line(o, 4), Some(0));
    assert_eq!(headline_on_line(o, 6), Some(0));
    assert_eq!(headline_on_line(o, 8), None);
    assert_eq!(headline_on_line(o, 13), Some(1));
    let path = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(heading_matching(o, t, 13, &path(&["A", "b"])), Some(1));
    assert_eq!(heading_matching(o, t, 13, &path(&["b"])), None);
    assert_eq!(heading_matching(o, t, 13, &path(&["A", "x"])), None);
    assert_eq!(heading_matching(o, t, 14, &path(&["A", "b"])), None);
    assert_eq!(heading_matching(o, t, 4, &path(&["A"])), Some(0));
}
