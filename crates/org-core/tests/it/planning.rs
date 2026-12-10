//! Schedule, deadline and remove on a heading's planning line (`org-schedule`, `org-deadline`).
use org_core::*;

fn d(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

fn ans(y: i32, m: u8, day: u8) -> DateAnswer {
    DateAnswer {
        date: (y, m, day),
        time: None,
        end_time: None,
        repeater: None,
        warning: None,
    }
}

/// Run the op on the heading owning `caret`; the new text and caret.
fn run(
    t: &str,
    caret: usize,
    kind: PlanKind,
    a: Option<&DateAnswer>,
) -> Result<(String, usize), OpError> {
    let doc = d(t);
    let h = heading_index_at(&doc.outline, caret);
    let r = set_planning(&doc, h, caret, kind, a)?;
    Ok((apply_splices(t, &r.splices), r.caret))
}

fn sched(t: &str, a: &DateAnswer) -> String {
    run(t, 0, PlanKind::Scheduled, Some(a)).unwrap().0
}

#[test]
fn schedule_bare_heading_adds_line() {
    let a = ans(2026, 11, 22);
    assert_eq!(
        sched("* TODO Task\nbody\n", &a),
        "* TODO Task\nSCHEDULED: <2026-11-22 Sun>\nbody\n"
    );
}

#[test]
fn schedule_after_closed_keeps_order() {
    // Org drops CLOSED when it plans (org-add-planning-info is called with 'closed to remove).
    let a = ans(2026, 11, 24);
    assert_eq!(
        sched("* DONE Task\nCLOSED: [2026-11-20 Fri 09:00]\nbody\n", &a),
        "* DONE Task\nSCHEDULED: <2026-11-24 Tue>\nbody\n"
    );
    // A deadline already there stays, after the new SCHEDULED.
    assert_eq!(
        sched(
            "* DONE Task\nCLOSED: [2026-11-20 Fri 09:00] DEADLINE: <2026-11-25 Wed>\n",
            &a
        ),
        "* DONE Task\nSCHEDULED: <2026-11-24 Tue> DEADLINE: <2026-11-25 Wed>\n"
    );
}

#[test]
fn schedule_with_drawer() {
    let a = ans(2026, 11, 27);
    assert_eq!(
        sched("* Task\n:PROPERTIES:\n:ID: x\n:END:\nbody\n", &a),
        "* Task\nSCHEDULED: <2026-11-27 Fri>\n:PROPERTIES:\n:ID: x\n:END:\nbody\n"
    );
}

#[test]
fn reschedule_keeps_repeater() {
    let a = ans(2026, 11, 24);
    assert_eq!(
        sched("* TODO Task\nSCHEDULED: <2026-11-21 Sat +1w>\n", &a),
        "* TODO Task\nSCHEDULED: <2026-11-24 Tue +1w>\n"
    );
    // A repeater in the answer wins.
    let mut b = ans(2026, 11, 24);
    b.repeater = Some("++2d".into());
    assert_eq!(
        sched("* TODO Task\nSCHEDULED: <2026-11-21 Sat +1w>\n", &b),
        "* TODO Task\nSCHEDULED: <2026-11-24 Tue ++2d>\n"
    );
    // Time and repeater together.
    let mut c = ans(2026, 11, 24);
    c.time = Some((14, 0));
    assert_eq!(
        sched("* TODO Task\nSCHEDULED: <2026-11-21 Sat +1w>\n", &c),
        "* TODO Task\nSCHEDULED: <2026-11-24 Tue 14:00 +1w>\n"
    );
}

#[test]
fn deadline_and_scheduled_order() {
    // The entry just set goes first on the line, as Org does.
    let a = ans(2026, 11, 25);
    let (t, _) = run(
        "* TODO Task\nSCHEDULED: <2026-11-22 Sun>\n",
        0,
        PlanKind::Deadline,
        Some(&a),
    )
    .unwrap();
    assert_eq!(
        t,
        "* TODO Task\nDEADLINE: <2026-11-25 Wed> SCHEDULED: <2026-11-22 Sun>\n"
    );
    // Resetting the scheduled one puts it back in front.
    let b = ans(2026, 11, 26);
    assert_eq!(
        sched(&t, &b),
        "* TODO Task\nSCHEDULED: <2026-11-26 Thu> DEADLINE: <2026-11-25 Wed>\n"
    );
    // Same date again changes nothing.
    assert_eq!(sched(&sched(&t, &b), &b), sched(&t, &b));
}

#[test]
fn remove_deletes_empty_line() {
    let t = "* TODO Task\nSCHEDULED: <2026-11-22 Sun>\nbody\n";
    let (n, c) = run(t, 0, PlanKind::Scheduled, None).unwrap();
    assert_eq!((n.as_str(), c), ("* TODO Task\nbody\n", 0));
    // Another keyword stays.
    let t = "* TODO Task\nSCHEDULED: <2026-11-22 Sun> DEADLINE: <2026-11-25 Wed>\nbody\n";
    assert_eq!(
        run(t, 0, PlanKind::Scheduled, None).unwrap().0,
        "* TODO Task\nDEADLINE: <2026-11-25 Wed>\nbody\n"
    );
    let t = "* TODO Task\nDEADLINE: <2026-11-25 Wed> SCHEDULED: <2026-11-22 Sun>\nbody\n";
    assert_eq!(
        run(t, 0, PlanKind::Scheduled, None).unwrap().0,
        "* TODO Task\nDEADLINE: <2026-11-25 Wed>\nbody\n"
    );
    // CLOSED stays too.
    let t = "* DONE Task\nCLOSED: [2026-11-20 Fri 09:00] SCHEDULED: <2026-11-22 Sun>\n";
    assert_eq!(
        run(t, 0, PlanKind::Scheduled, None).unwrap().0,
        "* DONE Task\nCLOSED: [2026-11-20 Fri 09:00]\n"
    );
    // Nothing to remove: no splices, caret unchanged.
    let doc = d("* TODO Task\nbody\n");
    let r = set_planning(&doc, Some(0), 5, PlanKind::Deadline, None).unwrap();
    assert_eq!((r.splices.len(), r.caret), (0, 5));
}

#[test]
fn crlf_planning() {
    let a = ans(2026, 11, 22);
    assert_eq!(
        sched("* TODO Task\r\nbody\r\n", &a),
        "* TODO Task\r\nSCHEDULED: <2026-11-22 Sun>\r\nbody\r\n"
    );
    let t = "* TODO Task\r\nSCHEDULED: <2026-11-22 Sun>\r\nbody\r\n";
    assert_eq!(
        run(t, 0, PlanKind::Scheduled, None).unwrap().0,
        "* TODO Task\r\nbody\r\n"
    );
    // BOM kept, still first.
    let t = "\u{feff}* TODO Task\r\nbody\r\n";
    let (n, c) = run(t, 3, PlanKind::Scheduled, Some(&a)).unwrap();
    assert_eq!(
        n,
        "\u{feff}* TODO Task\r\nSCHEDULED: <2026-11-22 Sun>\r\nbody\r\n"
    );
    assert_eq!(c, 3);
}

#[test]
fn eof_no_newline() {
    let a = ans(2026, 11, 22);
    assert_eq!(
        sched("* TODO Task", &a),
        "* TODO Task\nSCHEDULED: <2026-11-22 Sun>"
    );
    assert_eq!(
        run(
            "* TODO Task\nSCHEDULED: <2026-11-22 Sun>",
            0,
            PlanKind::Scheduled,
            None
        )
        .unwrap()
        .0,
        "* TODO Task\n"
    );
}

#[test]
fn not_on_heading_is_message() {
    let t = "preamble\n* H\n";
    let doc = d(t);
    assert_eq!(heading_index_at(&doc.outline, 2), None);
    let a = ans(2026, 11, 22);
    let e = set_planning(&doc, None, 2, PlanKind::Scheduled, Some(&a)).unwrap_err();
    assert_eq!(e, OpError::NotOnHeading);
    assert_eq!(e.message(), "Not on a heading");
}

#[test]
fn level_40_heading_planning() {
    let a = ans(2026, 11, 22);
    let t = format!("{} deep\nbody\n", "*".repeat(40));
    assert_eq!(
        sched(&t, &a),
        format!(
            "{} deep\nSCHEDULED: <2026-11-22 Sun>\nbody\n",
            "*".repeat(40)
        )
    );
}

#[test]
fn caret_follows_text() {
    let a = ans(2026, 11, 22);
    // In the body: shifted by the inserted line.
    let t = "* TODO Task\nbody text\n";
    let (n, c) = run(t, 14, PlanKind::Scheduled, Some(&a)).unwrap();
    assert_eq!(&n[c..c + 4], "dy t");
    // At the end of the heading line: stays before the new line.
    let (_, c) = run(t, 11, PlanKind::Scheduled, Some(&a)).unwrap();
    assert_eq!(c, 11);
}

/// Splices stay inside the heading line and its planning line; the rest is byte for byte as it was, and
/// a second identical set changes nothing.
#[test]
fn splices_stay_in_line_range() {
    let mut cases: Vec<String> = org_fixtures::edge_cases()
        .into_iter()
        .map(|c| c.1)
        .collect();
    cases.push(org_fixtures::journal(30_000, 5));
    cases.push(
        "* A\nSCHEDULED: <2026-11-21 Sat +1w> DEADLINE: <2026-11-30 Mon -3d>\nx\n** B\r\n".into(),
    );
    cases.push(
        "* A\n  CLOSED: [2026-11-20 Fri 09:00]  \nCLOSED: [x]\n* B\nDEADLINE: <2026-11-30 Mon>"
            .into(),
    );
    let mut state = 12345u64;
    let mut n_ops = 0;
    for text in cases {
        let doc = d(&text);
        let hs = doc.outline.headlines.len();
        if hs == 0 {
            continue;
        }
        for step in 0..60 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let i = (state >> 33) as usize % hs;
            let h = &doc.outline.headlines[i];
            let end = h.planning.as_ref().map_or(h.line_end, |p| {
                let tail = &text[p.end..];
                p.end
                    + if tail.starts_with("\r\n") {
                        2
                    } else {
                        usize::from(tail.starts_with('\n'))
                    }
            });
            let kind = if step % 2 == 0 {
                PlanKind::Scheduled
            } else {
                PlanKind::Deadline
            };
            let a = ans(2026, 1 + (step % 12) as u8, 1 + (step % 28) as u8);
            let remove = step % 5 == 4;
            let r =
                set_planning(&doc, Some(i), h.line_start, kind, (!remove).then_some(&a)).unwrap();
            for s in &r.splices {
                assert!(
                    s.from >= h.line_start && s.to <= end,
                    "splice {s:?} outside {}..{end}",
                    h.line_start
                );
                assert!(s.to >= s.from);
            }
            let new = apply_splices(&text, &r.splices);
            let removed: usize = r.splices.iter().map(|s| s.to - s.from).sum();
            let added: usize = r.splices.iter().map(|s| s.insert.len()).sum();
            assert_eq!(new.len() + removed, text.len() + added);
            assert!(new.starts_with(&text[..h.line_start]));
            assert!(new.ends_with(&text[end..]));
            assert!(new.is_char_boundary(r.caret));
            // Idempotent.
            let d2 = d(&new);
            let h2 = heading_index_at(&d2.outline, h.line_start).unwrap();
            let r2 = set_planning(&d2, Some(h2), r.caret, kind, (!remove).then_some(&a)).unwrap();
            assert!(
                r2.splices.is_empty(),
                "not idempotent on {text:?} heading {i}, got {new:?} then {r2:?}"
            );
            n_ops += 1;
        }
    }
    assert!(n_ops > 100);
}
