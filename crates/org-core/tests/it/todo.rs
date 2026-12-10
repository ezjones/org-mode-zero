use org_core::*;

const NOW: Stamp = Stamp { year: 2026, month: 11, day: 19, weekday: 3, hour: 14, minute: 3 };

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}
/// Target for the first heading.
fn nt(t: &str, how: TodoHow) -> Result<Option<String>, OpError> {
    next_todo(&doc(t), 0, &how)
}
fn pick(t: &str, how: TodoHow) -> Option<String> {
    nt(t, how).unwrap()
}
fn s(x: &str) -> Option<String> {
    Some(x.to_string())
}
/// Resolve `how` on the first heading, run `set_todo`, return the new text.
fn run(t: &str, how: TodoHow) -> String {
    let d = doc(t);
    let to = next_todo(&d, 0, &how).unwrap();
    let r = set_todo(&d, 0, to.as_deref(), &how, &NOW, None).unwrap();
    apply_splices(t, &r.splices)
}
fn cycle() -> TodoHow {
    TodoHow::Cycle { repeated: false }
}

#[test]
fn stamp_format() {
    assert_eq!(NOW.inactive(), "[2026-11-19 Thu 14:03]");
    let names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    for (i, n) in names.iter().enumerate() {
        let st = Stamp { weekday: i as u8, ..NOW };
        assert_eq!(st.inactive(), format!("[2026-11-19 {n} 14:03]"));
    }
}

#[test]
fn next_todo_table() {
    let base = "#+TODO: A B | C\n#+TODO: D | E F\n";
    let h = |kw: &str| format!("{base}* {kw} x\n").replace("*  x", "* x");
    let none = h("");
    // Right
    assert_eq!(pick(&none, TodoHow::Right), s("A"));
    assert_eq!(pick(&h("A"), TodoHow::Right), s("B"));
    assert_eq!(pick(&h("C"), TodoHow::Right), s("D"));
    assert_eq!(pick(&h("F"), TodoHow::Right), None);
    // Left
    assert_eq!(pick(&none, TodoHow::Left), s("F"));
    assert_eq!(pick(&h("A"), TodoHow::Left), None);
    assert_eq!(pick(&h("B"), TodoHow::Left), s("A"));
    assert_eq!(pick(&h("D"), TodoHow::Left), s("C"));
    // NextSet
    assert_eq!(pick(&none, TodoHow::NextSet), s("A")); // Emacs 30.2: the 1st sequence head
    assert_eq!(pick(&h("A"), TodoHow::NextSet), s("D"));
    assert_eq!(pick(&h("E"), TodoHow::NextSet), s("A"));
    assert_eq!(pick("* x\n", TodoHow::NextSet), s("TODO"));
    // PrevSet
    assert_eq!(pick(&none, TodoHow::PrevSet), s("D"));
    assert_eq!(pick(&h("A"), TodoHow::PrevSet), s("D"));
    assert_eq!(pick(&h("F"), TodoHow::PrevSet), s("A"));
    // Cycle, sequence kind
    for repeated in [false, true] {
        let c = TodoHow::Cycle { repeated };
        assert_eq!(pick(&none, c.clone()), s("A"));
        assert_eq!(pick(&h("A"), c.clone()), s("B"));
        assert_eq!(pick(&h("B"), c.clone()), s("C"));
        assert_eq!(pick(&h("C"), c.clone()), None);
        assert_eq!(pick(&h("D"), c.clone()), s("E"));
        assert_eq!(pick(&h("F"), c.clone()), None);
    }
    // Cycle, type kind
    let ty = |kw: &str| format!("#+TYP_TODO: Fred Sara | DONE\n* {kw} x\n");
    assert_eq!(pick(&ty("Fred"), cycle()), s("DONE"));
    assert_eq!(pick(&ty("Sara"), cycle()), s("DONE"));
    assert_eq!(pick(&ty("DONE"), cycle()), None);
    assert_eq!(pick(&ty("Fred"), TodoHow::Cycle { repeated: true }), s("Sara"));
    assert_eq!(pick(&ty("Sara"), TodoHow::Cycle { repeated: true }), s("DONE"));
    assert_eq!(pick(&ty("DONE"), TodoHow::Cycle { repeated: true }), None);
    assert_eq!(pick("#+TYP_TODO: Fred Sara | DONE\n* x\n", cycle()), s("Fred"));
    // last done word of its own sequence comes before the type rules
    let mix = |kw: &str| format!("#+TYP_TODO: P | Q\n#+TODO: R | S\n* {kw} x\n");
    assert_eq!(pick(&mix("Q"), cycle()), None);
    assert_eq!(pick(&mix("Q"), TodoHow::Cycle { repeated: true }), None);
    assert_eq!(pick(&mix("R"), cycle()), s("S"));
    // To
    assert_eq!(pick(&h("A"), TodoHow::To(s("C"))), s("C"));
    assert_eq!(pick(&h("A"), TodoHow::To(None)), None);
    assert_eq!(nt(&h("A"), TodoHow::To(s("NOPE"))), Err(OpError::InvalidTarget));
}

const DONE_L: &str = "* DONE x\nCLOSED: [2026-11-19 Thu 14:03]\nbody\n";

#[test]
fn logdone_adds_closed_line_after_heading() {
    let t = "#+STARTUP: logdone\n* TODO x\nbody\n";
    assert_eq!(run(t, cycle()), format!("#+STARTUP: logdone\n{DONE_L}"));
}

#[test]
fn closed_goes_before_scheduled() {
    let t = "#+STARTUP: logdone\n* TODO x\nSCHEDULED: <2026-11-20 Fri>\n";
    assert_eq!(
        run(t, cycle()),
        "#+STARTUP: logdone\n* DONE x\nCLOSED: [2026-11-19 Thu 14:03] SCHEDULED: <2026-11-20 Fri>\n"
    );
}

#[test]
fn done_to_todo_removes_closed_and_empty_line() {
    let t = format!("#+STARTUP: logdone\n{DONE_L}");
    assert_eq!(run(&t, TodoHow::Left), "#+STARTUP: logdone\n* TODO x\nbody\n");
    let t2 = t.clone();
    let d = doc(&t2);
    let r = set_todo(&d, 0, Some("TODO"), &TodoHow::To(s("TODO")), &NOW, None).unwrap();
    assert_eq!(apply_splices(&t2, &r.splices), "#+STARTUP: logdone\n* TODO x\nbody\n");
}

#[test]
fn done_to_todo_keeps_scheduled() {
    let t = "#+STARTUP: logdone\n* DONE x\nCLOSED: [2026-11-19 Thu 14:03] SCHEDULED: <2026-11-20 Fri>\n";
    let d = doc(t);
    let r = set_todo(&d, 0, Some("TODO"), &TodoHow::To(s("TODO")), &NOW, None).unwrap();
    assert_eq!(
        apply_splices(t, &r.splices),
        "#+STARTUP: logdone\n* TODO x\nSCHEDULED: <2026-11-20 Fri>\n"
    );
}

#[test]
fn no_logging_no_closed_changes() {
    let t = "* DONE x\nCLOSED: [2026-11-19 Thu 14:03]\n";
    let d = doc(t);
    let r = set_todo(&d, 0, Some("TODO"), &TodoHow::To(s("TODO")), &NOW, None).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "* TODO x\nCLOSED: [2026-11-19 Thu 14:03]\n");
    assert_eq!(
        log_plan(&d, 0, Some("TODO"), &TodoHow::To(s("TODO"))),
        LogPlan { closed: Closed::Keep, entry: None }
    );
}

#[test]
fn nextset_never_logs() {
    let t = "#+STARTUP: logdone\n#+TODO: A | B\n#+TODO: D | E\n* A x\nCLOSED: [2026-11-19 Thu 14:03]\n";
    assert_eq!(
        run(t, TodoHow::NextSet),
        "#+STARTUP: logdone\n#+TODO: A | B\n#+TODO: D | E\n* D x\nCLOSED: [2026-11-19 Thu 14:03]\n"
    );
}

#[test]
fn crlf_planning() {
    let t = "#+STARTUP: logdone\r\n* TODO x\r\nbody\r\n";
    assert_eq!(
        run(t, cycle()),
        "#+STARTUP: logdone\r\n* DONE x\r\nCLOSED: [2026-11-19 Thu 14:03]\r\nbody\r\n"
    );
    let t2 = "#+STARTUP: logdone\r\n* DONE x\r\nCLOSED: [2026-11-19 Thu 14:03]\r\nbody\r\n";
    let d = doc(t2);
    let r = set_todo(&d, 0, Some("TODO"), &TodoHow::To(s("TODO")), &NOW, None).unwrap();
    assert_eq!(apply_splices(t2, &r.splices), "#+STARTUP: logdone\r\n* TODO x\r\nbody\r\n");
}

#[test]
fn heading_at_eof_without_newline() {
    let t = "#+STARTUP: logdone\n* TODO x";
    assert_eq!(run(t, cycle()), "#+STARTUP: logdone\n* DONE x\nCLOSED: [2026-11-19 Thu 14:03]");
}

#[test]
fn has_repeater_detects_cookie() {
    assert!(has_repeater(&doc("* TODO x\nSCHEDULED: <2026-11-20 Fri +1w>\n"), 0));
    assert!(has_repeater(&doc("* TODO x\nDEADLINE: <2026-11-20 Fri .+2d>\n"), 0));
    assert!(!has_repeater(&doc("* TODO x\nSCHEDULED: <2026-11-20 Fri>\n"), 0));
    assert!(!has_repeater(&doc("* TODO x\n"), 0));
}

/// Every golden case: (name, before, cmd, after), sorted by name. Emacs 30.2 made the `after` files.
pub fn golden_cases() -> Vec<(String, String, String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/todo");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            let n = e.unwrap().file_name().into_string().unwrap();
            n.strip_suffix(".before.org").map(str::to_string)
        })
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|n| {
            let rd = |ext: &str| {
                let b = std::fs::read(dir.join(format!("{n}.{ext}"))).unwrap();
                String::from_utf8(b).unwrap()
            };
            let (before, cmd, after) = (rd("before.org"), rd("cmd"), rd("after.org"));
            (n, before, cmd, after)
        })
        .collect()
}

/// Parse a `.cmd` line into (heading, how, note).
fn parse_cmd(cmd: &str) -> (usize, TodoHow, Option<String>) {
    let rest = cmd.trim_end().strip_prefix("heading=").unwrap();
    let (h, rest) = rest.split_once(" how=").unwrap();
    let (how, note) = rest.split_once(" note=").unwrap();
    let how = match how {
        "cycle" => cycle(),
        "cycle-again" => TodoHow::Cycle { repeated: true },
        "right" => TodoHow::Right,
        "left" => TodoHow::Left,
        "nextset" => TodoHow::NextSet,
        "prevset" => TodoHow::PrevSet,
        "to:" => TodoHow::To(None),
        t => TodoHow::To(Some(t.strip_prefix("to:").unwrap().to_string())),
    };
    let note = (!note.is_empty()).then(|| note.replace("\\n", "\n"));
    (h.parse().unwrap(), how, note)
}

#[test]
fn goldens_match_emacs_closed() {
    let closed_only = [
        "closed_add",
        "closed_before_scheduled",
        "closed_remove_line",
        "closed_remove_keeps_scheduled",
        "closed_heading_at_eof",
        "nextset_no_log",
        "typ_todo_cycle",
        "typ_todo_cycle_again",
    ];
    let cases = golden_cases();
    for want in closed_only {
        let (name, before, cmd, after) = cases.iter().find(|c| c.0 == want).expect(want);
        let (idx, how, note) = parse_cmd(cmd);
        let d = doc(before);
        let to = next_todo(&d, idx, &how).unwrap();
        let r = set_todo(&d, idx, to.as_deref(), &how, &NOW, note.as_deref()).unwrap();
        assert_eq!(&apply_splices(before, &r.splices), after, "case {name}");
    }
}

fn run_golden(before: &str, cmd: &str) -> String {
    let (idx, how, note) = parse_cmd(cmd);
    let note = match note.as_deref() {
        Some("-") => None,
        n => n.map(str::to_string),
    };
    let d = doc(before);
    let to = next_todo(&d, idx, &how).unwrap();
    let r = set_todo(&d, idx, to.as_deref(), &how, &NOW, note.as_deref()).unwrap();
    apply_splices(before, &r.splices)
}

#[test]
fn goldens_match_emacs() {
    let cases = golden_cases();
    assert!(cases.len() >= 25);
    let mut failed = Vec::new();
    for (name, before, cmd, after) in &cases {
        if &run_golden(before, cmd) != after {
            failed.push(name.clone());
        }
    }
    assert!(failed.is_empty(), "cases differ from Emacs: {failed:?}");
}

#[test]
fn state_entry_format() {
    let ts = "[2026-11-19 Thu 14:03]";
    let entry = |t: &str, to: &str| {
        let d = doc(t);
        let how = TodoHow::To(s(to));
        let r = set_todo(&d, 0, Some(to), &how, &NOW, None).unwrap();
        apply_splices(t, &r.splices)
    };
    assert_eq!(
        entry("#+TODO: TODO | DONE(d!)\n* TODO a\n", "DONE"),
        format!("#+TODO: TODO | DONE(d!)\n* DONE a\n- State \"DONE\"       from \"TODO\"       {ts}")
    );
    assert_eq!(
        entry("#+TODO: TODO | WIP(w!) NEEDSPOLISH(n!)\n* WIP a\n", "NEEDSPOLISH"),
        format!("#+TODO: TODO | WIP(w!) NEEDSPOLISH(n!)\n* NEEDSPOLISH a\n- State \"NEEDSPOLISH\" from \"WIP\"        {ts}")
    );
    let none = entry("#+TODO: TODO(t!) | DONE\n* a\n", "TODO");
    assert!(none.ends_with(&format!("- State \"TODO\"       from              {ts}")));
    assert!(none.contains(&format!("from{}[", " ".repeat(14))));
}
