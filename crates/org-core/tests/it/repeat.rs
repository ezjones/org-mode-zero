//! A repeating task marked DONE (plan 7, task 6). Emacs 30.2 made the goldens (`tools/org-golden-repeat.sh`);
//! the clock is 2026-11-21 14:03, a Saturday.
use org_core::*;
use std::path::PathBuf;

const NOW: Stamp = Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 };

/// Cases where our result differs from Emacs 30.2, each with the reason. A listed case that matches fails too.
/// (None so far: the repeat engine follows Org on every golden, month and year overflow included.)
const KNOWN_DIFFS: &[&str] = &[];

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/repeat")
}
fn read(name: &str, ext: &str) -> Option<String> {
    std::fs::read(dir().join(format!("{name}.{ext}"))).ok().map(|b| String::from_utf8(b).unwrap())
}
fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

struct Cmd {
    heading: usize,
    word: String,
    note: Option<String>,
}
fn cmd(name: &str) -> Cmd {
    let s = read(name, "cmd").unwrap();
    let s = s.trim_end();
    let rest = s.strip_prefix("heading=").unwrap();
    let (h, rest) = rest.split_once(' ').unwrap();
    let rest = rest.strip_prefix("how=to:").unwrap();
    let (word, note) = match rest.split_once(" note=") {
        Some((w, n)) => (w, Some(n)),
        None => (rest, None),
    };
    Cmd { heading: h.parse().unwrap(), word: word.to_string(), note: note.filter(|n| *n != "-").map(|n| n.replace("\\n", "\n")) }
}

/// Mark heading `idx` done with `word`, as `C-c C-t` (`to:WORD`) would.
fn done(t: &str, idx: usize, word: &str, note: Option<&str>) -> Result<String, OpError> {
    let d = doc(t);
    let how = TodoHow::To(Some(word.to_string()));
    let r = set_todo(&d, idx, Some(word), &how, &NOW, note)?;
    Ok(apply_splices(t, &r.splices))
}
/// A golden's `.before.org` marked done as its `.cmd` says.
fn run_golden(name: &str) -> Result<String, OpError> {
    let c = cmd(name);
    done(&read(name, "before.org").unwrap(), c.heading, &c.word, c.note.as_deref())
}
fn golden_after(name: &str) -> String {
    read(name, "after.org").unwrap_or_else(|| panic!("no golden after.org for {name}"))
}
fn same_as_emacs(name: &str) {
    assert_eq!(run_golden(name).unwrap(), golden_after(name), "{name}");
}

fn names() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().unwrap().strip_suffix(".cmd").map(String::from))
        .collect();
    v.sort();
    v
}

#[test]
fn repeat_cumulate() {
    let t = "* TODO x\nSCHEDULED: <2026-11-14 Sat +1w>\n";
    let out = done(t, 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-21 Sat +1w>\n"), "{out}");
    assert!(out.starts_with("* TODO x\n"), "state back to the head of the sequence: {out}");
    assert!(!out.contains("CLOSED"), "{out}");
    assert!(out.contains("- State \"DONE\"       from \"TODO\"       [2026-11-21 Sat 14:03]"), "{out}");
    assert!(out.contains(":PROPERTIES:\n:LAST_REPEAT: [2026-11-21 Sat 14:03]\n:END:\n"), "{out}");
    same_as_emacs("cumulate");
    // A plain `+` shifts exactly once, however far behind.
    let out = done("* TODO x\nSCHEDULED: <2026-01-03 Sat +1w>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-01-10 Sat +1w>"), "{out}");
    same_as_emacs("cumulate_far_behind");
    // The echo is Org's.
    assert_eq!(repeat_message(&doc(t), 0, &NOW).as_deref(), Some("Entry repeats: SCHEDULED: <2026-11-21 Sat +1w> "));
}

#[test]
fn repeat_org_rules() {
    for n in [
        "next_to_todo",
        "repeat_to_state",
        "typ_todo",
        "no_keyword",
        "scheduled_removed",
        "sched_removed_line",
        "body_stamp",
        "heading_only_stamp",
        "two_stamps",
        "src_block",
        "inactive_not_a_repeater",
        "child_ignored",
        "cookie_parent",
        "closed_present",
        "existing_last_repeat",
        "last_repeat_active",
        "drawer_existing",
        "catch_up_gt10",
        "done_note",
        "lognotedone",
        "done_note_aborted",
        "done_logtime",
        "logdone_logdrawer",
        "logdone_note_item",
    ] {
        same_as_emacs(n);
    }
    let out = done("#+TODO: TODO NEXT | DONE\n* NEXT x\nSCHEDULED: <2026-11-14 Sat +1w>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("\n* TODO x\n"), "{out}");
    let out = done(
        "#+TODO: TODO NEXT | DONE\n* TODO x\nSCHEDULED: <2026-11-14 Sat +1w>\n:PROPERTIES:\n:REPEAT_TO_STATE: NEXT\n:END:\n",
        0,
        "DONE",
        None,
    )
    .unwrap();
    assert!(out.contains("\n* NEXT x\n"), "{out}");
    let out = done("* TODO x\nSCHEDULED: <2026-11-14 Sat> DEADLINE: <2026-11-20 Fri +1w>\n", 0, "DONE", None).unwrap();
    assert!(!out.contains("SCHEDULED"), "{out}");
    assert!(out.contains("DEADLINE: <2026-11-27 Fri +1w>"), "{out}");
    let out = done("* TODO x\nsome text <2026-11-14 Sat +1w> more\n", 0, "DONE", None).unwrap();
    assert!(out.contains("some text <2026-11-21 Sat +1w> more"), "{out}");
    // More than 10 intervals behind: Org asks, the driver answers yes, and the stamp lands past today.
    let out = done("* TODO x\nSCHEDULED: <2026-01-03 Sat ++1d>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-22 Sun ++1d>"), "{out}");
}

#[test]
fn repeat_catch_up() {
    let out = done("* TODO x\nSCHEDULED: <2026-11-14 Sat ++1w>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-28 Sat ++1w>"), "{out}");
    // A stamp dated today still moves to the first future date.
    let out = done("* TODO x\nSCHEDULED: <2026-11-21 Sat ++1d>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-22 Sun ++1d>"), "{out}");
    same_as_emacs("catch_up");
    same_as_emacs("catch_up_today");
    same_as_emacs("hour_catch_up");
}

#[test]
fn repeat_restart() {
    let out = done("* TODO x\nSCHEDULED: <2026-11-14 Sat .+1w>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-28 Sat .+1w>"), "{out}");
    same_as_emacs("restart");
    same_as_emacs("hour_restart");
}

#[test]
fn repeat_deadline_and_both() {
    same_as_emacs("deadline_only");
    same_as_emacs("both");
    let out = done("* TODO x\nSCHEDULED: <2026-11-14 Sat +1w> DEADLINE: <2026-11-18 Wed +2w>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-21 Sat +1w> DEADLINE: <2026-12-02 Wed +2w>"), "{out}");
    same_as_emacs("month_overflow");
    same_as_emacs("year");
}

#[test]
fn repeat_time_and_range() {
    same_as_emacs("time_only");
    same_as_emacs("time_range");
    let out = done("* TODO x\nSCHEDULED: <2026-11-14 Sat 10:00-11:30 +1w>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-21 Sat 10:00-11:30 +1w>"), "{out}");
}

#[test]
fn repeat_hour_unit() {
    same_as_emacs("hour");
    let out = done("* TODO x\nSCHEDULED: <2026-11-21 Sat 10:00 +4h>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-21 Sat 14:00 +4h>"), "{out}");
    // No hour on the stamp: Org's user-error.
    let e = run_golden("hour_no_time").unwrap_err();
    assert_eq!(e, OpError::RepeatNeedsHour { hours: 4 });
    assert_eq!(e.text(), read("hour_no_time", "error").unwrap());
}

#[test]
fn repeat_with_limit() {
    // `+1d/3d` is read, and the limit is not applied.
    let out = done("* TODO x\nSCHEDULED: <2026-11-14 Sat +1d/3d>\n", 0, "DONE", None).unwrap();
    assert!(out.contains("SCHEDULED: <2026-11-15 Sun +1d/3d>"), "{out}");
    same_as_emacs("limit");
}

#[test]
fn no_repeater_unchanged() {
    // Plan 4's behaviour, byte for byte: CLOSED is added, nothing else moves.
    let t = "#+STARTUP: logdone\n* TODO x\nSCHEDULED: <2026-11-14 Sat>\n";
    let out = done(t, 0, "DONE", None).unwrap();
    assert_eq!(out, "#+STARTUP: logdone\n* DONE x\nCLOSED: [2026-11-21 Sat 14:03] SCHEDULED: <2026-11-14 Sat>\n");
    assert_eq!(repeat_done(&doc(t), 0, NOW, &TodoHow::To(Some("DONE".into()))).unwrap(), None);
    assert_eq!(repeat_message(&doc(t), 0, &NOW), None);
    // An inactive stamp, a child's repeater and a state that is not done do not repeat.
    for (t, w) in [
        ("* TODO x\nSCHEDULED: <2026-11-14 Sat> [2026-11-14 Sat +1w]\n", "DONE"),
        ("* TODO p\n** TODO c\nSCHEDULED: <2026-11-14 Sat +1w>\n", "DONE"),
        ("#+TODO: TODO NEXT | DONE\n* TODO x\nSCHEDULED: <2026-11-14 Sat +1w>\n", "NEXT"),
    ] {
        assert_eq!(repeat_done(&doc(t), 0, NOW, &TodoHow::To(Some(w.into()))).unwrap(), None, "{t}");
    }
    // Already done: no repeat.
    let t = "* DONE x\nSCHEDULED: <2026-11-14 Sat +1w>\n";
    assert_eq!(repeat_done(&doc(t), 0, NOW, &TodoHow::To(Some("DONE".into()))).unwrap(), None);
}

#[test]
fn repeat_is_one_op() {
    let t = "* TODO x\nSCHEDULED: <2026-11-14 Sat +1w>\nbody <2026-11-15 Sun +2d>\n";
    let d = doc(t);
    let how = TodoHow::To(Some("DONE".into()));
    let via_set = set_todo(&d, 0, Some("DONE"), &how, &NOW, None).unwrap();
    let direct = repeat_done(&d, 0, NOW, &how).unwrap().unwrap();
    assert_eq!(via_set, direct);
    let out = apply_splices(t, &via_set.splices);
    // The same splices, applied by the document, give the same text, which parses again.
    let mut d2 = doc(t);
    d2.edit(&via_set.splices, &Defaults::default());
    assert_eq!(d2.text, out);
    // Every splice lies inside the heading's own lines.
    assert!(via_set.splices.iter().all(|s| s.to <= t.len()));
    // The undo step itself is `en-app`'s `repeat_is_one_undo_step`.
}

#[test]
fn repeat_keeps_newline_and_bom() {
    same_as_emacs("crlf");
    same_as_emacs("bom");
    same_as_emacs("eof_no_newline");
    same_as_emacs("deep_level");
    for n in ["indent_drawer_existing", "indent_body_only", "indent_logdrawer", "indent_log_items", "indent_flush_planning_indented_log", "indented_planning"] {
        same_as_emacs(n);
    }
}

#[test]
fn repeat_goldens_match_emacs() {
    let names = names();
    assert!(names.len() >= 18, "{}", names.len());
    let mut diffs = Vec::new();
    for n in &names {
        let got = run_golden(n);
        let want_after = read(n, "after.org");
        let ok = match (&got, &want_after) {
            (Ok(g), Some(w)) => {
                let c = cmd(n);
                let d = doc(&read(n, "before.org").unwrap());
                let msg = repeat_message(&d, c.heading, &NOW).unwrap_or_default();
                g == w && msg == read(n, "message").unwrap_or_default()
            }
            (Err(e), None) => e.text() == read(n, "error").expect("an error golden"),
            _ => false,
        };
        if KNOWN_DIFFS.contains(&n.as_str()) {
            assert!(!ok, "{n} is listed in KNOWN_DIFFS but matches");
        } else if !ok {
            diffs.push(n.clone());
        }
    }
    assert!(diffs.is_empty(), "differ from Emacs: {diffs:?}");
}
