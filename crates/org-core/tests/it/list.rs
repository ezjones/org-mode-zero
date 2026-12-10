use org_core::*;

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}
fn at(t: &str, needle: &str) -> usize {
    t.find(needle).unwrap_or_else(|| panic!("{needle:?} not in text"))
}
fn items(t: &str, needle: &str) -> Vec<Item> {
    list_of(&doc(t), at(t, needle)).expect("no list")
}
fn ctx(t: &str, needle: &str) -> LineContext {
    context_at(&doc(t), at(t, needle))
}

#[test]
fn bullets_recognised() {
    let t = "- a\n+ b\n  * c\n1. d\n2) e\n";
    let d = doc(t);
    let top = list_of(&d, 0).unwrap();
    assert_eq!(top.len(), 5, "- + and the numbered ones are siblings at indent 0; `  * c` nests");
    assert_eq!(top[0].bullet, Bullet::Dash);
    assert_eq!(top[1].bullet, Bullet::Plus);
    assert_eq!(top[2].parent, Some(1));
    assert_eq!(top[3].bullet, Bullet::Dot(1));
    assert_eq!(top[4].bullet, Bullet::Paren(2));
    let t2 = "1. d\n2) e\n  * c\n";
    let l = items(t2, "1.");
    assert_eq!(l[0].bullet, Bullet::Dot(1));
    assert_eq!(l[1].bullet, Bullet::Paren(2));
    assert_eq!(l[2].bullet, Bullet::Star);
    assert_eq!(l[2].indent, 2);
}

#[test]
fn counter_checkbox_tag_cookie() {
    let t = "1. [@3] [X] term :: text [1/2]\n- [ ] a\n- [-] b\n- [@7] c\n";
    let l = items(t, "1.");
    assert_eq!(l[0].counter, Some(3));
    assert_eq!(l[0].check, Check::Done);
    assert_eq!(&t[l[0].tag.clone().unwrap()], "term");
    assert_eq!(&t[l[0].cookie.clone().unwrap()], "[1/2]");
    assert_eq!(l[1].check, Check::Empty);
    assert_eq!(l[2].check, Check::Partial);
    assert_eq!(l[3].counter, Some(7));
    assert_eq!(l[3].check, Check::None);
    assert!(l[3].tag.is_none() && l[3].cookie.is_none());
}

#[test]
fn star_at_column_zero_is_heading() {
    let t = "* A\n * a\n";
    assert!(matches!(ctx(t, "* A"), LineContext::Heading(0)));
    assert!(matches!(ctx(t, " * a"), LineContext::ListItem(0)));
    let t2 = "* A\n* B\n";
    assert!(list_of(&doc(t2), at(t2, "* B")).is_none());
}

#[test]
fn nesting_by_indent() {
    let t = "- a\n  - b\n    - c\n  - d\n- e\n";
    let l = items(t, "- b");
    assert_eq!(l.len(), 5);
    assert_eq!(l[0].parent, None);
    assert_eq!(l[0].children, vec![1, 3]);
    assert_eq!(l[1].parent, Some(0));
    assert_eq!(l[1].children, vec![2]);
    assert_eq!(l[2].parent, Some(1));
    assert_eq!(l[3].parent, Some(0));
    assert_eq!(l[4].parent, None);
    assert_eq!(l[2].indent, 4);
}

#[test]
fn blank_line_ends_list() {
    let one = "- a\n\n- b\n";
    assert_eq!(items(one, "- a").len(), 2, "one blank keeps the list");
    let two = "- a\n\n\n- b\n";
    assert_eq!(items(two, "- a").len(), 1, "two blanks end it");
    assert_eq!(items(two, "- b").len(), 1);
    let para = "- a\n\n  more of a\n- b\n";
    let l = items(para, "- a");
    assert_eq!(l.len(), 2);
    assert!(matches!(ctx(para, "  more"), LineContext::ListItem(0)));
    let out = "- a\n\npara\n";
    assert!(matches!(ctx(out, "para"), LineContext::Text));
    assert_eq!(items(out, "- a").len(), 1);
}

#[test]
fn item_in_src_block_is_text() {
    let t = "#+begin_src sh\n- x\n#+end_src\n";
    assert!(list_of(&doc(t), at(t, "- x")).is_none());
    assert!(matches!(ctx(t, "- x"), LineContext::Text));
    let unclosed = "#+begin_src sh\n- x\n";
    assert!(list_of(&doc(unclosed), at(unclosed, "- x")).is_some(), "unclosed block is plain text");
    assert!(matches!(ctx(unclosed, "- x"), LineContext::ListItem(0)));
    let closed_after_heading = "* A\n#+begin_src\n- x\n* B\n#+end_src\n";
    assert!(matches!(ctx(closed_after_heading, "- x"), LineContext::ListItem(0)));
    let drawer = ":LOGBOOK:\n- note\n:END:\n";
    assert!(matches!(ctx(drawer, "- note"), LineContext::Text));
}

#[test]
fn heading_ends_list() {
    let t = "* A\n- a\n- b\n* B\n- c\n";
    assert_eq!(items(t, "- a").len(), 2);
    assert_eq!(items(t, "- c").len(), 1);
}

#[test]
fn crlf_and_bom_offsets() {
    let t = "\u{FEFF}* A\r\n- a\r\n  - b\r\n- c\r\n";
    let l = items(t, "- a");
    assert_eq!(l.len(), 3);
    assert_eq!(&t[l[0].range.clone()], "- a\r\n");
    assert_eq!(&t[l[1].range.clone()], "  - b\r\n");
    assert_eq!(&t[l[2].range.clone()], "- c\r\n");
    assert_eq!(item_subtree_range(&l, 0), l[0].range.start..l[1].range.end);
    // offset inside the BOM acts as the first line
    assert!(matches!(context_at(&doc(t), 0), LineContext::Heading(0)));
}

#[test]
fn list_item_at_gives_index() {
    let t = "- a\n- b\n  cont\n";
    let r = list_item_at(&doc(t), at(t, "cont")).unwrap();
    assert_eq!(r.index, 1);
    assert_eq!(r.items.len(), 2);
    assert!(list_item_at(&doc("plain\n"), 0).is_none());
}

#[test]
fn list_at_eof_without_newline() {
    let t = "- a\n- b";
    let l = items(t, "- b");
    assert_eq!(&t[l[1].range.clone()], "- b");
    assert!(matches!(context_at(&doc(t), t.len()), LineContext::ListItem(1)));
}

#[test]
fn context_at_cases() {
    let t = "* H\n- item <2026-11-21 Sat>\n  continuation\n| a | b |\n  | c |\ntext\n#+begin_src\n| x |\n#+end_src\n# - comment\n";
    assert_eq!(ctx(t, "* H"), LineContext::Heading(0));
    assert_eq!(ctx(t, "- item"), LineContext::ListItem(0));
    assert_eq!(ctx(t, "<2026"), LineContext::ListItem(0), "a timestamp does not change the line's kind");
    assert_eq!(ctx(t, "  continuation"), LineContext::ListItem(0));
    assert_eq!(ctx(t, "| a"), LineContext::TableRow);
    assert_eq!(ctx(t, "| c"), LineContext::TableRow);
    assert_eq!(ctx(t, "text"), LineContext::Text);
    assert_eq!(ctx(t, "| x"), LineContext::Text, "in a closed block");
    assert_eq!(ctx(t, "# - comment"), LineContext::Text);
    assert_eq!(context_at(&doc("plain\n"), 2), LineContext::Text);
    assert_eq!(context_at(&doc(""), 0), LineContext::Text);
}

fn check_partition(d: &Document) {
    let t = &d.text;
    let mut lists: Vec<Vec<Item>> = Vec::new();
    let mut off = 0;
    while off <= t.len() {
        if let Some(l) = list_of(d, off) {
            if !lists.iter().any(|x| x[0].range.start == l[0].range.start) {
                lists.push(l);
            }
        }
        match t[off..].find('\n') {
            Some(n) => off += n + 1,
            None => break,
        }
    }
    let mut prev_end = 0;
    for l in &lists {
        assert!(l[0].range.start >= prev_end, "lists overlap in {t:?}");
        let mut pos = l[0].range.start;
        for it in l {
            assert_eq!(it.range.start, pos, "gap or overlap in {t:?}");
            assert!(it.range.end > it.range.start);
            let bom = if t.starts_with('\u{FEFF}') { 3 } else { 0 };
            assert!(it.range.start == bom || t.as_bytes()[it.range.start - 1] == b'\n', "start not line aligned: {t:?}");
            assert!(it.range.end == t.len() || t.as_bytes()[it.range.end - 1] == b'\n', "end not line aligned: {t:?}");
            for c in &it.children {
                assert!(*c < l.len());
            }
            pos = it.range.end;
        }
        prev_end = pos;
    }
}

#[test]
fn list_ranges_partition_lines() {
    let pieces = [
        "- a\n", "  - b\n", "    + c\n", "1. d\n", "2) e\n", "\n", "\n", "text\n", "  more\n", "* H\n", " * s\n",
        "#+begin_src\n", "#+end_src\n", "- [ ] t\n", "  - [X] u [1/2]\n", "k :: v\n", "- k :: v\n", "| t |\n",
        ":LOGBOOK:\n", ":END:\n", "\t- tab\n", "- no newline",
    ];
    for seed in 0..300u64 {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        let n = 3 + (next() % 20) as usize;
        let mut t = String::new();
        for _ in 0..n {
            let p = pieces[(next() % pieces.len() as u64) as usize];
            if t.ends_with("- no newline") {
                break;
            }
            t.push_str(p);
        }
        if seed % 3 == 0 {
            t = t.replace('\n', "\r\n");
        }
        if seed % 5 == 0 {
            t.insert(0, '\u{FEFF}');
        }
        check_partition(&doc(&t));
    }
    // fixtures and random edits of them
    let mut st = 7u64;
    let mut text = org_fixtures::journal(20_000, 3);
    for _ in 0..50 {
        let (r, ins) = org_fixtures::random_edit(&text, &mut st);
        text.replace_range(r, &ins);
        check_partition(&doc(&text));
    }
}
