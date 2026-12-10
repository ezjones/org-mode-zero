use org_core::*;
fn fs(t: &str) -> FileSettings { file_settings(t, &Defaults::default()) }
#[test] fn defaults_apply_without_todo_lines() {
    let s = fs("* TODO x\n");
    assert!(s.is_keyword("TODO") && s.is_done("DONE") && !s.is_keyword("NEXT"));
}
#[test] fn todo_lines_replace_defaults_and_strip_fast_keys() {
    let s = fs("#+TODO: NEXT WAIT(w@) | DONE(d) CANCELLED\n#+todo: BUG | FIXED\n");
    assert_eq!(s.todo.len(), 2);
    assert_eq!(s.todo[0].active, ["NEXT", "WAIT"]); assert_eq!(s.todo[0].done, ["DONE", "CANCELLED"]);
    assert!(!s.is_keyword("TODO") && s.is_done("FIXED"));
}
#[test] fn no_bar_means_last_is_done() { let s = fs("#+SEQ_TODO: A B C\n"); assert_eq!(s.todo[0].done, ["C"]); }
#[test] fn startup_last_word_wins() {
    assert_eq!(fs("#+STARTUP: indent overview\n#+STARTUP: show3levels\n").startup, Some(Startup::ShowLevels(3)));
    assert_eq!(fs("#+startup: showeverything\n").startup, Some(Startup::ShowEverything));
    assert_eq!(fs("#+STARTUP: fold\n").startup, Some(Startup::Overview));
    assert_eq!(fs("#+STARTUP: nofold\n").startup, Some(Startup::ShowAll));
}
#[test] fn title_filetags_tags_property() {
    let s = fs("#+TITLE: The Garden\n#+title: Journal\n#+FILETAGS: :plants:beds:\n#+TAGS: work home\n#+PROPERTY: header-args :results output\n");
    assert_eq!(s.title.as_deref(), Some("The Garden Journal"));
    assert_eq!(s.filetags, ["plants", "beds"]); assert_eq!(s.tags, ["work", "home"]);
    assert_eq!(fs("#+TAGS: work(w) home(h) { @a(a) @b }\n").tags, ["work", "home", "@a", "@b"]);
    assert_eq!(s.properties, [("header-args".to_string(), ":results output".to_string())]);
}
#[test] fn keywords_inside_blocks_are_ignored() {
    assert!(fs("#+begin_example\n#+TODO: X | Y\n#+end_example\n").is_keyword("TODO"));
}
#[test] fn crlf_values_exclude_cr() {
    let s = fs("#+TODO: A | B\r\n#+TITLE: T\r\n#+FILETAGS: :x:y:\r\n#+STARTUP: content\r\n");
    assert_eq!(s.todo[0].done, ["B"]);
    assert_eq!(s.title.as_deref(), Some("T"));
    assert_eq!(s.filetags, ["x", "y"]);
    assert_eq!(s.startup, Some(Startup::Content));
}
#[test] fn bom_first_line_is_recognized() {
    let s = fs("\u{FEFF}#+TITLE: Bom\n#+TODO: A | B\n");
    assert_eq!(s.title.as_deref(), Some("Bom"));
    assert!(s.is_keyword("A") && !s.is_keyword("TODO"));
}
