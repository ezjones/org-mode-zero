use crate::common::*;
use org_core::*;

#[test] fn demote_subtree_touches_only_stars() {
    let t = "* A\n** B\ntext * not\n* C\n";
    assert_eq!(run(t, |d| demote_subtree(d, 0)), "** A\n*** B\ntext * not\n* C\n");
}
#[test] fn promote_top_level_errors() { assert_eq!(err("* A\n", |d| promote(d, 0)), OpError::AlreadyTopLevel); }
#[test] fn demote_has_no_cap() { let t = format!("{} x\n", "*".repeat(40)); assert!(run(&t, |d| demote(d, 0)).starts_with(&"*".repeat(41))); }
#[test] fn move_swaps_whole_subtrees_with_their_blank_lines() {
    let t = "* A\na\n\n* B\nb\n";
    assert_eq!(run(t, |d| move_down(d, 0)), "* B\nb\n* A\na\n\n");
}
#[test] fn move_past_superior_level_is_no_sibling() {
    assert_eq!(err("* A\n*** deep\n** mid\n", |d| move_down(d, 4)), OpError::NoSibling);
}
#[test] fn move_up_first_sibling_errors() { assert_eq!(err("* A\n* B\n", |d| move_up(d, 0)), OpError::NoSibling); }
// Review Focus 3
#[test] fn move_up_last_subtree_without_final_newline() {
    assert_eq!(run("* A\n* B", |d| move_up(d, 4)), "* B\n* A\n");
}
// Review Focus 1
#[test] fn insert_heading_uses_crlf() {
    assert_eq!(run("* A\r\nx\r\n", |d| Ok(insert_heading(d, 0))), "* A\r\nx\r\n* \r\n");
}
// Review Focus 2
#[test] fn bom_stays_first() {
    assert_eq!(run("\u{FEFF}* A\n* B\n", |d| move_up(d, 7)), "\u{FEFF}* B\n* A\n");
}
// Review Focus 3
#[test] fn insert_heading_after_last_line_without_newline() {
    assert_eq!(run("* A\nx", |d| Ok(insert_heading(d, 0))), "* A\nx\n* \n");
    assert_eq!(run("text", |d| Ok(insert_heading(d, 0))), "text\n* \n");
}
#[test] fn delete_subtree_removes_children() { assert_eq!(run("* A\n** a\n* B\n", |d| delete_subtree(d, 0)), "* B\n"); }
#[test] fn caret_off_heading_errors() { assert_eq!(err("pre\n* A\n", |d| demote(d, 0)), OpError::NotOnHeading); }
#[test] fn demote_then_promote_is_identity_on_the_journal() {
    let j = org_fixtures::journal(300_000, 3);
    let d = Document::parse(j.clone(), &Defaults::default());
    for h in d.outline.headlines.iter().step_by(17) {
        let once = run(&j, |d| demote_subtree(d, h.line_start));
        assert_eq!(run(&once, |d| promote_subtree(d, h.line_start)), j);
    }
}

#[test] fn promote_and_demote_single_touch_only_that_line() {
    let t = "* A\n** B\n*** C\n";
    assert_eq!(run(t, |d| demote(d, 4)), "* A\n*** B\n*** C\n");
    assert_eq!(run(t, |d| promote(d, 4)), "* A\n* B\n*** C\n");
}
#[test] fn promote_subtree_on_level_one_child_errors() {
    assert_eq!(err("* A\n** B\n", |d| promote_subtree(d, 0)), OpError::AlreadyTopLevel);
}
#[test] fn promote_subtree_level_two_ok() {
    assert_eq!(run("* A\n** B\n*** C\n", |d| promote_subtree(d, 4)), "* A\n* B\n** C\n");
}
#[test] fn move_up_subtree_with_children() {
    let t = "* A\na\n* B\n** b\nbb\n";
    assert_eq!(run(t, |d| move_up(d, 8)), "* B\n** b\nbb\n* A\na\n");
}
#[test] fn delete_last_subtree() {
    assert_eq!(run("* A\n* B\n** b", |d| delete_subtree(d, 4)), "* A\n");
}
#[test] fn insert_heading_in_preamble_is_level_one_at_preamble_end() {
    assert_eq!(run("#+title: x\n* A\n", |d| Ok(insert_heading(d, 0))), "#+title: x\n* \n\n* A\n");
}
#[test] fn insert_heading_same_level_as_current() {
    assert_eq!(run("** A\nx\n** B\n", |d| Ok(insert_heading(d, 0))), "** A\nx\n** \n** B\n");
    assert_eq!(run("* A\n*** deep\n", |d| Ok(insert_heading(d, 4))), "* A\n*** deep\n*** \n");
}
#[test] fn insert_heading_after_subtree_with_children() {
    assert_eq!(run("* A\n** a\n* B\n", |d| Ok(insert_heading(d, 0))), "* A\n** a\n* \n* B\n");
}
#[test] fn insert_heading_caret_after_stars() {
    let (t, c) = run_caret("* A\n", |d| Ok(insert_heading(d, 0)));
    assert_eq!(t, "* A\n* \n"); assert_eq!(c, 6);
    let (t, c) = run_caret("* A", |d| Ok(insert_heading(d, 0)));
    assert_eq!(t, "* A\n* \n"); assert_eq!(c, 6);
}
#[test] fn move_down_caret_follows_heading() {
    let (t, c) = run_caret("* A\n* B\nb\n", |d| move_down(d, 0));
    assert_eq!(t, "* B\nb\n* A\n"); assert_eq!(c, 6);
    let (t, c) = run_caret("* A\n* B\n", |d| move_up(d, 4));
    assert_eq!(t, "* B\n* A\n"); assert_eq!(c, 0);
}
#[test] fn move_crlf() {
    assert_eq!(run("* A\r\n* B", |d| move_up(d, 5)), "* B\r\n* A\r\n");
    assert_eq!(run("* A\r\na\r\n* B\r\n", |d| move_down(d, 0)), "* B\r\n* A\r\na\r\n");
}
#[test] fn bom_survives_every_op() {
    let t = "\u{FEFF}* A\n* B\n";
    assert_eq!(run(t, |d| demote(d, 3)), "\u{FEFF}** A\n* B\n");
    assert_eq!(run(t, |d| move_down(d, 3)), "\u{FEFF}* B\n* A\n");
    assert_eq!(run(t, |d| delete_subtree(d, 3)), "\u{FEFF}* B\n");
    assert_eq!(run(t, |d| Ok(insert_heading(d, 3))), "\u{FEFF}* A\n* \n* B\n");
    assert_eq!(run("\u{FEFF}pre\n* A\n", |d| Ok(insert_heading(d, 0))), "\u{FEFF}pre\n* \n\n* A\n");
}
#[test] fn apply_splices_sorts_and_allows_insert_at_removal_start() {
    let s = vec![
        Splice { from: 2, to: 4, insert: String::new() },
        Splice { from: 2, to: 2, insert: "X".into() },
    ];
    assert_eq!(apply_splices("abcdef", &s), "abXef");
}
#[test] #[should_panic] fn apply_splices_panics_on_overlap() {
    let s = vec![
        Splice { from: 1, to: 4, insert: String::new() },
        Splice { from: 3, to: 5, insert: String::new() },
    ];
    apply_splices("abcdef", &s);
}
#[test] fn error_messages_exist() {
    for e in [OpError::AlreadyTopLevel, OpError::NoSibling, OpError::NotOnHeading, OpError::InvalidTarget, OpError::NoTodoKeywords, OpError::IntoOwnSubtree] {
        assert!(!e.message().is_empty());
    }
}

// Emacs 30.2 bytes for `org-insert-heading-respect-content` (auto blank handling).
#[test] fn emacs_insert_blank_separated_adds_blank_after() {
    let t = "* A\na\n\n* B\nb\n\n* C\n";
    assert_eq!(run(t, |d| Ok(insert_heading(d, 0))), "* A\na\n\n* \n\n* B\nb\n\n* C\n");
}
#[test] fn emacs_insert_eof_without_newline_ends_with_newline() {
    assert_eq!(run("* A\na", |d| Ok(insert_heading(d, 0))), "* A\na\n* \n");
    assert_eq!(run("text", |d| Ok(insert_heading(d, 0))), "text\n* \n");
}
#[test] fn emacs_insert_preamble_adds_blank_after() {
    assert_eq!(run("#+TITLE: t\npre\n* A\n", |d| Ok(insert_heading(d, 11))), "#+TITLE: t\npre\n* \n\n* A\n");
    assert_eq!(run("pre\n\n\n* A\n", |d| Ok(insert_heading(d, 0))), "pre\n\n* \n\n\n* A\n");
    assert_eq!(run("pre\n\n", |d| Ok(insert_heading(d, 0))), "pre\n* \n");
}
#[test] fn emacs_insert_blank_before_when_heading_has_one() {
    assert_eq!(run("* A\nx\n\n* B\ny\n", |d| Ok(insert_heading(d, 9))), "* A\nx\n\n* B\ny\n\n* \n");
}
#[test] fn emacs_insert_blank_separated_crlf() {
    let t = "* A\r\na\r\n\r\n* B\r\n";
    assert_eq!(run(t, |d| Ok(insert_heading(d, 0))), "* A\r\na\r\n\r\n* \r\n\r\n* B\r\n");
}
