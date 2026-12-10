use crate::common::*;
use org_core::*;

#[test] fn refile_into_heading_becomes_last_child() {
    let t = "* Inbox\n** note\nn\n* Projects\n** P1\n";
    assert_eq!(run(t, |d| refile(d, 8, RefileTarget::Heading(2))), "* Inbox\n* Projects\n** P1\n** note\nn\n");
}
#[test] fn refile_relevels_children() {
    let t = "* T\n** U\n* S\n** s1\n";
    assert_eq!(run(t, |d| refile(d, t.find("* S").unwrap(), RefileTarget::Heading(1))), "* T\n** U\n*** S\n**** s1\n");
}
#[test] fn refile_to_file_top_is_level_one_at_end() {
    assert_eq!(run("* A\n** a\n* B\n", |d| refile(d, 4, RefileTarget::FileTop)), "* A\n* B\n* a\n");
}
#[test] fn refile_into_own_subtree_is_invalid() {
    assert_eq!(err("* A\n** B\n", |d| refile(d, 0, RefileTarget::Heading(1))), OpError::InvalidTarget);
}
// Review Focus 3
#[test] fn refile_after_last_line_without_newline() {
    assert_eq!(run("* A\n** a\n* B", |d| refile(d, 4, RefileTarget::Heading(2))), "* A\n* B\n** a\n");
}
// Review Focus 3
#[test] fn refile_source_at_eof_without_newline() {
    assert_eq!(run("* A\n* B\n** b", |d| refile(d, 8, RefileTarget::Heading(0))), "* A\n** b\n* B\n");
}
#[test] fn refile_onto_itself_is_invalid() {
    assert_eq!(err("* A\n* B\n", |d| refile(d, 0, RefileTarget::Heading(0))), OpError::InvalidTarget);
}
#[test] fn extract_then_insert_across_documents_converts_newlines() {
    let src = Document::parse("* A\n** a\nx\n".into(), &Defaults::default());
    let e = extract_subtree(&src, 4).unwrap();
    assert_eq!(apply_splices(&src.text, &[e.removal.clone()]), "* A\n");
    let dst = Document::parse("* T\r\n".into(), &Defaults::default());
    let r = insert_subtree(&dst, RefileTarget::Heading(0), &e.subtree, e.level).unwrap();
    assert_eq!(apply_splices(&dst.text, &r.splices), "* T\r\n** a\r\nx\r\n");
}
#[test] fn cycle_todo_default_and_custom() {
    assert_eq!(run("* A\n", |d| cycle_todo(d, 0)), "* TODO A\n");
    assert_eq!(run("* TODO A\n", |d| cycle_todo(d, 0)), "* DONE A\n");
    assert_eq!(run("* DONE A\n", |d| cycle_todo(d, 0)), "* A\n");
    let t = "#+TODO: NEXT WAIT | DONE\n#+TODO: BUG | FIXED\n* BUG [#A] x :t:\n";
    assert_eq!(run(t, |d| cycle_todo(d, t.find("* BUG").unwrap())), t.replace("BUG [#A]", "FIXED [#A]"));
}
