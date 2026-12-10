use crate::common::*;
use org_core::*;

fn set(t: &str, idx: usize, k: &str, v: &str) -> String {
    run(t, |d| set_property(d, idx, k, v))
}

fn del(t: &str, idx: usize, k: &str) -> String {
    run(t, |d| remove_property(d, idx, k))
}

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

#[test]
fn set_creates_drawer_after_planning() {
    assert_eq!(
        set("* H\nSCHEDULED: <2026-11-22 Sun>\nbody\n", 0, "ICON", "scroll"),
        "* H\nSCHEDULED: <2026-11-22 Sun>\n:PROPERTIES:\n:ICON:     scroll\n:END:\nbody\n"
    );
}

#[test]
fn set_creates_drawer_without_planning() {
    assert_eq!(set("* H\nbody\n", 0, "ICON", "scroll"), "* H\n:PROPERTIES:\n:ICON:     scroll\n:END:\nbody\n");
}

#[test]
fn set_replaces_first_duplicate() {
    assert_eq!(
        set("* H\n:PROPERTIES:\n:ICON: a\n:ICON: b\n:END:\n", 0, "ICON", "c"),
        "* H\n:PROPERTIES:\n:ICON:     c\n:ICON: b\n:END:\n"
    );
}

#[test]
fn set_plus_appends_line() {
    assert_eq!(
        set("* H\n:PROPERTIES:\n:ICON: a\n:END:\n", 0, "ICON+", "b"),
        "* H\n:PROPERTIES:\n:ICON: a\n:ICON+:    b\n:END:\n"
    );
}

#[test]
fn set_keeps_other_lines_untouched() {
    let t = "pre\n* A\n:PROPERTIES:\n:ID: x\n  :odd:   keep  \n:END:\ntext\n* B\n:PROPERTIES:\n:ID: y\n:END:\n";
    let after = set(t, 0, "ICON", "scroll");
    assert_eq!(
        after,
        "pre\n* A\n:PROPERTIES:\n:ID: x\n  :odd:   keep  \n:ICON:     scroll\n:END:\ntext\n* B\n:PROPERTIES:\n:ID: y\n:END:\n"
    );
    let r = set_property(&doc(t), 0, "ICON", "scroll").unwrap();
    assert!(r.splices.iter().all(|s| s.from >= t.find(":END:").unwrap() && s.to <= t.find(":END:").unwrap() + 0));
}

#[test]
fn remove_last_property_removes_drawer() {
    assert_eq!(del("* H\n:PROPERTIES:\n:ICON: x\n:END:\nbody\n", 0, "ICON"), "* H\nbody\n");
    assert_eq!(
        del("* H\n:PROPERTIES:\n:ID: a\n:ICON: x\n:END:\n", 0, "ICON"),
        "* H\n:PROPERTIES:\n:ID: a\n:END:\n"
    );
}

#[test]
fn remove_missing_is_error() {
    assert_eq!(err("* H\nbody\n", |d| remove_property(d, 0, "ICON")), OpError::NoSuchProperty);
    assert_eq!(err("* H\n:PROPERTIES:\n:ID: a\n:END:\n", |d| remove_property(d, 0, "ICON")), OpError::NoSuchProperty);
}

#[test]
fn bad_key_and_multiline_refused() {
    for k in ["", "A B", "A:B", "+", "A\tB"] {
        assert_eq!(err("* H\n", |d| set_property(d, 0, k, "v")), OpError::BadPropertyKey, "{k:?}");
    }
    assert_eq!(err("* H\n", |d| set_property(d, 0, "K", "a\nb")), OpError::MultilineValue);
    assert_eq!(err("* H\n", |d| set_property(d, 0, "K", "a\rb")), OpError::MultilineValue);
    assert_eq!(err("* H\n", |d| remove_property(d, 0, "A B")), OpError::BadPropertyKey);
    assert_eq!(err("* H\n", |d| set_property(d, 3, "K", "v")), OpError::NotOnHeading);
}

#[test]
fn crlf_and_bom_kept() {
    assert_eq!(set("* H\r\nbody\r\n", 0, "ICON", "s"), "* H\r\n:PROPERTIES:\r\n:ICON:     s\r\n:END:\r\nbody\r\n");
    assert_eq!(set("\u{feff}* H\nbody\n", 0, "ICON", "s"), "\u{feff}* H\n:PROPERTIES:\n:ICON:     s\n:END:\nbody\n");
    assert_eq!(del("* H\r\n:PROPERTIES:\r\n:ICON: x\r\n:END:\r\nbody\r\n", 0, "ICON"), "* H\r\nbody\r\n");
    assert_eq!(
        set("* H\r\n:PROPERTIES:\r\n:ID: x\r\n:END:\r\n", 0, "ICON", "s"),
        "* H\r\n:PROPERTIES:\r\n:ID: x\r\n:ICON:     s\r\n:END:\r\n"
    );
    let r = set_property(&doc("\u{feff}* H\n"), 0, "ICON", "s").unwrap();
    assert!(r.caret >= 3);
}

#[test]
fn set_in_last_heading_without_final_newline() {
    assert_eq!(set("* A\n* B", 1, "ICON", "s"), "* A\n* B\n:PROPERTIES:\n:ICON:     s\n:END:\n");
    assert_eq!(set("* H", 0, "ICON", "s"), "* H\n:PROPERTIES:\n:ICON:     s\n:END:\n");
    assert_eq!(
        set("* H\nSCHEDULED: <2026-11-22 Sun>", 0, "ICON", "s"),
        "* H\nSCHEDULED: <2026-11-22 Sun>\n:PROPERTIES:\n:ICON:     s\n:END:\n"
    );
    assert_eq!(set("* A\r\n* B", 1, "ICON", "s"), "* A\r\n* B\r\n:PROPERTIES:\r\n:ICON:     s\r\n:END:\r\n");
}

#[test]
fn drawer_not_closed_is_plain_text_so_new_drawer_is_made() {
    assert_eq!(
        set("* H\n:PROPERTIES:\n:ICON: x\n* I\n", 0, "COLOR", "red"),
        "* H\n:PROPERTIES:\n:COLOR:    red\n:END:\n:PROPERTIES:\n:ICON: x\n* I\n"
    );
}

#[test]
fn caret_and_splices_minimal() {
    let t = "a\n* H\nbody\n";
    let r = set_property(&doc(t), 0, "ICON", "s").unwrap();
    assert_eq!(r.caret, 2);
    assert_eq!(r.splices.len(), 1);
    assert_eq!((r.splices[0].from, r.splices[0].to), (6, 6));
    let t = "* H\n:PROPERTIES:\n:ID: a\n:ICON: x\n:END:\nbody\n";
    let r = set_property(&doc(t), 0, "ICON", "y").unwrap();
    assert_eq!(r.splices.len(), 1);
    assert_eq!(&t[r.splices[0].from..r.splices[0].to], ":ICON: x");
    // The same value changes nothing.
    assert!(set_property(&doc(t), 0, "ICON", "x").unwrap().splices.is_empty());
    assert!(set_property(&doc(t), 0, "ICON", "  x ").unwrap().splices.is_empty());
}

#[test]
fn update_remove_missing_is_no_op() {
    let r = update_properties(&doc("* H\nbody\n"), 0, &[("ICON", None), ("COLOR", None)]).unwrap();
    assert!(r.splices.is_empty());
    let r = update_properties(&doc("* H\n:PROPERTIES:\n:ID: a\n:END:\n"), 0, &[("ICON", None)]).unwrap();
    assert!(r.splices.is_empty());
}

#[test]
fn update_two_keys_one_call() {
    let t = "* H\n:PROPERTIES:\n:ICON: a\n:ID: i\n:END:\n";
    let r = update_properties(&doc(t), 0, &[("ICON", Some("b")), ("COLOR", Some("red"))]).unwrap();
    let after = apply_splices(t, &r.splices);
    assert_eq!(after, "* H\n:PROPERTIES:\n:ICON:     b\n:ID: i\n:COLOR:    red\n:END:\n");
    let d = doc(&after);
    assert_eq!(d.property(Some(0), "ICON"), Some("b"));
    assert_eq!(d.property(Some(0), "COLOR"), Some("red"));
    // Set one, remove the other, in one call.
    let t = "* H\n:PROPERTIES:\n:ICON: a\n:COLOR: red\n:END:\n";
    let r = update_properties(&doc(t), 0, &[("ICON", Some("b")), ("COLOR", None)]).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "* H\n:PROPERTIES:\n:ICON:     b\n:END:\n");
    // Remove both: the drawer goes.
    let r = update_properties(&doc(t), 0, &[("ICON", None), ("COLOR", None)]).unwrap();
    assert_eq!(apply_splices(t, &r.splices), "* H\n");
    // Set then remove a key that was not there.
    let r = update_properties(&doc("* H\n"), 0, &[("ICON", Some("a")), ("ICON", None)]).unwrap();
    assert_eq!(apply_splices("* H\n", &r.splices), "* H\n");
}

#[test]
fn child_and_parent_drawers_apart() {
    let t = "* P\n:PROPERTIES:\n:ID: p\n:END:\n** C\n:PROPERTIES:\n:ID: c\n:END:\n";
    assert_eq!(
        set(t, 1, "ICON", "s"),
        "* P\n:PROPERTIES:\n:ID: p\n:END:\n** C\n:PROPERTIES:\n:ID: c\n:ICON:     s\n:END:\n"
    );
    assert_eq!(
        set(t, 0, "ICON", "s"),
        "* P\n:PROPERTIES:\n:ID: p\n:ICON:     s\n:END:\n** C\n:PROPERTIES:\n:ID: c\n:END:\n"
    );
    let t = "* P\n** C\n";
    assert_eq!(set(t, 1, "ICON", "s"), "* P\n** C\n:PROPERTIES:\n:ICON:     s\n:END:\n");
    assert_eq!(set(t, 0, "ICON", "s"), "* P\n:PROPERTIES:\n:ICON:     s\n:END:\n** C\n");
}

#[test]
fn reparse_sees_values() {
    let cases = [
        "* H\n",
        "* A\n* B\nbody\n",
        "* H\nSCHEDULED: <2026-11-22 Sun>\n:LOGBOOK:\n- x\n:END:\n",
        "* H\r\n:PROPERTIES:\r\n:ICON: old\r\n:END:\r\n",
        "\u{feff}* H",
    ];
    for t in cases {
        let n = doc(t).outline.headlines.len();
        for idx in 0..n {
            let after = set(t, idx, "ICON", "scroll");
            assert_eq!(doc(&after).property(Some(idx), "ICON"), Some("scroll"), "{t:?}");
            assert_eq!(doc(&after).outline.headlines.len(), n);
            let gone = del(&after, idx, "ICON");
            assert_eq!(doc(&gone).property(Some(idx), "ICON"), None, "{t:?}");
        }
    }
}
