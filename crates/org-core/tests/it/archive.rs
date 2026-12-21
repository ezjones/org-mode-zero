use org_core::ops::archive::{ArchiveMeta, archive_rel_path, archive_subtree};
use org_core::{Defaults, Document, OpError, apply_splices};

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

fn sample_meta(olpath: &str, todo: &str) -> ArchiveMeta {
    ArchiveMeta {
        time: "2026-12-21 Mon 10:15".into(),
        file: "tasks.org".into(),
        olpath: olpath.into(),
        category: "tasks".into(),
        todo: todo.into(),
    }
}

#[test]
fn archive_rel_path_appends_suffix() {
    assert_eq!(archive_rel_path("notes.org"), "notes.org_archive");
    assert_eq!(archive_rel_path("projects/work.org"), "projects/work.org_archive");
}

#[test]
fn archive_top_level_into_new_file() {
    let src = doc("* Keep\n* Archive me\nbody line\n* After\n");
    let meta = sample_meta("", "");
    let plan = archive_subtree(&src, 1, None, &meta).unwrap();

    assert_eq!(
        apply_splices(&src.text, &plan.remove_from_source),
        "* Keep\n* After\n"
    );
    let expected = "\
* Archive me
:PROPERTIES:
:ARCHIVE_TIME: 2026-12-21 Mon 10:15
:ARCHIVE_FILE: tasks.org
:ARCHIVE_CATEGORY: tasks
:END:
body line
";
    assert_eq!(plan.archived_text, expected);
    assert_eq!(apply_splices("", &plan.append_to_target), expected);
    assert!(!plan.archived_text.contains(":ARCHIVE_OLPATH:"));
    assert!(!plan.archived_text.contains(":ARCHIVE_TODO:"));
}

#[test]
fn archive_nested_subtree_relevels_and_writes_olpath_and_todo() {
    let src = doc(
        "\
* Projects
** Alpha
*** DONE Ship v1 :work:
CLOSED: [2026-12-21 Mon 10:00]
Release notes.
**** Verify builds
***** Check Windows
* Inbox
",
    );
    let meta = sample_meta("Projects/Alpha", "DONE");
    let target = doc("* Older\n");
    let plan = archive_subtree(&src, 2, Some(&target), &meta).unwrap();

    assert_eq!(
        apply_splices(&src.text, &plan.remove_from_source),
        "* Projects\n** Alpha\n* Inbox\n"
    );
    let expected_sub = "\
* DONE Ship v1 :work:
CLOSED: [2026-12-21 Mon 10:00]
:PROPERTIES:
:ARCHIVE_TIME: 2026-12-21 Mon 10:15
:ARCHIVE_FILE: tasks.org
:ARCHIVE_OLPATH: Projects/Alpha
:ARCHIVE_CATEGORY: tasks
:ARCHIVE_TODO: DONE
:END:
Release notes.
** Verify builds
*** Check Windows
";
    assert_eq!(plan.archived_text, expected_sub);
    assert_eq!(
        apply_splices(&target.text, &plan.append_to_target),
        format!("* Older\n{expected_sub}")
    );
}

#[test]
fn archive_merges_into_existing_properties_drawer() {
    let src = doc(
        "\
* Parent
** TODO Task
:PROPERTIES:
:ID: abc-123
:CUSTOM_ID: sec-1
:END:
Details here.
",
    );
    let meta = sample_meta("Parent", "TODO");
    let plan = archive_subtree(&src, 1, None, &meta).unwrap();

    assert_eq!(apply_splices(&src.text, &plan.remove_from_source), "* Parent\n");
    assert_eq!(
        plan.archived_text,
        "\
* TODO Task
:PROPERTIES:
:ID: abc-123
:CUSTOM_ID: sec-1
:ARCHIVE_TIME: 2026-12-21 Mon 10:15
:ARCHIVE_FILE: tasks.org
:ARCHIVE_OLPATH: Parent
:ARCHIVE_CATEGORY: tasks
:ARCHIVE_TODO: TODO
:END:
Details here.
"
    );

    // Re-archiving updates existing ARCHIVE_TIME in place instead of duplicating it.
    let archived_doc = doc(&plan.archived_text);
    let meta2 = ArchiveMeta {
        time: "2026-12-22 Tue 11:00".into(),
        file: "tasks.org_archive".into(),
        olpath: String::new(),
        category: "tasks".into(),
        todo: "TODO".into(),
    };
    let plan2 = archive_subtree(&archived_doc, 0, None, &meta2).unwrap();
    let reparsed = doc(&plan2.archived_text);
    assert_eq!(reparsed.property(Some(0), "ID"), Some("abc-123"));
    assert_eq!(
        reparsed.property(Some(0), "ARCHIVE_TIME"),
        Some("2026-12-22 Tue 11:00")
    );
    assert_eq!(
        plan2.archived_text.matches(":ARCHIVE_TIME:").count(),
        1
    );
}

#[test]
fn archive_converts_line_endings_lf_and_crlf() {
    // LF source -> CRLF target
    let src_lf = doc("* A\n** Child\nbody\n*** Grand\n");
    let dst_crlf = doc("* Existing\r\n");
    let meta = sample_meta("A", "");
    let plan = archive_subtree(&src_lf, 1, Some(&dst_crlf), &meta).unwrap();
    let expected_crlf = "\
* Child\r\n\
:PROPERTIES:\r\n\
:ARCHIVE_TIME: 2026-12-21 Mon 10:15\r\n\
:ARCHIVE_FILE: tasks.org\r\n\
:ARCHIVE_OLPATH: A\r\n\
:ARCHIVE_CATEGORY: tasks\r\n\
:END:\r\n\
body\r\n\
** Grand\r\n";
    assert_eq!(plan.archived_text, expected_crlf);
    assert_eq!(
        apply_splices(&dst_crlf.text, &plan.append_to_target),
        format!("* Existing\r\n{expected_crlf}")
    );

    // CRLF source -> LF target
    let src_crlf = doc("* A\r\n** Child\r\nbody\r\n");
    let dst_lf = doc("* Existing\n");
    let plan2 = archive_subtree(&src_crlf, 1, Some(&dst_lf), &meta).unwrap();
    assert!(!plan2.archived_text.contains("\r\n"));
    assert_eq!(apply_splices(&src_crlf.text, &plan2.remove_from_source), "* A\r\n");

    // CRLF source -> None target preserves source CRLF, even for single-line EOF subtree.
    let src_single_crlf = doc("* A\r\n** Leaf");
    let plan3 = archive_subtree(&src_single_crlf, 1, None, &meta).unwrap();
    assert_eq!(
        plan3.archived_text,
        "* Leaf\r\n:PROPERTIES:\r\n:ARCHIVE_TIME: 2026-12-21 Mon 10:15\r\n:ARCHIVE_FILE: tasks.org\r\n:ARCHIVE_OLPATH: A\r\n:ARCHIVE_CATEGORY: tasks\r\n:END:\r\n"
    );
    assert_eq!(
        apply_splices(&src_single_crlf.text, &plan3.remove_from_source),
        "* A\r\n"
    );
}

#[test]
fn archive_preserves_bom_in_source_and_target() {
    let src = doc("\u{feff}* First\nbody\n* Second\n");
    let meta = sample_meta("", "");

    // Target with BOM only
    let bom_empty = doc("\u{feff}");
    let plan = archive_subtree(&src, 0, Some(&bom_empty), &meta).unwrap();
    assert_eq!(
        apply_splices(&src.text, &plan.remove_from_source),
        "\u{feff}* Second\n"
    );
    assert!(!plan.archived_text.starts_with('\u{feff}'));
    assert_eq!(
        apply_splices(&bom_empty.text, &plan.append_to_target),
        format!("\u{feff}{}", plan.archived_text)
    );

    // Target with BOM and content without trailing newline
    let bom_no_nl = doc("\u{feff}* Old");
    let plan2 = archive_subtree(&src, 0, Some(&bom_no_nl), &meta).unwrap();
    assert_eq!(
        apply_splices(&bom_no_nl.text, &plan2.append_to_target),
        format!("\u{feff}* Old\n{}", plan2.archived_text)
    );
}

#[test]
fn archive_into_empty_and_no_trailing_newline_targets() {
    let src = doc("* Task\nnotes");
    let meta = sample_meta("", "");

    let empty = doc("");
    let p_empty = archive_subtree(&src, 0, Some(&empty), &meta).unwrap();
    assert_eq!(
        apply_splices(&empty.text, &p_empty.append_to_target),
        p_empty.archived_text
    );
    assert!(p_empty.archived_text.ends_with("notes\n"));

    let no_nl = doc("* Previous");
    let p_no_nl = archive_subtree(&src, 0, Some(&no_nl), &meta).unwrap();
    assert_eq!(
        apply_splices(&no_nl.text, &p_no_nl.append_to_target),
        format!("* Previous\n{}", p_no_nl.archived_text)
    );
}

#[test]
fn archive_meta_from_heading_and_deep_nesting() {
    let src = doc(
        "\
#+PROPERTY: CATEGORY file-cat
* Root
**** Mid
******* DONE Deep
********* Deeper
",
    );
    let meta =
        ArchiveMeta::from_heading(&src, 2, "dir/notes.org", "2026-12-21 Mon 10:15").unwrap();
    assert_eq!(meta.file, "dir/notes.org");
    assert_eq!(meta.olpath, "Root/Mid");
    assert_eq!(meta.category, "file-cat");
    assert_eq!(meta.todo, "DONE");

    let plan = archive_subtree(&src, 2, None, &meta).unwrap();
    assert!(plan.archived_text.starts_with("* DONE Deep\n"));
    assert!(plan.archived_text.contains("\n*** Deeper\n"));

    // Falls back to file stem when no CATEGORY property is present.
    let plain = doc("* Top\n");
    let m2 = ArchiveMeta::from_heading(&plain, 0, "work/sprint.org", "2026-12-21 Mon 10:15")
        .unwrap();
    assert_eq!(m2.olpath, "");
    assert_eq!(m2.category, "sprint");
    assert_eq!(m2.todo, "");
}

#[test]
fn archive_error_cases() {
    let src = doc("* Only\n");
    let meta = sample_meta("", "");
    assert_eq!(
        archive_subtree(&src, 1, None, &meta),
        Err(OpError::NotOnHeading)
    );
    assert_eq!(
        ArchiveMeta::from_heading(&src, 5, "a.org", "2026-12-21 Mon 10:15"),
        Err(OpError::NotOnHeading)
    );

    let bad_meta = ArchiveMeta {
        time: "2026-12-21\nMon".into(),
        file: "a.org".into(),
        olpath: String::new(),
        category: "a".into(),
        todo: String::new(),
    };
    assert_eq!(
        archive_subtree(&src, 0, None, &bad_meta),
        Err(OpError::MultilineValue)
    );
}
