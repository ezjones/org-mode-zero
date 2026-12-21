use crate::common::*;
use org_core::*;

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

fn apply_and_check_edit(t: &str, f: impl Fn(&Document) -> Result<OpResult, OpError>) -> String {
    let mut d = doc(t);
    let r = f(&d).expect("op failed");
    let spliced = apply_splices(t, &r.splices);
    d.edit(&r.splices, &Defaults::default());
    assert_eq!(d.text, spliced);
    assert_eq!(d, doc(&spliced), "incremental Document::edit diverged from full Document::parse");
    spliced
}

#[test]
fn add_property_without_drawer_and_with_planning_variants() {
    assert_eq!(
        apply_and_check_edit("* Task\nbody\n", |d| set_property(d, 0, "CUSTOM_ID", "sec-1")),
        "* Task\n:PROPERTIES:\n:CUSTOM_ID: sec-1\n:END:\nbody\n"
    );
    assert_eq!(
        apply_and_check_edit("* Task\nDEADLINE: <2026-12-25 Fri>\nbody\n", |d| set_property(d, 0, "Effort", "1:30")),
        "* Task\nDEADLINE: <2026-12-25 Fri>\n:PROPERTIES:\n:Effort:   1:30\n:END:\nbody\n"
    );
    assert_eq!(
        apply_and_check_edit("* DONE Task\nCLOSED: [2026-12-21 Mon 10:00]\nbody\n", |d| set_property(d, 0, "ID", "abc")),
        "* DONE Task\nCLOSED: [2026-12-21 Mon 10:00]\n:PROPERTIES:\n:ID:       abc\n:END:\nbody\n"
    );
    assert_eq!(
        apply_and_check_edit(
            "* TODO Task\nSCHEDULED: <2026-12-21 Mon> DEADLINE: <2026-12-25 Fri>\n* Next\n",
            |d| set_property(d, 0, "URL", "https://example.com")
        ),
        "* TODO Task\nSCHEDULED: <2026-12-21 Mon> DEADLINE: <2026-12-25 Fri>\n:PROPERTIES:\n:URL:      https://example.com\n:END:\n* Next\n"
    );
}

#[test]
fn add_property_into_existing_empty_and_indented_drawers() {
    assert_eq!(
        apply_and_check_edit("* H\n:PROPERTIES:\n:ID:       existing\n:END:\nbody\n", |d| {
            set_property(d, 0, "CUSTOM_ID", "intro")
        }),
        "* H\n:PROPERTIES:\n:ID:       existing\n:CUSTOM_ID: intro\n:END:\nbody\n"
    );
    assert_eq!(
        apply_and_check_edit("* H\n:PROPERTIES:\n:END:\nbody\n", |d| set_property(d, 0, "ID", "x")),
        "* H\n:PROPERTIES:\n:ID:       x\n:END:\nbody\n"
    );
    assert_eq!(
        apply_and_check_edit("* H\n  :PROPERTIES:\n  :A: 1\n  :END:\nbody\n", |d| set_property(d, 0, "B", "2")),
        "* H\n  :PROPERTIES:\n  :A: 1\n:B:        2\n  :END:\nbody\n"
    );
    // Empty and whitespace-only values emit `:KEY:` with no trailing space.
    assert_eq!(
        apply_and_check_edit("* H\n", |d| set_property(d, 0, "EMPTY", "")),
        "* H\n:PROPERTIES:\n:EMPTY:\n:END:\n"
    );
    assert_eq!(
        apply_and_check_edit("* H\n", |d| set_property(d, 0, "EMPTY", "  \t ")),
        "* H\n:PROPERTIES:\n:EMPTY:\n:END:\n"
    );
}

#[test]
fn update_property_case_insensitive_and_preserves_untouched_lines() {
    let before = "* H\n:PROPERTIES:\n:ID: keep-me\n:custom_id: old-id\n:URL: https://a.test\n:END:\nbody\n";
    let after = apply_and_check_edit(before, |d| set_property(d, 0, "CUSTOM_ID", "new-id"));
    assert_eq!(
        after,
        "* H\n:PROPERTIES:\n:ID: keep-me\n:CUSTOM_ID: new-id\n:URL: https://a.test\n:END:\nbody\n"
    );
    // Reverse casing update also matches case-insensitively.
    let after2 = apply_and_check_edit(&after, |d| set_property(d, 0, "custom_id", "final-id"));
    assert_eq!(
        after2,
        "* H\n:PROPERTIES:\n:ID: keep-me\n:custom_id: final-id\n:URL: https://a.test\n:END:\nbody\n"
    );
    // Updating a colon-containing value replaces only that line.
    let after_url = apply_and_check_edit(before, |d| set_property(d, 0, "url", "https://b.test:8080/p"));
    assert_eq!(
        after_url,
        "* H\n:PROPERTIES:\n:ID: keep-me\n:custom_id: old-id\n:url:      https://b.test:8080/p\n:END:\nbody\n"
    );
    // Matching value (even with different key casing or extra ASCII blanks) emits zero splices.
    assert!(set_property(&doc(before), 0, "URL", "https://a.test").unwrap().splices.is_empty());
    assert!(set_property(&doc(before), 0, "CUSTOM_ID", "  old-id\t").unwrap().splices.is_empty());
}

#[test]
fn delete_property_keeps_others_or_removes_drawer_when_last() {
    let t = "* H\n:PROPERTIES:\n:ID: a\n:CUSTOM_ID: sec-1\n:Effort: 0:30\n:END:\nbody\n";
    // Case-insensitive removal leaves sibling lines untouched.
    let after = apply_and_check_edit(t, |d| remove_property(d, 0, "custom_id"));
    assert_eq!(after, "* H\n:PROPERTIES:\n:ID: a\n:Effort: 0:30\n:END:\nbody\n");
    let after2 = apply_and_check_edit(&after, |d| remove_property(d, 0, "ID"));
    assert_eq!(after2, "* H\n:PROPERTIES:\n:Effort: 0:30\n:END:\nbody\n");
    // Removing the last remaining property deletes the empty drawer.
    let after3 = apply_and_check_edit(&after2, |d| remove_property(d, 0, "effort"));
    assert_eq!(after3, "* H\nbody\n");

    // Removing a property with KEY+ continuations deletes all related lines and the drawer if last.
    let plus = "* H\n:PROPERTIES:\n:VAR: a\n:VAR+: b\n:var+: c\n:END:\nbody\n";
    assert_eq!(apply_and_check_edit(plus, |d| remove_property(d, 0, "var")), "* H\nbody\n");
    assert_eq!(apply_and_check_edit(plus, |d| remove_property(d, 0, "VAR+")), "* H\nbody\n");

    // Replacing the sole property in a single update_properties call keeps the drawer.
    let sole = "* H\n:PROPERTIES:\n:A: 1\n:END:\nbody\n";
    assert_eq!(
        apply_and_check_edit(sole, |d| update_properties(d, 0, &[("A", None), ("B", Some("2"))])),
        "* H\n:PROPERTIES:\n:B:        2\n:END:\nbody\n"
    );

    // Missing property errors on remove_property but is a no-op on update_properties.
    assert_eq!(err("* H\n:PROPERTIES:\n:END:\n", |d| remove_property(d, 0, "ID")), OpError::NoSuchProperty);
    assert!(update_properties(&doc("* H\n:PROPERTIES:\n:END:\n"), 0, &[("ID", None)]).unwrap().splices.is_empty());
}

#[test]
fn validation_helpers_and_error_consistency() {
    let valid_keys = ["ID", "CUSTOM_ID", "Effort", "my-prop", "a_1", "A+B", "VAR+", "x"];
    for k in valid_keys {
        assert!(is_valid_property_name(k), "expected valid key: {k:?}");
        assert!(set_property(&doc("* H\n"), 0, k, "v").is_ok(), "set_property rejected {k:?}");
    }

    let invalid_keys = ["", "+", "A B", " A", "A ", "A\tB", "A\nB", "A\rB", "\u{00A0}A", ":", "A:B", ":A:"];
    for k in invalid_keys {
        assert!(!is_valid_property_name(k), "expected invalid key: {k:?}");
        assert_eq!(err("* H\n", |d| set_property(d, 0, k, "v")), OpError::BadPropertyKey, "{k:?}");
        assert_eq!(err("* H\n", |d| remove_property(d, 0, k)), OpError::BadPropertyKey, "{k:?}");
    }

    let valid_values = ["", "simple", "with spaces", "https://example.com:8443/a:b", "  trimmed\t", "utf-8 日本語"];
    for v in valid_values {
        assert!(is_valid_property_value(v), "expected valid value: {v:?}");
        assert!(set_property(&doc("* H\n"), 0, "K", v).is_ok(), "set_property rejected {v:?}");
    }

    let invalid_values = ["\n", "\r", "line1\nline2", "line1\rline2", "line1\r\nline2"];
    for v in invalid_values {
        assert!(!is_valid_property_value(v), "expected invalid value: {v:?}");
        assert_eq!(err("* H\n", |d| set_property(d, 0, "K", v)), OpError::MultilineValue, "{v:?}");
    }

    // Batch update_properties validates all entries atomically before producing splices.
    assert_eq!(
        err("* H\n", |d| update_properties(d, 0, &[("GOOD", Some("1")), ("BAD KEY", Some("2"))])),
        OpError::BadPropertyKey
    );
    assert_eq!(
        err("* H\n", |d| update_properties(d, 0, &[("GOOD", Some("1")), ("OTHER", Some("a\nb"))])),
        OpError::MultilineValue
    );
    assert_eq!(err("* H\n", |d| update_properties(d, 99, &[])), OpError::NotOnHeading);
    assert_eq!(err("preamble only\n", |d| set_property(d, 0, "K", "v")), OpError::NotOnHeading);
}

#[test]
fn heading_properties_lists_local_effective_entries() {
    let t = "\
:PROPERTIES:
:FILE_KEY: file-val
:END:
#+PROPERTY: Effort 1:00
* No Drawer
* Empty Drawer
:PROPERTIES:
:END:
* Rich
:PROPERTIES:
:CUSTOM_ID: sec-1
:VAR: a
:VAR+: b
:var+: c
:EMPTY:
:URL: https://example.com
:custom_id: dup-ignored
:ONLY_PLUS+: tail
:END:
";
    let d = doc(t);
    assert_eq!(d.property(None, "FILE_KEY"), Some("file-val"));
    assert_eq!(d.settings.properties, vec![("Effort".to_string(), "1:00".to_string())]);
    assert!(heading_properties(&d, 0).is_empty());
    assert!(heading_properties(&d, 1).is_empty());
    assert!(heading_properties(&d, 99).is_empty());
    assert_eq!(
        heading_properties(&d, 2),
        vec![
            ("CUSTOM_ID".to_string(), "sec-1".to_string()),
            ("VAR".to_string(), "a b c".to_string()),
            ("EMPTY".to_string(), "".to_string()),
            ("URL".to_string(), "https://example.com".to_string()),
            ("ONLY_PLUS+".to_string(), "tail".to_string()),
        ]
    );
}

#[test]
fn document_property_keys_collects_dedups_and_sorts() {
    assert!(document_property_keys(&doc("")).is_empty());
    assert!(document_property_keys(&doc("* Plain heading\nbody\n")).is_empty());

    let t = "\
:PROPERTIES:
:FileKey: top
:END:
#+PROPERTY: Effort 1:00
#+PROPERTY: CATEGORY notes
* One
:PROPERTIES:
:CUSTOM_ID: a
:VAR: x
:VAR+: y
:effort: 2:00
:END:
** Two
:PROPERTIES:
:custom_id: b
:ONLY+: z
:Alpha: 1
:END:
";
    let d = doc(t);
    // File-level #+PROPERTY: keys are seen first, then file drawer, then headlines;
    // case-insensitive dedup keeps first-seen casing, trailing `+` is stripped, sorted case-insensitively.
    assert_eq!(
        document_property_keys(&d),
        vec![
            "Alpha".to_string(),
            "CATEGORY".to_string(),
            "CUSTOM_ID".to_string(),
            "Effort".to_string(),
            "FileKey".to_string(),
            "ONLY".to_string(),
            "VAR".to_string(),
        ]
    );
}

#[test]
fn crlf_bom_and_eof_without_trailing_newline() {
    // CRLF across create (with planning), append, update, delete one, delete last: never introduces bare LF.
    let s0 = "* H\r\nSCHEDULED: <2026-12-21 Mon>\r\nbody\r\n";
    let s1 = apply_and_check_edit(s0, |d| set_property(d, 0, "A", "1"));
    assert_eq!(s1, "* H\r\nSCHEDULED: <2026-12-21 Mon>\r\n:PROPERTIES:\r\n:A:        1\r\n:END:\r\nbody\r\n");
    let s2 = apply_and_check_edit(&s1, |d| set_property(d, 0, "B", "2"));
    assert_eq!(
        s2,
        "* H\r\nSCHEDULED: <2026-12-21 Mon>\r\n:PROPERTIES:\r\n:A:        1\r\n:B:        2\r\n:END:\r\nbody\r\n"
    );
    let s3 = apply_and_check_edit(&s2, |d| set_property(d, 0, "a", "10"));
    assert_eq!(
        s3,
        "* H\r\nSCHEDULED: <2026-12-21 Mon>\r\n:PROPERTIES:\r\n:a:        10\r\n:B:        2\r\n:END:\r\nbody\r\n"
    );
    let s4 = apply_and_check_edit(&s3, |d| remove_property(d, 0, "A"));
    assert_eq!(s4, "* H\r\nSCHEDULED: <2026-12-21 Mon>\r\n:PROPERTIES:\r\n:B:        2\r\n:END:\r\nbody\r\n");
    let s5 = apply_and_check_edit(&s4, |d| remove_property(d, 0, "B"));
    assert_eq!(s5, s0);
    for s in [&s1, &s2, &s3, &s4, &s5] {
        assert!(!s.replace("\r\n", "").contains('\n'), "bare LF found in {s:?}");
    }

    // UTF-8 BOM preserved at byte 0 and caret never precedes BOM.
    let bom_src = "\u{FEFF}* H\r\nSCHEDULED: <2026-12-21 Mon>";
    let (bom_after, caret) = run_caret(bom_src, |d| set_property(d, 0, "ID", "bom-1"));
    assert!(bom_after.starts_with('\u{FEFF}'));
    assert_eq!(caret, 3);
    assert_eq!(
        bom_after,
        "\u{FEFF}* H\r\nSCHEDULED: <2026-12-21 Mon>\r\n:PROPERTIES:\r\n:ID:       bom-1\r\n:END:\r\n"
    );
    let bom_doc = doc(&bom_after);
    assert!(bom_doc.outline.bom);
    assert!(bom_doc.outline.crlf);
    assert_eq!(bom_doc.id(Some(0)), Some("bom-1"));

    // Existing drawer at EOF without trailing newline: append, update, delete one, delete last.
    let eof_drawer = "* H\n:PROPERTIES:\n:A: 1\n:END:";
    let eof_added = apply_and_check_edit(eof_drawer, |d| set_property(d, 0, "B", "2"));
    assert_eq!(eof_added, "* H\n:PROPERTIES:\n:A: 1\n:B:        2\n:END:");
    let eof_updated = apply_and_check_edit(&eof_added, |d| set_property(d, 0, "A", "9"));
    assert_eq!(eof_updated, "* H\n:PROPERTIES:\n:A:        9\n:B:        2\n:END:");
    let eof_one = apply_and_check_edit(&eof_updated, |d| remove_property(d, 0, "B"));
    assert_eq!(eof_one, "* H\n:PROPERTIES:\n:A:        9\n:END:");
    let eof_gone = apply_and_check_edit(&eof_one, |d| remove_property(d, 0, "A"));
    assert_eq!(eof_gone, "* H\n");
}

#[test]
fn deep_headings_and_idempotency() {
    let stars = "*".repeat(40);
    let src = format!("* Root\n{stars} Deep\nbody\n");
    let added = apply_and_check_edit(&src, |d| set_property(d, 1, "DEEP", "ok"));
    assert_eq!(added, format!("* Root\n{stars} Deep\n:PROPERTIES:\n:DEEP:     ok\n:END:\nbody\n"));
    let d_added = doc(&added);
    assert_eq!(d_added.outline.headlines[1].level, 40);
    assert_eq!(heading_properties(&d_added, 1), vec![("DEEP".to_string(), "ok".to_string())]);

    // Idempotent second set (exact case, different case, surrounding ASCII spaces).
    assert!(set_property(&d_added, 1, "DEEP", "ok").unwrap().splices.is_empty());
    assert!(set_property(&d_added, 1, "deep", "ok").unwrap().splices.is_empty());
    assert!(set_property(&d_added, 1, "DEEP", "  ok\t").unwrap().splices.is_empty());

    // Round-trip set + remove restores original bytes verbatim.
    let restored = apply_and_check_edit(&added, |d| remove_property(d, 1, "deep"));
    assert_eq!(restored, src);
}
