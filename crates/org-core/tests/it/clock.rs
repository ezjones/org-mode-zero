use org_core::ops::clock::{
    ClockTime, OpenClock, clock_cancel, clock_in, clock_out, find_open_clock,
    heading_clock_minutes,
};
use org_core::{Defaults, Document, OpError, Stamp, apply_splices};

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

fn ct(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> ClockTime {
    ClockTime {
        year,
        month,
        day,
        hour,
        minute,
    }
}

#[test]
fn clock_in_creates_logbook_after_heading_planning_and_properties() {
    let now = ct(2026, 12, 21, 10, 15);

    // Plain heading with body
    let d = doc("* Task\nBody\n");
    let s = clock_in(&d, 0, now, true).unwrap();
    assert_eq!(
        apply_splices(&d.text, &s),
        "* Task\n:LOGBOOK:\nCLOCK: [2026-12-21 Mon 10:15]\n:END:\nBody\n"
    );

    // Heading with planning line
    let d = doc("* Task\nSCHEDULED: <2026-12-21 Mon>\nBody\n");
    let s = clock_in(&d, 0, now, true).unwrap();
    assert_eq!(
        apply_splices(&d.text, &s),
        "* Task\nSCHEDULED: <2026-12-21 Mon>\n:LOGBOOK:\nCLOCK: [2026-12-21 Mon 10:15]\n:END:\nBody\n"
    );

    // Heading with planning line and :PROPERTIES:
    let d = doc("* Task\nSCHEDULED: <2026-12-21 Mon>\n:PROPERTIES:\n:ID: x\n:END:\nBody\n");
    let s = clock_in(&d, 0, now, true).unwrap();
    assert_eq!(
        apply_splices(&d.text, &s),
        "* Task\nSCHEDULED: <2026-12-21 Mon>\n:PROPERTIES:\n:ID: x\n:END:\n:LOGBOOK:\nCLOCK: [2026-12-21 Mon 10:15]\n:END:\nBody\n"
    );

    // Heading at EOF without trailing newline
    let d = doc("* Task");
    let s = clock_in(&d, 0, now, true).unwrap();
    assert_eq!(
        apply_splices(&d.text, &s),
        "* Task\n:LOGBOOK:\nCLOCK: [2026-12-21 Mon 10:15]\n:END:\n"
    );
}

#[test]
fn clock_in_reuses_existing_logbook_and_preserves_indent() {
    let now = ct(2026, 12, 21, 10, 15);
    let d = doc(
        "\
* Task
  :LOGBOOK:
  CLOCK: [2026-12-21 Mon 09:00]--[2026-12-21 Mon 09:30] =>  0:30
  :END:
Body
",
    );
    let s = clock_in(&d, 0, now, true).unwrap();
    assert_eq!(
        apply_splices(&d.text, &s),
        "\
* Task
  :LOGBOOK:
  CLOCK: [2026-12-21 Mon 10:15]
  CLOCK: [2026-12-21 Mon 09:00]--[2026-12-21 Mon 09:30] =>  0:30
  :END:
Body
"
    );
}

#[test]
fn clock_in_without_drawer_places_below_meta() {
    let now = ct(2026, 12, 21, 10, 15);

    let d = doc("* Task\n:PROPERTIES:\n:ID: a\n:END:\nBody\n");
    let s = clock_in(&d, 0, now, false).unwrap();
    assert_eq!(
        apply_splices(&d.text, &s),
        "* Task\n:PROPERTIES:\n:ID: a\n:END:\nCLOCK: [2026-12-21 Mon 10:15]\nBody\n"
    );

    // Matches indentation of an existing CLOCK: line right below meta.
    let d = doc(
        "\
* Task
  CLOCK: [2026-12-21 Mon 09:00]--[2026-12-21 Mon 09:30] =>  0:30
Body
",
    );
    let s = clock_in(&d, 0, now, false).unwrap();
    assert_eq!(
        apply_splices(&d.text, &s),
        "\
* Task
  CLOCK: [2026-12-21 Mon 10:15]
  CLOCK: [2026-12-21 Mon 09:00]--[2026-12-21 Mon 09:30] =>  0:30
Body
"
    );

    // Does not insert into an existing :LOGBOOK: when into_drawer is false.
    let d = doc("* Task\n:LOGBOOK:\n- Note\n:END:\n");
    let s = clock_in(&d, 0, now, false).unwrap();
    assert_eq!(
        apply_splices(&d.text, &s),
        "* Task\nCLOCK: [2026-12-21 Mon 10:15]\n:LOGBOOK:\n- Note\n:END:\n"
    );
}

#[test]
fn clock_in_crlf_and_bom_preserved() {
    let now = ct(2026, 12, 21, 10, 15);

    let mut d = doc("\u{feff}* Task\r\nBody\r\n");
    let s = clock_in(&d, 0, now, true).unwrap();
    d.edit(&s, &Defaults::default());
    assert_eq!(
        d.text,
        "\u{feff}* Task\r\n:LOGBOOK:\r\nCLOCK: [2026-12-21 Mon 10:15]\r\n:END:\r\nBody\r\n"
    );
    assert!(d.outline.bom);
    assert!(d.outline.crlf);

    let out = clock_out(&d, ct(2026, 12, 21, 10, 20)).unwrap();
    d.edit(&out, &Defaults::default());
    assert_eq!(
        d.text,
        "\u{feff}* Task\r\n:LOGBOOK:\r\nCLOCK: [2026-12-21 Mon 10:15]--[2026-12-21 Mon 10:20] =>  0:05\r\n:END:\r\nBody\r\n"
    );
}

#[test]
fn clock_in_invalid_heading_errors() {
    let d = doc("* Only\n");
    assert_eq!(
        clock_in(&d, 1, ct(2026, 12, 21, 10, 0), true),
        Err(OpError::NotOnHeading)
    );
}

#[test]
fn clock_out_durations_and_negative_clamp() {
    let cases = [
        // 0 minutes
        (
            ct(2026, 12, 21, 10, 15),
            ct(2026, 12, 21, 10, 15),
            "CLOCK: [2026-12-21 Mon 10:15]--[2026-12-21 Mon 10:15] =>  0:00",
        ),
        // 5 minutes
        (
            ct(2026, 12, 21, 10, 15),
            ct(2026, 12, 21, 10, 20),
            "CLOCK: [2026-12-21 Mon 10:15]--[2026-12-21 Mon 10:20] =>  0:05",
        ),
        // 90 minutes (1:30)
        (
            ct(2026, 12, 21, 10, 15),
            ct(2026, 12, 21, 11, 45),
            "CLOCK: [2026-12-21 Mon 10:15]--[2026-12-21 Mon 11:45] =>  1:30",
        ),
        // >10 hours (12:00, right-aligned 2-char hours)
        (
            ct(2026, 12, 21, 0, 0),
            ct(2026, 12, 21, 12, 0),
            "CLOCK: [2026-12-21 Mon 00:00]--[2026-12-21 Mon 12:00] => 12:00",
        ),
        // Multi-day across leap day (2024-02-28 Wed 12:00 -> 2024-03-01 Fri 12:05 = 48:05)
        (
            ct(2024, 2, 28, 12, 0),
            ct(2024, 3, 1, 12, 5),
            "CLOCK: [2024-02-28 Wed 12:00]--[2024-03-01 Fri 12:05] => 48:05",
        ),
        // now < start clamped to 0:00
        (
            ct(2026, 12, 21, 10, 15),
            ct(2026, 12, 21, 9, 0),
            "CLOCK: [2026-12-21 Mon 10:15]--[2026-12-21 Mon 09:00] =>  0:00",
        ),
    ];

    for (start, end, want_line) in cases {
        let base = doc("* Task\n");
        let s1 = clock_in(&base, 0, start, true).unwrap();
        let after_in = doc(&apply_splices(&base.text, &s1));
        let s2 = clock_out(&after_in, end).unwrap();
        let after_out = apply_splices(&after_in.text, &s2);
        assert_eq!(
            after_out,
            format!("* Task\n:LOGBOOK:\n{want_line}\n:END:\n")
        );
    }

    // No open clock -> Err
    let closed = doc("* Task\n:LOGBOOK:\nCLOCK: [2026-12-21 Mon 09:00]--[2026-12-21 Mon 09:10] =>  0:10\n:END:\n");
    assert_eq!(
        clock_out(&closed, ct(2026, 12, 21, 10, 0)),
        Err(OpError::NotOnTimestamp)
    );
}

#[test]
fn clock_cancel_cleans_empty_logbook_and_preserves_prior_entries() {
    // Sole line inside :LOGBOOK: removes the entire drawer.
    let d = doc("* Task\n:LOGBOOK:\nCLOCK: [2026-12-21 Mon 10:15]\n:END:\nBody\n");
    let s = clock_cancel(&d).unwrap();
    assert_eq!(apply_splices(&d.text, &s), "* Task\nBody\n");

    // CRLF + BOM + sole line inside :LOGBOOK:
    let d_crlf = doc("\u{feff}* Task\r\n:LOGBOOK:\r\nCLOCK: [2026-12-21 Mon 10:15]\r\n:END:\r\n");
    let s_crlf = clock_cancel(&d_crlf).unwrap();
    assert_eq!(apply_splices(&d_crlf.text, &s_crlf), "\u{feff}* Task\r\n");

    // Prior entry in :LOGBOOK: keeps the drawer and prior entry.
    let d_keep = doc(
        "\
* Task
:LOGBOOK:
CLOCK: [2026-12-21 Mon 10:15]
CLOCK: [2026-12-21 Mon 09:00]--[2026-12-21 Mon 09:30] =>  0:30
:END:
",
    );
    let s_keep = clock_cancel(&d_keep).unwrap();
    assert_eq!(
        apply_splices(&d_keep.text, &s_keep),
        "\
* Task
:LOGBOOK:
CLOCK: [2026-12-21 Mon 09:00]--[2026-12-21 Mon 09:30] =>  0:30
:END:
"
    );

    // Bare CLOCK: line outside :LOGBOOK: removes only that line.
    let d_bare = doc("* Task\nCLOCK: [2026-12-21 Mon 10:15]\nBody\n");
    let s_bare = clock_cancel(&d_bare).unwrap();
    assert_eq!(apply_splices(&d_bare.text, &s_bare), "* Task\nBody\n");

    // No open clock -> Err
    let none = doc("* Task\nBody\n");
    assert_eq!(clock_cancel(&none), Err(OpError::NotOnTimestamp));
}

#[test]
fn find_open_clock_skips_closed_clocks_and_code_blocks() {
    let text = "\
* First
:LOGBOOK:
CLOCK: [2026-12-21 Mon 08:00]--[2026-12-21 Mon 08:30] =>  0:30
:END:
#+BEGIN_SRC org
CLOCK: [2026-12-21 Mon 09:00]
#+END_SRC
* Second
:LOGBOOK:
CLOCK: [2026-12-21 Mon 10:15]
:END:
";
    let d = doc(text);
    let line_start = text.find("CLOCK: [2026-12-21 Mon 10:15]").unwrap();
    let line_end = line_start + "CLOCK: [2026-12-21 Mon 10:15]".len();
    assert_eq!(
        find_open_clock(&d),
        Some(OpenClock {
            heading: 1,
            line_range: line_start..line_end,
            start: ct(2026, 12, 21, 10, 15),
        })
    );

    let no_open = doc("* A\nCLOCK: <2026-12-21 Mon 10:15>\n");
    assert_eq!(find_open_clock(&no_open), None);
}

#[test]
fn heading_clock_minutes_sums_entry_only() {
    let d = doc(
        "\
* Parent
:LOGBOOK:
CLOCK: [2026-12-21 Mon 14:00]
CLOCK: [2026-12-21 Mon 10:15]--[2026-12-21 Mon 10:20] =>  0:05
CLOCK: [2026-12-21 Mon 11:00]--[2026-12-21 Mon 12:30] =>  1:30
:END:
CLOCK: [2026-12-21 Mon 00:00]--[2026-12-21 Mon 12:00] => 12:00
#+BEGIN_SRC org
CLOCK: [2026-12-21 Mon 01:00]--[2026-12-21 Mon 02:00] =>  1:00
#+END_SRC
** Child
:LOGBOOK:
CLOCK: [2026-12-21 Mon 13:00]--[2026-12-21 Mon 13:45] =>  0:45
:END:
",
    );
    // Parent: 5 + 90 + 720 = 815 (ignores open clock, src block, and child heading)
    assert_eq!(heading_clock_minutes(&d, 0), 815);
    // Child: 45
    assert_eq!(heading_clock_minutes(&d, 1), 45);
    // Out-of-range heading
    assert_eq!(heading_clock_minutes(&d, 99), 0);
}

#[test]
fn clock_time_stamp_conversion_and_formatting() {
    let t = ct(2026, 12, 21, 9, 5);
    assert_eq!(t.format_inactive(), "[2026-12-21 Mon 09:05]");
    let stamp = t.to_stamp();
    assert_eq!(
        stamp,
        Stamp {
            year: 2026,
            month: 12,
            day: 21,
            weekday: 0,
            hour: 9,
            minute: 5,
        }
    );
    assert_eq!(ClockTime::from_stamp(&stamp), t);
    assert_eq!(ct(2026, 12, 21, 10, 35).minutes_since(t), 90);
    assert_eq!(ct(2026, 12, 21, 8, 0).minutes_since(t), 0);
}
