use org_core::*;

/// Text with one `‸` marking the caret: (text without it, caret offset).
fn split(t: &str) -> (String, usize) {
    let at = t.find('‸').expect("caret marker");
    (t.replacen('‸', "", 1), at)
}

fn d(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

/// Run an op; the result text with `‸` at the new caret.
fn run(t: &str, f: impl Fn(&Document, usize) -> Result<OpResult, OpError>) -> String {
    let (text, at) = split(t);
    let r = f(&d(&text), at).expect("op failed");
    let out = apply_splices(&text, &r.splices);
    assert!(out.is_char_boundary(r.caret), "caret inside a char");
    format!("{}‸{}", &out[..r.caret], &out[r.caret..])
}

fn ins(t: &str) -> String {
    run(t, |d, at| insert_item(d, at, false))
}
fn insx(t: &str) -> String {
    run(t, |d, at| insert_item(d, at, true))
}
fn cyc(t: &str) -> String {
    run(t, |d, at| cycle_bullet(d, at))
}

#[test]
fn insert_after_respects_content() {
    assert_eq!(
        ins("- a‸\n  more\n  - n\n- b\n"),
        "- a\n  more\n  - n\n- ‸\n- b\n"
    );
    assert_eq!(
        ins("1. a‸\n   - x\n2. b\n3. c\n"),
        "1. a\n   - x\n2. ‸\n3. b\n4. c\n"
    );
    assert_eq!(
        ins("1. a\n2. b\n   1. x‸\n   2. y\n"),
        "1. a\n2. b\n   1. x\n   2. ‸\n   3. y\n"
    );
}

#[test]
fn insert_with_checkbox_adds_box() {
    assert_eq!(insx("- a‸\n- b\n"), "- a\n- [ ] ‸\n- b\n");
    assert_eq!(ins("- [ ] a‸\n- b\n"), "- [ ] a\n- ‸\n- b\n");
}

#[test]
fn insert_in_description_list_keeps_the_tag_slot() {
    assert_eq!(
        ins("- tag :: text‸\n- other :: more\n"),
        "- tag :: text\n- ‸ :: \n- other :: more\n"
    );
}

#[test]
fn eof_without_newline_gets_one() {
    assert_eq!(ins("- a\n- b‸"), "- a\n- b\n- ‸");
    assert_eq!(ins("- a‸"), "- a\n- ‸");
}

#[test]
fn crlf_insert_uses_crlf() {
    assert_eq!(ins("- a\r\n- b‸\r\n"), "- a\r\n- b\r\n- ‸\r\n");
    assert_eq!(ins("- a\r\n- b‸"), "- a\r\n- b\r\n- ‸");
}

#[test]
fn caret_lands_after_bullet() {
    assert_eq!(ins("  - a‸\n"), "  - a\n  - ‸\n");
    assert_eq!(insx("  - a‸\n"), "  - a\n  - [ ] ‸\n");
}

#[test]
fn caret_before_bullet_text_inserts_before() {
    assert_eq!(ins("- a\n- ‸b\n"), "- a\n- ‸\n- b\n");
    assert_eq!(ins("1. a\n2. ‸b\n"), "1. a\n2. ‸\n3. b\n");
    assert_eq!(ins("  - ‸a\n"), "  - ‸\n  - a\n");
}

#[test]
fn blank_separated_lists_keep_their_blank_lines() {
    assert_eq!(ins("- a‸\n\n- b\n"), "- a\n\n- ‸\n\n- b\n");
    assert_eq!(ins("- a\n\n- b‸\n\ntext\n"), "- a\n\n- b\n\n- ‸\n\ntext\n");
    assert_eq!(ins("- a\n- b‸\n\ntext\n"), "- a\n- b\n- ‸\n\ntext\n");
}

#[test]
fn numbers_are_renumbered_and_siblings_follow_the_first_bullet() {
    assert_eq!(ins("9. a‸\n10. b\n"), "1. a\n2. ‸\n3. b\n");
    assert_eq!(ins("- a‸\n1. b\n"), "- a\n- ‸\n- b\n");
    assert_eq!(ins("1. [@3] a‸\n2. b\n"), "3. [@3] a\n4. ‸\n5. b\n");
}

#[test]
fn bullet_width_change_moves_the_children() {
    // the 9th item becomes the 10th: its bullet is one wider, its child lines move one column right
    let before = "1. a‸\n2. b\n3. c\n4. d\n5. e\n6. f\n7. g\n8. h\n9. i\n   - x\n   more\n";
    let after = "1. a\n2. ‸\n3. b\n4. c\n5. d\n6. e\n7. f\n8. g\n9. h\n10. i\n    - x\n    more\n";
    assert_eq!(ins(before), after);
    // the other way: 10. becomes 1) and the child moves left
    assert_eq!(cyc("10. a‸\n    - x\n"), "1) a‸\n   - x\n");
}

#[test]
fn insert_outside_a_list() {
    // Org does nothing on a text line (inside a block it is not a list).
    let (t, at) = split("#+begin_src org\n- a‸\n#+end_src\n");
    let r = insert_item(&d(&t), at, false).unwrap();
    assert!(r.splices.is_empty());
    assert_eq!(r.caret, at);
    let (t, at) = split("* H‸\n- a\n");
    assert_eq!(insert_item(&d(&t), at, false), Err(OpError::NotInList));
}

#[test]
fn cycle_bullet_whole_list() {
    assert_eq!(cyc("- a‸\n- b\n- c\n"), "+ a‸\n+ b\n+ c\n");
    assert_eq!(
        cyc("- a\n  - b‸\n  - c\n- d\n"),
        "- a\n  + b‸\n  + c\n- d\n"
    );
    assert_eq!(cyc("+ a‸\n+ b\n"), "1. a‸\n2. b\n");
    assert_eq!(cyc("  + a‸\n  + b\n"), "  * a‸\n  * b\n");
    assert_eq!(cyc("  * a‸\n  * b\n"), "  1. a‸\n  2. b\n");
    assert_eq!(cyc("1. a‸\n2. b\n"), "1) a‸\n2) b\n");
    assert_eq!(cyc("1) a‸\n2) b\n"), "- a‸\n- b\n");
    // mixed bullets: all siblings follow the cycled one
    assert_eq!(cyc("- a‸\n+ b\n"), "+ a‸\n+ b\n");
    assert_eq!(cyc("1. [@5] a‸\n2. b\n"), "5) [@5] a‸\n6) b\n");
    assert_eq!(cyc("- [ ] a‸\n- b\n"), "+ [ ] a‸\n+ b\n");
}

#[test]
fn cycle_bullet_width_change_moves_the_children_and_renumbers_the_rest() {
    assert_eq!(cyc("+ a‸\n  more\n  + b\n"), "1. a‸\n   more\n   + b\n");
    assert_eq!(cyc("9) a\n   + b‸\n10) c\n"), "1) a\n   * b‸\n2) c\n");
}

#[test]
fn cycle_bullet_on_a_text_line_makes_an_item() {
    assert_eq!(cyc("text‸ here\n"), "- text‸ here\n");
    assert_eq!(cyc("  text here‸\n"), "  - text here‸\n");
}

#[test]
fn cycle_bullet_on_heading_refused() {
    let (t, at) = split("* H‸\n- a\n");
    assert_eq!(cycle_bullet(&d(&t), at), Err(OpError::NotInList));
    assert_eq!(OpError::NotInList.message(), "Not on a list item");
}

#[test]
fn crlf_and_bom_are_kept() {
    assert_eq!(cyc("- a‸\r\n- b\r\n"), "+ a‸\r\n+ b\r\n");
    assert_eq!(ins("\u{feff}- a‸\n- b\n"), "\u{feff}- a\n- ‸\n- b\n");
}

/// Line range `[first line start, last line end)` the op may touch: the whole list's lines.
#[test]
fn splices_stay_in_item_range() {
    let mut seed = 0x9e3779b97f4a7c15u64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let bullets = ["-", "+", "1.", "2)", "10.", "*"];
    for _ in 0..400 {
        let mut text = String::from("intro\n");
        let before_len = text.len();
        for _ in 0..next(8) + 1 {
            let indent = " ".repeat((next(3) * 2) as usize);
            let b = bullets[next(bullets.len() as u64) as usize];
            text.push_str(&format!("{indent}{b} item{}{}\n", ["", "é", "è", "日", "月"][next(5) as usize], next(9)));
            match next(4) {
                0 => text.push_str(&format!("{indent}  more\n")),
                1 => text.push('\n'),
                _ => {}
            }
        }
        let list_end = text.len();
        text.push_str("after text\n");
        let tail_start = text.len();
        text.push_str("* H\n- later\n");
        if next(3) == 0 {
            text.pop();
        }
        let doc = d(&text);
        for at in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
            let in_list = list_item_at(&doc, at).is_some();
            for r in [insert_item(&doc, at, next(2) == 0), cycle_bullet(&doc, at)] {
                let Ok(r) = r else { continue };
                let out = apply_splices(&text, &r.splices);
                assert!(out.is_char_boundary(r.caret));
                if at >= tail_start {
                    // under the heading: only the later list's lines
                    assert!(
                        r.splices.iter().all(|s| s.from >= tail_start + 4),
                        "{text:?} at {at}"
                    );
                } else if in_list {
                    for s in &r.splices {
                        assert!(
                            s.from >= before_len && s.to <= list_end,
                            "{text:?} at {at}: {s:?}"
                        );
                    }
                    assert!(
                        out.starts_with(&text[..before_len]) && out.ends_with(&text[list_end..]),
                        "{out:?}"
                    );
                } else if !r.splices.is_empty() {
                    // a text line turned into an item: one "- " on the caret's own line
                    let ls = text[..at].rfind('\n').map_or(0, |p| p + 1);
                    let le = text[at..].find('\n').map_or(text.len(), |p| at + p);
                    assert!(
                        r.splices.len() == 1
                            && r.splices[0].insert == "- "
                            && r.splices[0].from >= ls
                            && r.splices[0].from <= le,
                        "{text:?} at {at}"
                    );
                }
            }
        }
    }
}

#[test]
fn shrinking_bullet_keeps_children_under_their_parent() {
    // Emacs 30.2 (org-ctrl-c-minus / org-insert-item): a child never lands at or left of its parent
    assert_eq!(cyc("10. a‸\n - x\n"), "1) a‸\n   - x\n");
    assert_eq!(cyc("9) a‸\n10) b\n  - x\n"), "- a‸\n- b\n  - x\n");
    let out = ins("9. a‸\n10. b\n - x\n");
    assert!(out.ends_with("3. b\n   - x\n"), "{out:?}");
}

#[test]
fn inserted_item_gets_the_clamped_child_indent() {
    // Emacs 30.2 (org-insert-item, org-M-RET-may-split-line nil): the new item is a sibling of the
    // clamped child, so it sits at the same column
    assert_eq!(
        ins("9. a\n10. b\n - ‸x\n"),
        "1. a\n2. b\n   - ‸\n   - x\n"
    );
    assert_eq!(
        ins("9) a\n10) b\n  - x‸\n"),
        "1) a\n2) b\n   - x\n   - ‸\n"
    );
}

fn ind(t: &str) -> String {
    run(t, |d, at| indent_item(d, at, false, false))
}
fn outd(t: &str) -> String {
    run(t, |d, at| indent_item(d, at, false, true))
}
fn ind_tree(t: &str) -> String {
    run(t, |d, at| indent_item(d, at, true, false))
}
fn outd_tree(t: &str) -> String {
    run(t, |d, at| indent_item(d, at, true, true))
}
fn up(t: &str) -> String {
    run(t, |d, at| move_item(d, at, false))
}
fn down(t: &str) -> String {
    run(t, |d, at| move_item(d, at, true))
}
fn err(t: &str, f: impl Fn(&Document, usize) -> Result<OpResult, OpError>) -> OpError {
    let (text, at) = split(t);
    f(&d(&text), at).expect_err("op should be refused")
}

#[test]
fn indent_item_only() {
    // children keep their place: they become siblings of the indented item (org-indent-item)
    assert_eq!(
        ind("- a\n- ‸b\n  - c\n- d\n"),
        "- a\n  - ‸b\n  - c\n- d\n"
    );
    // continuation lines go with the item
    assert_eq!(
        ind("- a\n- ‸b\n  more\n  - c\n"),
        "- a\n  - ‸b\n    more\n  - c\n"
    );
    // under a previous sibling that has children it joins them
    assert_eq!(
        ind("- a\n  - x\n- ‸b\n"),
        "- a\n  - x\n  - ‸b\n"
    );
    // numbered: renumbered on both levels
    assert_eq!(
        ind("1. a\n2. ‸b\n3. c\n"),
        "1. a\n   1. ‸b\n2. c\n"
    );
    assert_eq!(
        ind("10. a\n11. ‸b\n"),
        "1. a\n   1. ‸b\n"
    );
}

#[test]
fn indent_subtree() {
    assert_eq!(
        ind_tree("- a\n- ‸b\n  - c\n- d\n"),
        "- a\n  - ‸b\n    - c\n- d\n"
    );
    assert_eq!(
        ind_tree("1. a\n2. ‸b\n   - x\n3. c\n"),
        "1. a\n   1. ‸b\n      - x\n2. c\n"
    );
    assert_eq!(
        outd_tree("- a\n  - ‸b\n    - x\n  - c\n- d\n"),
        "- a\n- ‸b\n  - x\n  - c\n- d\n"
    );
    // the first item of a top-level list moves the whole list one column
    assert_eq!(
        ind_tree("- ‸a\n  - x\n- b\n"),
        " - ‸a\n   - x\n - b\n"
    );
    assert_eq!(
        outd_tree("  - ‸a\n    - x\n  - b\n"),
        " - ‸a\n   - x\n - b\n"
    );
    assert_eq!(
        err("- ‸a\n- b\n", |d, at| indent_item(d, at, true, true)),
        OpError::OutdentMargin
    );
    assert_eq!(
        err("- a\n  - ‸x\n  - y\n", |d, at| indent_item(d, at, true, false)),
        OpError::IndentFirstOfList
    );
}

#[test]
fn outdent_item_alone() {
    assert_eq!(
        outd("- a\n  - b\n  - ‸c\n- d\n"),
        "- a\n  - b\n- ‸c\n- d\n"
    );
    // later siblings become its children (Org)
    assert_eq!(
        outd("- a\n  - b\n  - ‸c\n  - e\n- d\n"),
        "- a\n  - b\n- ‸c\n  - e\n- d\n"
    );
    assert_eq!(
        outd("- a\n  - ‸b\n  - c\n"),
        "- a\n- ‸b\n  - c\n"
    );
}

#[test]
fn outdent_first_child_refused_message() {
    let e = err("- a\n  - ‸b\n    - x\n  - c\n", |d, at| {
        indent_item(d, at, false, true)
    });
    assert_eq!(e, OpError::OutdentNeedsChildren);
    assert_eq!(e.message(), "Cannot outdent an item without its children");
    // even as the last child
    assert_eq!(
        err("- a\n  - ‸b\n    - x\n", |d, at| indent_item(d, at, false, true)),
        OpError::OutdentNeedsChildren
    );
    let e = err("- a\n- ‸b\n", |d, at| indent_item(d, at, false, true));
    assert_eq!(e, OpError::OutdentTop);
    assert_eq!(e.message(), "Cannot outdent top-level items");
    let e = err("- ‸a\n- b\n", |d, at| indent_item(d, at, false, false));
    assert_eq!(e, OpError::IndentFirstItem);
    assert_eq!(
        e.message(),
        "At first item: use S-M-<left/right> to move the whole list"
    );
    // a refused op changes nothing; off the item's own line is "Not at an item"
    let e = err("- a\n- b\n  mo‸re\n", |d, at| indent_item(d, at, false, false));
    assert_eq!(e, OpError::NotAtItem);
    assert_eq!(e.message(), "Not at an item");
    assert_eq!(
        err("te‸xt\n- a\n", |d, at| move_item(d, at, true)),
        OpError::NotAtItem
    );
}

#[test]
fn move_down_with_children() {
    assert_eq!(
        down("- ‸a\n  - x\n  more\n- b\n- c\n"),
        "- b\n- ‸a\n  - x\n  more\n- c\n"
    );
    assert_eq!(
        up("- a\n- ‸b\n  - c\n"),
        "- ‸b\n  - c\n- a\n"
    );
    // blank lines stay where they are: they separate, they do not travel
    assert_eq!(
        down("- ‸a\n\n- b\n- c\n"),
        "- b\n\n- ‸a\n- c\n"
    );
    assert_eq!(
        up("- a\n\n- ‸b\n\ntext\n"),
        "- ‸b\n\n- a\n\ntext\n"
    );
    // only siblings of the same parent swap
    assert_eq!(
        down("- p\n  - ‸a\n  - b\n- q\n"),
        "- p\n  - b\n  - ‸a\n- q\n"
    );
    // bullets follow the first sibling
    assert_eq!(up("- a\n+ ‸b\n"), "+ ‸b\n+ a\n");
}

#[test]
fn move_up_at_top_message() {
    let e = err("- ‸a\n- b\n", |d, at| move_item(d, at, false));
    assert_eq!(e, OpError::CannotMoveUp);
    assert_eq!(e.message(), "Cannot move this item further up");
    let e = err("- a\n- ‸b\n", |d, at| move_item(d, at, true));
    assert_eq!(e, OpError::CannotMoveDown);
    assert_eq!(e.message(), "Cannot move this item further down");
    // the first child does not swap with its parent's sibling
    assert_eq!(
        err("- p\n  - ‸a\n  - b\n- q\n", |d, at| move_item(d, at, false)),
        OpError::CannotMoveUp
    );
    assert_eq!(
        err("- p\n  - ‸a\n- q\n", |d, at| move_item(d, at, true)),
        OpError::CannotMoveDown
    );
}

#[test]
fn numbered_moves_renumber() {
    assert_eq!(
        up("1. a\n2. b\n3. ‸c\n"),
        "1. a\n2. ‸c\n3. b\n"
    );
    assert_eq!(
        down("1. ‸a\n   - x\n2. b\n3. c\n"),
        "1. b\n2. ‸a\n   - x\n3. c\n"
    );
    // a counter sets the number
    assert_eq!(
        up("1. a\n2. [@5] ‸b\n3. c\n"),
        "5. [@5] ‸b\n6. a\n7. c\n"
    );
}

#[test]
fn caret_follows_item() {
    assert_eq!(up("- a\n- b‸cd\n"), "- b‸cd\n- a\n");
    assert_eq!(
        down("- a‸bc\n  - x\n- b\n"),
        "- b\n- a‸bc\n  - x\n"
    );
    // a caret at the line start stays at the line start
    assert_eq!(down("‸- a\n- b\n"), "- b\n‸- a\n");
    assert_eq!(up("- a\n‸- b\n"), "‸- b\n- a\n");
    // indent and outdent: the caret keeps its place in the item's text
    assert_eq!(ind("- a\n- bc‸d\n"), "- a\n  - bc‸d\n");
    assert_eq!(outd("- a\n  - bc‸d\n  - e\n"), "- a\n- bc‸d\n  - e\n");
    // at the line start it stays; before a renumbered bullet it lands after it (Emacs 30.2)
    assert_eq!(ind("- a\n‸- b\n"), "- a\n‸  - b\n");
    assert_eq!(ind("1. a\n‸2. b\n"), "1. a\n   1. ‸b\n");
}

#[test]
fn crlf_and_no_trailing_newline() {
    assert_eq!(down("‸- a\r\n- b\r\n"), "- b\r\n‸- a\r\n");
    assert_eq!(down("‸- a\r\n- b"), "- b\r\n‸- a");
    assert_eq!(down("‸- a\n- b"), "- b\n‸- a");
    assert_eq!(up("- a\n‸- b"), "‸- b\n- a");
    assert_eq!(ind("- a\r\n- ‸b\r\n"), "- a\r\n  - ‸b\r\n");
    assert_eq!(ind("- a\r\n- ‸b"), "- a\r\n  - ‸b");
    assert_eq!(
        outd("- a\r\n  - ‸b\r\n    more\r\n"),
        "- a\r\n- ‸b\r\n  more\r\n"
    );
    assert_eq!(
        down("\u{feff}‸- a\n- b\n"),
        "\u{feff}- b\n‸- a\n"
    );
}

#[test]
fn multibyte_item_text() {
    assert_eq!(up("- é\n- ‸è\n"), "- ‸è\n- é\n");
    assert_eq!(down("- ‸é\n- è\n"), "- è\n- ‸é\n");
    assert_eq!(up("- 日\n- ‸月\n"), "- ‸月\n- 日\n");
    assert_eq!(down("- ‸日\n- 月\n"), "- 月\n- ‸日\n");
    assert_eq!(up("- aé\n- ‸aè\n"), "- ‸aè\n- aé\n");
    assert_eq!(down("- ‸aé\n- aè\n"), "- aè\n- ‸aé\n");
    assert_eq!(ind("- é\n- ‸è\n"), "- é\n  - ‸è\n");
    assert_eq!(ind("- 日\n- ‸月\n"), "- 日\n  - ‸月\n");
    assert_eq!(ind("- aé\n- ‸aè\n"), "- aé\n  - ‸aè\n");
}

/// `s` without leading space and bullet token: what must survive a move or an indent.
fn bare(s: &str) -> String {
    let t = s.trim_start();
    let t = t.strip_prefix(['-', '+', '*']).unwrap_or_else(|| {
        let n = t.bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 && t[n..].starts_with(['.', ')']) {
            &t[n + 1..]
        } else {
            t
        }
    });
    t.trim().to_string()
}

#[test]
fn list_at_byte_zero_shifts_as_a_whole() {
    for t in ["- a\n", "- a\ntext\n", "- a"] {
        let doc = d(t);
        let r = indent_item(&doc, 0, true, false).expect("indent");
        let want = t.replacen("- a", " - a", 1);
        assert_eq!(apply_splices(t, &r.splices), want, "{t:?}");
    }
    let t = "  - a\n";
    let r = indent_item(&d(t), 0, true, true).expect("outdent");
    assert_eq!(apply_splices(t, &r.splices), " - a\n");
}

/// Splices stay in the list's lines, and no content line is lost, duplicated or edited.
#[test]
fn indent_and_move_splices_stay_in_the_list() {
    let mut seed = 0x2545f4914f6cdd1du64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let bullets = ["-", "+", "1.", "2)", "10.", "9."];
    let mut ok = 0;
    for _ in 0..400 {
        let has_intro = next(3) != 0;
        let mut text = String::from(if has_intro { "intro\n" } else { "" });
        for _ in 0..next(8) + 1 {
            let indent = " ".repeat((next(3) * 2) as usize);
            let b = bullets[next(bullets.len() as u64) as usize];
            text.push_str(&format!("{indent}{b} item{}\n", next(9)));
            match next(4) {
                0 => text.push_str(&format!("{indent}  more{}\n", next(9))),
                1 => text.push('\n'),
                _ => {}
            }
        }
        text.push_str("after text\n* H\n- later\n");
        if next(3) == 0 {
            text.pop();
        }
        let crlf = next(4) == 0;
        if crlf {
            text = text.replace('\n', "\r\n");
        }
        let doc = d(&text);
        for at in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
            let results = [
                indent_item(&doc, at, false, false),
                indent_item(&doc, at, false, true),
                indent_item(&doc, at, true, false),
                indent_item(&doc, at, true, true),
                move_item(&doc, at, false),
                move_item(&doc, at, true),
            ];
            for r in results {
                let Ok(r) = r else { continue };
                ok += 1;
                let out = apply_splices(&text, &r.splices);
                assert!(out.is_char_boundary(r.caret), "{text:?} at {at}");
                let nl = if crlf { 2 } else { 1 };
                let intro = if has_intro { "intro".len() + nl } else { 0 };
                let tail = text.find("after text").unwrap();
                let heading = text.find("* H").unwrap();
                if at >= heading {
                    // under the heading: only the later list's lines
                    let later = heading + 2 * nl + 1;
                    assert!(r.splices.iter().all(|s| s.from >= later), "{text:?} at {at}");
                    continue;
                }
                for s in &r.splices {
                    assert!(
                        s.from >= intro && s.to <= tail,
                        "{text:?} at {at}: {s:?}"
                    );
                }
                assert!(out.starts_with(&text[..intro]) && out.ends_with(&text[tail..]), "{out:?}");
                let mut a: Vec<String> = text[intro..tail].lines().map(bare).filter(|s| !s.is_empty()).collect();
                let mut b: Vec<String> = out[intro..out.len() - (text.len() - tail)]
                    .lines()
                    .map(bare)
                    .filter(|s| !s.is_empty())
                    .collect();
                a.sort();
                b.sort();
                assert_eq!(a, b, "{text:?} at {at}");
            }
        }
    }
    assert!(ok > 1000, "only {ok} successful runs");
}
