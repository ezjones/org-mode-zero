use org_core::*;

fn fs(t: &str) -> FileSettings {
    file_settings(t, &Defaults::default())
}
fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}
fn run(t: &str, v: &str) -> String {
    let d = doc(t);
    let r = set_todo_line(&d, v).unwrap();
    apply_splices(t, &r.splices)
}

#[test]
fn fast_keys_and_log_specs_kept() {
    let s = fs("#+TODO: TODO(t) WAIT(w@/!) | DONE(d!) CANCELED(c@)\n");
    let q = &s.todo[0];
    assert_eq!(q.active, ["TODO", "WAIT"]);
    let w = s.keyword("WAIT").unwrap();
    assert_eq!((w.key, w.enter, w.exit), (Some('w'), LogWhat::Note, LogWhat::Time));
    assert_eq!(s.keyword("DONE").unwrap().enter, LogWhat::Time);
    assert_eq!(s.keyword("CANCELED").unwrap().enter, LogWhat::Note);
    let t = s.keyword("TODO").unwrap();
    assert_eq!((t.enter, t.exit, t.key), (LogWhat::None, LogWhat::None, Some('t')));
    assert!(s.has_fast_keys() && s.logs_states());
}

#[test]
fn log_without_key() {
    let s = fs("#+TODO: T(@/!) U(/!) V(!) | D\n");
    let t = s.keyword("T").unwrap();
    assert_eq!((t.key, t.enter, t.exit), (None, LogWhat::Note, LogWhat::Time));
    let u = s.keyword("U").unwrap();
    assert_eq!((u.key, u.enter, u.exit), (None, LogWhat::None, LogWhat::Time));
    let v = s.keyword("V").unwrap();
    assert_eq!((v.key, v.enter, v.exit), (None, LogWhat::Time, LogWhat::None));
    assert!(!fs("#+TODO: A | B\n").logs_states() && !fs("#+TODO: A | B\n").has_fast_keys());
}

#[test]
fn typ_todo_kind() {
    let s = fs("#+TYP_TODO: Fred Sara | DONE\n#+TODO: A | B\n");
    assert_eq!(s.todo[0].kind, SeqKind::Type);
    assert_eq!(s.todo[1].kind, SeqKind::Sequence);
}

#[test]
fn flat_keywords_in_order() {
    let s = fs("#+TODO: A B | C\n#+SEQ_TODO: D | E\n");
    assert_eq!(s.flat_keywords(), ["A", "B", "C", "D", "E"]);
}

#[test]
fn startup_logging_words() {
    let s = fs("#+STARTUP: logdone logdrawer nologstatesreversed\n");
    assert_eq!(s.log, LogSettings { done: LogDone::Time, into_drawer: true, reversed: false });
    let s = fs("#+STARTUP: logdone logdrawer nologstatesreversed\n#+STARTUP: lognotedone\n");
    assert_eq!(s.log.done, LogDone::Note);
    let s = fs("#+STARTUP: lognotedone nologdone\n");
    assert_eq!(s.log.done, LogDone::None);
}

#[test]
fn log_defaults_are_orgs() {
    assert_eq!(fs("* A\n").log, LogSettings { done: LogDone::None, into_drawer: false, reversed: true });
}

#[test]
fn spec_errors() {
    let e = |v: &str| parse_todo_spec(v, SeqKind::Sequence).unwrap_err();
    assert_eq!(e(""), "no keywords");
    assert_eq!(e("A | B | C"), "more than one |");
    assert_eq!(e("A A | B"), "A appears twice");
    assert_eq!(e("A(a) B(a) | C"), "key a is used by A and B");
    assert_eq!(e("A* | B"), "bad keyword A*");
}

#[test]
fn set_line_replaces_value_keeps_key_spelling() {
    assert_eq!(run("#+seq_todo: A | B\r\n* A x\r\n", "X(x) | Y"), "#+seq_todo: X(x) | Y\r\n* A x\r\n");
}

#[test]
fn set_line_inserts_after_top_keywords() {
    assert_eq!(
        run("#+TITLE: t\n#+STARTUP: overview\n* A\n", "NEW | OLD"),
        "#+TITLE: t\n#+STARTUP: overview\n#+TODO: NEW | OLD\n* A\n"
    );
}

#[test]
fn set_line_inserts_after_bom() {
    assert_eq!(run("\u{FEFF}* A\n", "A | B"), "\u{FEFF}#+TODO: A | B\n* A\n");
}

#[test]
fn set_line_crlf_insert() {
    assert_eq!(run("* A\r\n", "A | B"), "#+TODO: A | B\r\n* A\r\n");
}

#[test]
fn set_line_ignores_blocks() {
    let t = "#+begin_example\n#+TODO: X | Y\n#+end_example\n* A\n";
    assert_eq!(run(t, "A | B"), format!("#+TODO: A | B\n{t}"));
}

#[test]
fn set_line_refuses_invalid() {
    assert_eq!(set_todo_line(&doc("* A\n"), "A | B | C"), Err(OpError::InvalidTodoSpec));
}

#[test]
fn apply_then_reparse() {
    let defaults = Defaults::default();
    let mut d = doc("* TODO x\n* NEW y\n");
    let r = set_todo_line(&d, "NEW | OLD").unwrap();
    let rep = d.edit(&r.splices, &defaults);
    assert!(rep.full);
    assert_eq!(d.text, "#+TODO: NEW | OLD\n* TODO x\n* NEW y\n");
    assert_eq!(d.outline.headlines[1].keyword.clone().map(|k| &d.text[k]), Some("NEW"));
    assert_eq!(d.outline.headlines[0].keyword, None);
}
