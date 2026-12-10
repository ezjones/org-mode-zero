use org_core::*;

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}
fn step(t: &str, up: bool) -> Result<String, OpError> {
    let d = doc(t);
    priority_step(&d, 0, up).map(|r| apply_splices(t, &r.splices))
}
fn set(t: &str, c: Option<char>) -> Result<String, OpError> {
    let d = doc(t);
    set_priority(&d, 0, c).map(|r| apply_splices(t, &r.splices))
}

#[test]
fn up_from_none_sets_default() {
    assert_eq!(step("* TODO Task\n", true).unwrap(), "* TODO [#B] Task\n");
    assert_eq!(step("* Task\n", false).unwrap(), "* [#B] Task\n");
    let d = Document::parse("#+PRIORITIES: A E C\n* Task\n".into(), &Defaults::default());
    let r = priority_step(&d, 0, true).unwrap();
    assert_eq!(apply_splices(&d.text, &r.splices), "#+PRIORITIES: A E C\n* [#C] Task\n");
}

#[test]
fn up_at_highest_wraps_like_org() {
    assert_eq!(step("* [#B] Task\n", true).unwrap(), "* [#A] Task\n");
    assert_eq!(step("* [#A] Task\n", true).unwrap(), "* Task\n");
    // none -> default -> ... -> highest -> none
    let mut t = "* Task\n".to_string();
    let mut seen = Vec::new();
    for _ in 0..4 {
        t = step(&t, true).unwrap();
        seen.push(t.clone());
    }
    assert_eq!(seen, ["* [#B] Task\n", "* [#A] Task\n", "* Task\n", "* [#B] Task\n"]);
}

#[test]
fn down_at_lowest_wraps() {
    assert_eq!(step("* [#B] Task\n", false).unwrap(), "* [#C] Task\n");
    assert_eq!(step("* [#C] Task\n", false).unwrap(), "* Task\n");
    assert_eq!(step("* [#Z] Task\n", true).unwrap(), "* Task\n");
}

#[test]
fn priorities_line_changes_range() {
    let t = "#+PRIORITIES: A E C\n* [#C] Task\n";
    let d = doc(t);
    assert_eq!((d.settings.priority_highest, d.settings.priority_lowest, d.settings.priority_default), ('A', 'E', 'C'));
    let r = priority_step(&d, 0, false).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "#+PRIORITIES: A E C\n* [#D] Task\n");
    let t = "#+PRIORITIES: A E C\n* [#E] Task\n";
    let d = doc(t);
    assert_eq!(apply_splices(t, &priority_step(&d, 0, false).unwrap().splices), "#+PRIORITIES: A E C\n* Task\n");
    assert_eq!(set_priority(&d, 0, Some('F')), Err(OpError::NoSuchPriority { highest: 'A', lowest: 'E' }));
}

#[test]
fn set_letter() {
    assert_eq!(set("* Task\n", Some('B')).unwrap(), "* [#B] Task\n");
    assert_eq!(set("* [#A] Task\n", Some('C')).unwrap(), "* [#C] Task\n");
    assert_eq!(set("* [#A] Task\n", Some('c')).unwrap(), "* [#C] Task\n");
    // idempotent
    let d = doc("* [#A] Task\n");
    assert!(set_priority(&d, 0, Some('A')).unwrap().splices.is_empty());
}

#[test]
fn remove_with_space() {
    assert_eq!(set("* TODO [#A] Task\n", Some(' ')).unwrap(), "* TODO Task\n");
    assert_eq!(set("* TODO Task\n", Some(' ')), Err(OpError::NoPriority));
    assert_eq!(set("* TODO Task\n", None), Err(OpError::NoPriority));
    assert_eq!(set("* [#A] Task\n", None).unwrap(), "* Task\n");
}

#[test]
fn keyword_and_tags_untouched() {
    let t = "** TODO Task :a:b:\nbody\n";
    let want = format!("** TODO [#A] Task{}:a:b:\nbody\n", " ".repeat(55));
    assert_eq!(set(t, Some('A')).unwrap(), want);
    let d = doc(t);
    let r = set_priority(&d, 0, Some('A')).unwrap();
    for s in &r.splices {
        assert!(s.from >= d.outline.headlines[0].line_start && s.to <= d.outline.headlines[0].line_end);
    }
    assert_eq!(set(&want, Some(' ')).unwrap(), format!("** TODO Task{}:a:b:\nbody\n", " ".repeat(60)));
    // a long title keeps one space before the tags
    let long = format!("* {} :t:\n", "x".repeat(90));
    assert_eq!(set(&long, Some('A')).unwrap(), format!("* [#A] {} :t:\n", "x".repeat(90)));
}

#[test]
fn invalid_letter_message() {
    let e = set("* Task\n", Some('Z')).unwrap_err();
    assert_eq!(e, OpError::NoSuchPriority { highest: 'A', lowest: 'C' });
    assert_eq!(set("* Task\n", Some('5')), Err(OpError::NoSuchPriority { highest: 'A', lowest: 'C' }));
    assert_eq!(e.message(), "Priority out of range");
}

#[test]
fn priorities_line_parse_errors_use_defaults() {
    for line in ["#+PRIORITIES:", "#+PRIORITIES: A", "#+PRIORITIES: A C", "#+PRIORITIES: AB C B", "#+PRIORITIES: C A B", "#+PRIORITIES: A C Z", "#+PRIORITIES: A C B D"] {
        let s = doc(&format!("{line}\n* x\n")).settings;
        assert_eq!((s.priority_highest, s.priority_lowest, s.priority_default), ('A', 'C', 'B'), "{line}");
    }
    let s = doc("#+priorities: 1 5 3\n").settings;
    assert_eq!((s.priority_highest, s.priority_lowest, s.priority_default), ('1', '5', '3'));
    let d = Defaults { priority_highest: 'A', priority_lowest: 'F', priority_default: 'D', ..Defaults::default() };
    let s = Document::parse("#+PRIORITIES: bad\n".into(), &d).settings;
    assert_eq!(s.priority_lowest, 'F');
}

#[test]
fn not_a_heading_and_crlf_bom() {
    let d = doc("* a\n");
    assert_eq!(priority_step(&d, 5, true), Err(OpError::NotOnHeading));
    assert_eq!(step("\u{feff}* Task\r\nbody\r\n", true).unwrap(), "\u{feff}* [#B] Task\r\nbody\r\n");
    assert_eq!(step("* [#A] Täsk :é:\r\n", false).unwrap(), format!("* [#B] Täsk{}:é:\r\n", " ".repeat(77 - 11 - 3)));
}

#[test]
fn comment_heading_cookie_before_comment() {
    assert_eq!(step("* COMMENT x\n", true).unwrap(), "* [#B] COMMENT x\n");
    assert_eq!(step("* TODO COMMENT x\n", true).unwrap(), "* TODO [#B] COMMENT x\n");
    let mut t = "* COMMENT x\n".to_string();
    for _ in 0..3 {
        t = step(&t, true).unwrap();
        assert!(t.matches("[#").count() <= 1, "{t:?}");
    }
    // B, A, then none.
    assert_eq!(t, "* COMMENT x\n");
}

#[test]
fn priorities_non_ascii_letters_use_defaults() {
    let s = doc("#+PRIORITIES: A \u{e9} C\n* x\n").settings;
    assert_eq!((s.priority_highest, s.priority_lowest, s.priority_default), ('A', 'C', 'B'));
    let s = doc("#+PRIORITIES: A [ C\n* x\n").settings;
    assert_eq!((s.priority_highest, s.priority_lowest, s.priority_default), ('A', 'C', 'B'));
}

#[test]
fn fuzz_only_heading_line_is_touched_and_never_panics() {
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let pieces = ["*", " ", "  ", "TODO", "DONE", "[#A]", "[#B]", "[#C]", "[#Z]", "[#", "é", "日本", "😀", ":a:", ":é:b:", "x", "\t", "\r", "COMMENT", "\u{feff}"];
    for _ in 0..3000 {
        let mut text = String::new();
        if next() % 4 == 0 {
            text.push('\u{feff}');
        }
        if next() % 5 == 0 {
            text.push_str("#+PRIORITIES: A E C\n");
        }
        let nl = if next() % 3 == 0 { "\r\n" } else { "\n" };
        text.push_str("pre");
        text.push_str(nl);
        text.push_str("* ");
        for _ in 0..next() % 8 {
            text.push_str(pieces[(next() % pieces.len() as u64) as usize]);
        }
        text.push_str(nl);
        text.push_str("** [#B] second é");
        text.push_str(nl);
        let d = doc(&text);
        for idx in 0..d.outline.headlines.len() {
            let h = &d.outline.headlines[idx];
            let (ls, le) = (h.line_start, h.line_end);
            let mut ops: Vec<Result<OpResult, OpError>> = vec![priority_step(&d, idx, true), priority_step(&d, idx, false), set_priority(&d, idx, None)];
            for c in ['A', 'B', 'E', 'Z', ' ', 'é', '😀', '1'] {
                ops.push(set_priority(&d, idx, Some(c)));
            }
            for r in ops.into_iter().flatten() {
                for s in &r.splices {
                    assert!(s.from >= ls && s.to <= le + 1 && s.from <= s.to, "{text:?} {s:?}");
                    assert!(text.is_char_boundary(s.from) && text.is_char_boundary(s.to), "{text:?} {s:?}");
                }
                let out = apply_splices(&text, &r.splices);
                // Everything outside the heading line is byte for byte as it was.
                assert!(out.starts_with(&text[..ls]) && out.ends_with(&text[le..]), "{text:?}");
                assert!(out.is_char_boundary(r.caret.min(out.len())) && r.caret <= out.len());
                let nd = doc(&out);
                // A cookie added to a heading without one is read back by the scanner.
                if d.outline.headlines[idx].priority.is_none() {
                    assert!(nd.outline.headlines[idx].priority.is_some(), "{text:?} -> {out:?}");
                }
            }
        }
    }
}

#[test]
fn mixed_priority_range_uses_defaults() {
    let s = doc("#+PRIORITIES: 1 Z 5\n* [#9] x\n").settings;
    assert_eq!((s.priority_highest, s.priority_lowest, s.priority_default), ('A', 'C', 'B'));
    let mut t = "#+PRIORITIES: 1 Z 5\n* [#C] x\n".to_string();
    for _ in 0..3 {
        t = step_at(&t);
        assert!(t.matches("[#").count() <= 1, "{t:?}");
    }
}

fn step_at(t: &str) -> String {
    let d = doc(t);
    let at = t.find("* ").unwrap();
    match priority_step(&d, at, false) {
        Ok(r) => apply_splices(t, &r.splices),
        Err(_) => t.to_string(),
    }
}
