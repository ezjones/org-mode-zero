use org_core::*;

const TODAY: Date = Date { year: 2026, month: 11, day: 21 };
const NOW: Stamp = Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 };

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

fn place(target: Target) -> Place {
    Place { target, kind: EntryKind::Entry, prepend: false, empty_lines_before: 0, empty_lines_after: 0 }
}

fn hl(s: &str) -> Target {
    Target::Headline(s.to_string())
}

/// Run `capture_place`, assert it is a pure insert, return the new text.
fn cap(before: &str, p: &Place, text: &str) -> String {
    let r = capture_place(&doc(before), p, text, TODAY).expect("capture_place");
    assert_pure_insert(before, &r.splices, &apply_splices(before, &r.splices));
    apply_splices(before, &r.splices)
}

/// Only zero-width splices, and removing exactly the inserted bytes from `after` gives `before`.
fn assert_pure_insert(before: &str, splices: &[Splice], after: &str) {
    assert!(splices.iter().all(|s| s.from == s.to), "a capture must only insert: {splices:?}");
    let mut sorted: Vec<&Splice> = splices.iter().collect();
    sorted.sort_by_key(|s| (s.from, s.to));
    let mut out = String::new();
    let mut pos = 0;
    let mut shift = 0;
    for s in &sorted {
        let at = s.from + shift;
        out.push_str(&after[pos..at]);
        pos = at + s.insert.len();
        shift += s.insert.len();
    }
    out.push_str(&after[pos..]);
    assert_eq!(out, before, "removing the inserted bytes must give the original");
}

#[test]
fn file_end() {
    assert_eq!(cap("* a\n** b\n", &place(Target::File), "* new\n"), "* a\n** b\n* new\n");
}

#[test]
fn file_prepend() {
    // Emacs removes the blank line before `* a` (KNOWN_DIFFS); ours keeps every byte. The entry goes after the
    // #+title keyword block, before the first headline.
    let mut p = place(Target::File);
    p.prepend = true;
    assert_eq!(cap("#+title: t\n\n* a\n", &p, "* new\n"), "#+title: t\n\n* new\n* a\n");
}

#[test]
fn headline_last_child() {
    assert_eq!(
        cap("* INBOX\n** old\n* Z\n", &place(hl("INBOX")), "* new\n"),
        "* INBOX\n** old\n** new\n* Z\n"
    );
}

#[test]
fn headline_prepend() {
    let mut p = place(hl("INBOX"));
    p.prepend = true;
    assert_eq!(cap("* INBOX\n** old\n* Z\n", &p, "* new\n"), "* INBOX\n** new\n** old\n* Z\n");
}

#[test]
fn headline_missing_is_created() {
    let r = capture_place(&doc("* Z\n"), &place(hl("INBOX")), "* new\n", TODAY).unwrap();
    assert_eq!(r.splices.len(), 1, "heading and entry are one splice");
    assert_eq!(apply_splices("* Z\n", &r.splices), "* Z\n* INBOX\n** new\n");
}

#[test]
fn headline_any_level() {
    assert_eq!(cap("* P\n** INBOX\n", &place(hl("INBOX")), "* new\n"), "* P\n** INBOX\n*** new\n");
    assert_eq!(
        cap("* TODO INBOX :tag:\n", &place(hl("INBOX")), "* new\n"),
        "* TODO INBOX :tag:\n** new\n"
    );
}

#[test]
fn olp_missing_level_errors() {
    // Emacs 9.7.11: file+olp with a missing level is an error (golden olp_missing_level.error); nothing is written.
    let p = place(Target::Olp(vec!["A".into(), "B".into()]));
    assert!(matches!(capture_place(&doc("* A\n"), &p, "* new\n", TODAY), Err(CaptureError::NoSuchHeading(_))));
    assert!(matches!(capture_place(&doc("* Z\n"), &p, "* new\n", TODAY), Err(CaptureError::NoSuchHeading(_))));
}

#[test]
fn olp_existing_path() {
    let p = place(Target::Olp(vec!["A".into(), "B".into()]));
    assert_eq!(cap("* A\n** B\n* Z\n", &p, "* new\n"), "* A\n** B\n*** new\n* Z\n");
}

#[test]
fn datetree_creates_year_month_day() {
    assert_eq!(
        cap("* Other\n", &place(Target::Datetree), "* standup\n"),
        "* Other\n* 2026\n** 2026-11 November\n*** 2026-11-21 Saturday\n**** standup\n"
    );
}

#[test]
fn datetree_reuses_day() {
    let before = "* 2026\n** 2026-11 November\n*** 2026-11-21 Saturday\n**** x\n*** 2026-11-22 Sunday\n**** y\n";
    assert_eq!(
        cap(before, &place(Target::Datetree), "* standup\n"),
        "* 2026\n** 2026-11 November\n*** 2026-11-21 Saturday\n**** x\n**** standup\n*** 2026-11-22 Sunday\n**** y\n"
    );
}

#[test]
fn datetree_in_date_order() {
    // A day between two days.
    let before = "* 2026\n** 2026-11 November\n*** 2026-11-20 Friday\n*** 2026-11-22 Sunday\n";
    assert_eq!(
        cap(before, &place(Target::Datetree), "* s\n"),
        "* 2026\n** 2026-11 November\n*** 2026-11-20 Friday\n*** 2026-11-21 Saturday\n**** s\n*** 2026-11-22 Sunday\n"
    );
    // A year before a later year.
    assert_eq!(
        cap("* 2027\n", &place(Target::Datetree), "* s\n"),
        // Emacs golden dt_year_before_later: a blank line first when the year goes in at the top of the file.
        "\n* 2026\n** 2026-11 November\n*** 2026-11-21 Saturday\n**** s\n* 2027\n"
    );
}

#[test]
fn item_under_heading() {
    let mut p = place(hl("Target"));
    p.kind = EntryKind::Item;
    assert_eq!(cap("* Target\nintro\n- a\n- b\n* Next\n", &p, "- milk\n"), "* Target\nintro\n- a\n- b\n- milk\n* Next\n");
}

#[test]
fn checkitem() {
    let mut p = place(hl("Target"));
    p.kind = EntryKind::CheckItem;
    assert_eq!(cap("* Target\ntext\n* Next\n", &p, "- [ ] milk\n"), "* Target\ntext\n- [ ] milk\n* Next\n");
}

#[test]
fn plain() {
    let mut p = place(hl("Target"));
    p.kind = EntryKind::Plain;
    assert_eq!(cap("* Target\nintro\n- a\n- b\n* Next\n", &p, "milk\n"), "* Target\nintro\n- a\n- b\nmilk\n* Next\n");
}

#[test]
fn empty_lines_pad_only() {
    let mut p = place(hl("INBOX"));
    p.empty_lines_before = 1;
    p.empty_lines_after = 1;
    // Nothing next to the point: one blank line each side.
    assert_eq!(cap("* INBOX\n** old\n* Z\n", &p, "* new\n"), "* INBOX\n** old\n\n** new\n\n* Z\n");
    // One blank already before: only the missing one after is added.
    assert_eq!(cap("* INBOX\n** old\n\n* Z\n", &p, "* new\n"), "* INBOX\n** old\n\n** new\n\n* Z\n");
    // Two blanks, or a whitespace-only line: kept, nothing removed (Emacs golden el1_blank2: the entry goes
    // between the two blanks).
    let two = cap("* INBOX\n** old\n\n\n* Z\n", &p, "* new\n");
    assert_eq!(two, "* INBOX\n** old\n\n** new\n\n* Z\n");
    let ws = cap("* INBOX\n** old\n  \n* Z\n", &p, "* new\n");
    assert!(ws.contains("** old\n  \n"), "{ws:?}");
}

#[test]
fn entry_relevelled() {
    assert_eq!(
        cap("* P\n** INBOX\n", &place(hl("INBOX")), "* x\n** sub\n"),
        "* P\n** INBOX\n*** x\n**** sub\n"
    );
}

#[test]
fn no_depth_cap() {
    let deep = format!("{} INBOX\n", "*".repeat(40));
    let want = format!("{deep}{} new\n", "*".repeat(41));
    assert_eq!(cap(&deep, &place(hl("INBOX")), "* new\n"), want);
}

#[test]
fn capture_is_pure_insert() {
    // Every placement test above asserts it through `cap`; here the edge shapes, each checked by `cap`.
    let cases: Vec<(&str, Place, &str)> = vec![
        ("", place(Target::File), "* a\n"),
        ("* a", place(Target::File), "* b\n"),
        ("* a\n\n\n", place(Target::File), "* b\n"),
        ("* a\n   \n", place(hl("a")), "* b\n"),
        ("* Z\n", place(Target::Datetree), "* b\n"),
        ("* 2026\n\n** 2026-11 November\n", place(Target::Datetree), "* b\n"),
        ("* Z\n", place(hl("INBOX")), "* b\n"),
        ("\u{feff}* Z\n", place(Target::File), "* b\n"),
        ("* Z\r\n", place(Target::Datetree), "* b\n"),
    ];
    for (before, p, text) in cases {
        for (b, a) in [(0, 0), (1, 1), (2, 2)] {
            let mut p = p.clone();
            p.empty_lines_before = b;
            p.empty_lines_after = a;
            cap(before, &p, text);
        }
    }
}

#[test]
fn crlf_capture_takes_crlf() {
    assert_eq!(cap("* a\r\n** b\r\n", &place(Target::File), "* new\n** sub\n"), "* a\r\n** b\r\n* new\r\n** sub\r\n");
}

#[test]
fn lf_text_into_crlf_target() {
    assert_eq!(cap("* INBOX\r\n", &place(hl("INBOX")), "* new\n"), "* INBOX\r\n** new\r\n");
}

#[test]
fn crlf_initial_into_lf_target() {
    // `expand` already made the text LF-only; a stray `\r` that reaches an LF target never makes `\r\r\n`.
    let e = expand("* %i\n", &Ctx { initial: "a\r\nb\rc".into(), ..ctx() });
    let out = cap("* a\n", &place(Target::File), &e.text);
    assert!(!out.contains("\r\r\n") && !out.contains('\r'), "{out:?}");
    assert_eq!(out, "* a\n* a\nb\nc\n");
}

#[test]
fn bom_never_moved() {
    let before = "\u{feff}* a\n";
    let mut p = place(Target::File);
    p.prepend = true;
    let out = cap(before, &p, "* new\n");
    assert_eq!(out, "\u{feff}* new\n* a\n");
    let r = capture_place(&doc(before), &p, "* new\n", TODAY).unwrap();
    assert!(r.splices.iter().all(|s| s.from >= 3) && r.caret >= 3);
}

#[test]
fn final_newline_added_when_missing() {
    assert_eq!(cap("* a\n** b", &place(Target::File), "* new\n"), "* a\n** b\n* new\n");
}

#[test]
fn empty_file_target() {
    assert_eq!(cap("", &place(Target::File), "* new\n"), "* new\n");
    assert_eq!(cap("", &place(hl("INBOX")), "* new\n"), "* INBOX\n** new\n");
}

#[test]
fn new_file_head() {
    // The head is org-roam's dailies head (the user's org-roam dailies template); not an Emacs golden.
    let head = ":PROPERTIES:\n:ID:       abc-123\n:END:\n#+title: 2026-11-21\n\n";
    assert_eq!(
        new_file_text(head, "* 14:03 text\n", "\n"),
        ":PROPERTIES:\n:ID:       abc-123\n:END:\n#+title: 2026-11-21\n\n* 14:03 text\n"
    );
}

// ---- goldens ----

fn ctx() -> Ctx {
    Ctx {
        now: NOW,
        initial: String::new(),
        annotation: String::new(),
        clipboard: String::new(),
        file_name: String::new(),
        file_path: String::new(),
        user: String::new(),
        answers: vec![],
        new_id: String::new(),
    }
}

/// Goldens where Emacs deletes blank or whitespace-only lines (`:empty-lines` normalising, datetree's
/// `delete-region`, `file` prepend removing the blank before the first headline). The boundary wins: ours is a
/// pure insert and equals Emacs's once every blank or whitespace-only line is dropped from both.
const KNOWN_DIFFS: &[(&str, &str)] = &[
    ("el0_blank1", "`:empty-lines 0` with one blank at the point: Emacs deletes it"),
    ("el0_blank2", "`:empty-lines 0` with two blanks at the point: Emacs deletes them"),
    ("ws_only_line", "a whitespace-only line at the point: Emacs normalises it away"),
    ("ws_only_line_el0", "a whitespace-only line with `:empty-lines 0`: Emacs deletes it"),
    ("ws_only_eof", "a whitespace-only last line: Emacs deletes it"),
    ("dt_blank_before_year", "datetree's `delete-region` drops the blank before the new heading"),
    ("file_prepend", "Emacs removes the blank line before `* a`; the entry placement is the same"),
];

fn drop_blank(s: &str) -> String {
    s.split_inclusive('\n').filter(|l| !l.trim().is_empty()).collect()
}

fn target_of(spec: &str) -> Target {
    match spec {
        "file" => Target::File,
        "datetree" => Target::Datetree,
        s if s.starts_with("headline:") => Target::Headline(s[9..].to_string()),
        s if s.starts_with("olp:") => Target::Olp(s[4..].split('/').map(str::to_string).collect()),
        s => panic!("bad target {s}"),
    }
}

fn unescape(s: &str) -> String {
    s.replace("\\n", "\n").replace("\\t", "\t")
}

#[test]
fn capture_goldens_match_emacs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/capture");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().unwrap().strip_suffix(".spec").map(str::to_string))
        .collect();
    names.sort();
    assert!(names.len() >= 60, "goldens missing: {}", names.len());
    let (mut ok, mut errs, mut diffs) = (0, 0, 0);
    let mut failures = vec![];
    for name in &names {
        let spec: std::collections::HashMap<String, String> = std::fs::read_to_string(dir.join(format!("{name}.spec")))
            .unwrap()
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(|l| {
                let (k, v) = l.split_once('=').unwrap();
                (k.to_string(), unescape(v))
            })
            .collect();
        let n = |k: &str| spec.get(k).map(|v| v.parse::<usize>().unwrap());
        let el = n("empty-lines").unwrap_or(0);
        let p = Place {
            target: target_of(&spec["target"]),
            kind: match spec.get("kind").map(String::as_str).unwrap_or("entry") {
                "entry" => EntryKind::Entry,
                "item" => EntryKind::Item,
                "checkitem" => EntryKind::CheckItem,
                "plain" => EntryKind::Plain,
                k => panic!("bad kind {k}"),
            },
            prepend: spec.get("prepend").map(String::as_str) == Some("1"),
            empty_lines_before: n("empty-lines-before").unwrap_or(el),
            empty_lines_after: n("empty-lines-after").unwrap_or(el),
        };
        let c = Ctx { initial: spec.get("initial").cloned().unwrap_or_default(), ..ctx() };
        let text = expand(&spec["template"], &c).text;
        let before = std::fs::read_to_string(dir.join(format!("{name}.before.org"))).unwrap();
        let got = capture_place(&doc(&before), &p, &text, TODAY);
        let known = KNOWN_DIFFS.iter().any(|(k, _)| k == name);
        let err_path = dir.join(format!("{name}.error"));
        if err_path.exists() {
            // Org refuses (a missing olp level): we refuse too, and write nothing.
            errs += 1;
            if !matches!(got, Err(CaptureError::NoSuchHeading(_))) {
                failures.push(format!("{name}: expected NoSuchHeading, got {got:?}"));
            }
            continue;
        }
        let want = std::fs::read_to_string(dir.join(format!("{name}.after.org"))).unwrap();
        let r = match got {
            Ok(r) => r,
            Err(e) => {
                failures.push(format!("{name}: {e:?}"));
                continue;
            }
        };
        let after = apply_splices(&before, &r.splices);
        let pure = std::panic::catch_unwind(|| assert_pure_insert(&before, &r.splices, &after)).is_ok();
        if !pure {
            failures.push(format!("{name}: not a pure insert"));
            continue;
        }
        if known {
            diffs += 1;
            if drop_blank(&after) != drop_blank(&want) {
                failures.push(format!("{name} (known diff): differs beyond blank lines\n got {after:?}\nwant {want:?}"));
            }
        } else {
            ok += 1;
            if after != want {
                failures.push(format!("{name}: got {after:?}\nwant {want:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{} failures ({ok} exact, {diffs} known, {errs} errors):\n{}", failures.len(), failures.join("\n"));
    assert_eq!(diffs, KNOWN_DIFFS.len(), "every KNOWN_DIFFS case must exist");
}

#[test]
fn headline_target_ignores_statistics_cookies() {
    for h in ["* INBOX [1/2]\n", "* TODO INBOX [50%] :t:\n", "* [1/2] INBOX\n", "* INBOX [1/2] [50%]  :a:b:\n"] {
        let before = format!("{h}** x\n");
        let after = cap(&before, &place(hl("INBOX")), "** new\n");
        assert_eq!(after.matches("INBOX").count(), 1, "no duplicate heading for {h:?}: {after:?}");
        assert!(after.starts_with(h), "{after:?}");
    }
    let after = cap("* INBOXY [1/2]\n", &place(hl("INBOX")), "** n\n");
    assert_eq!(after.matches("* INBOX\n").count(), 1, "{after:?}");
}
