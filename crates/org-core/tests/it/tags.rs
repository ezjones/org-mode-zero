use crate::common::{err, run};
use org_core::*;

fn doc(t: &str) -> Document {
    Document::parse(t.to_string(), &Defaults::default())
}

fn set(t: &str, idx: usize, tags: &[&str]) -> String {
    run(t, |d| set_tags(d, idx, tags))
}

fn toggle(t: &str, idx: usize, tag: &str) -> String {
    run(t, |d| toggle_tag(d, idx, tag))
}

#[test]
fn valid_tag_rules() {
    for ok in ["work", "URGENT", "tag_1", "@home", "#proj", "50%", "a1_@#%", "é", "日本語"] {
        assert!(is_valid_tag(ok), "expected valid: {ok:?}");
    }
    for bad in ["", " ", "a b", "a\tb", "a:b", ":a:", "a-b", "a/b", "a.b", "a!b", "a\nb", "a\rb"] {
        assert!(!is_valid_tag(bad), "expected invalid: {bad:?}");
    }
}

#[test]
fn parse_tags_input_formats_and_validation() {
    for blank in ["", "   ", "\t  ", ":", "::"] {
        assert!(parse_tags_input(blank).unwrap().is_empty(), "{blank:?}");
    }
    assert_eq!(parse_tags_input(":work:urgent:").unwrap(), ["work", "urgent"]);
    assert_eq!(parse_tags_input("work:urgent").unwrap(), ["work", "urgent"]);
    assert_eq!(parse_tags_input("work urgent").unwrap(), ["work", "urgent"]);
    assert_eq!(parse_tags_input("work, urgent").unwrap(), ["work", "urgent"]);
    assert_eq!(parse_tags_input("  :work:urgent:, home work :@desk: #1 50%  ").unwrap(), [
        "work", "urgent", "home", "@desk", "#1", "50%"
    ]);
    assert_eq!(parse_tags_input("Work work").unwrap(), ["Work", "work"]);
    assert_eq!(parse_tags_input(":é:日本語:").unwrap(), ["é", "日本語"]);

    for bad in ["bad-tag", ":bad/tag:", "good, bad!tag", "work\nurgent", "work\rurgent", "\n"] {
        assert_eq!(parse_tags_input(bad), Err(OpError::InvalidTarget), "{bad:?}");
    }
}

#[test]
fn set_tags_on_plain_todo_priority_and_existing() {
    assert_eq!(set("* Task\n", 0, &["work"]), "* Task :work:\n");
    assert_eq!(set("* Task\n", 0, &["work", "urgent"]), "* Task :work:urgent:\n");
    assert_eq!(
        set("** TODO [#A] Ship release\n", 0, &["work", "p0"]),
        "** TODO [#A] Ship release :work:p0:\n"
    );
    assert_eq!(set("* COMMENT Draft\n", 0, &["wip"]), "* COMMENT Draft :wip:\n");
    assert_eq!(set("* Task :old:\n", 0, &["new1", "new2"]), "* Task :new1:new2:\n");
    // Existing alignment spacing before tags is preserved when replacing tags.
    assert_eq!(set("* Task     :old:\n", 0, &["new"]), "* Task     :new:\n");
    // Deduplication preserves order.
    assert_eq!(set("* Task\n", 0, &["b", "a", "b", "c", "a"]), "* Task :b:a:c:\n");
    // Pre-existing duplicates in source are normalized when setting the deduplicated list.
    assert_eq!(set("* Task :a:a:\n", 0, &["a"]), "* Task :a:\n");
}

#[test]
fn set_tags_empty_title_and_keyword_only() {
    let added = set("* \n", 0, &["work"]);
    assert_eq!(added, "* :work:\n");
    let d = doc(&added);
    assert_eq!(d.outline.headlines.len(), 1);
    assert_eq!(&d.text[d.outline.headlines[0].title.clone()], "");
    assert_eq!(d.outline.headlines[0].tag_list(&d.text), ["work"]);

    let cleared = set(&added, 0, &[]);
    assert_eq!(cleared, "* \n");
    let d2 = doc(&cleared);
    assert_eq!(d2.outline.headlines.len(), 1);
    assert!(d2.outline.headlines[0].tags.is_none());

    assert_eq!(set("*    \n", 0, &["work"]), "* :work:\n");
    assert_eq!(set("*    :work:\n", 0, &[]), "* \n");
    assert_eq!(set("* TODO\n", 0, &["work"]), "* TODO :work:\n");
    assert_eq!(set("* TODO :work:\n", 0, &[]), "* TODO\n");
    assert_eq!(set("* TODO \n", 0, &["work"]), "* TODO :work:\n");
    assert_eq!(set("* TODO [#A]\n", 0, &["work"]), "* TODO [#A] :work:\n");
    assert_eq!(set("* TODO [#A] :work:\n", 0, &[]), "* TODO [#A]\n");
}

#[test]
fn set_tags_deep_crlf_bom_and_eof() {
    // Deep heading (level 12)
    let deep_in = "************ Deep\n";
    let deep_out = set(deep_in, 0, &["deep", "l12"]);
    assert_eq!(deep_out, "************ Deep :deep:l12:\n");
    let d = doc(&deep_out);
    assert_eq!(d.outline.headlines[0].level, 12);
    assert_eq!(d.outline.headlines[0].tag_list(&d.text), ["deep", "l12"]);

    // CRLF file
    let crlf = "* First\r\n** Second :old:\r\nbody\r\n";
    assert_eq!(set(crlf, 0, &["a"]), "* First :a:\r\n** Second :old:\r\nbody\r\n");
    assert_eq!(set(crlf, 1, &[]), "* First\r\n** Second\r\nbody\r\n");

    // UTF-8 BOM file
    let bom = "\u{feff}* First\nbody\n";
    let res = set_tags(&doc(bom), 0, &["bom"]).unwrap();
    assert_eq!(res.caret, 3);
    assert!(res.splices.iter().all(|s| s.from >= 3));
    assert_eq!(apply_splices(bom, &res.splices), "\u{feff}* First :bom:\nbody\n");

    // UTF-8 BOM + CRLF
    let bom_crlf = "\u{feff}* First\r\nbody\r\n";
    assert_eq!(set(bom_crlf, 0, &["a"]), "\u{feff}* First :a:\r\nbody\r\n");

    // EOF without trailing newline
    assert_eq!(set("* Last", 0, &["eof"]), "* Last :eof:");
    assert_eq!(set("* Last :eof:", 0, &[]), "* Last");
}

#[test]
fn clear_tags_strips_preceding_and_trailing_whitespace() {
    assert_eq!(set("* Task :a:b:\n", 0, &[]), "* Task\n");
    assert_eq!(set("* Task     :a:\n", 0, &[]), "* Task\n");
    assert_eq!(set("* Task\t:a:\n", 0, &[]), "* Task\n");
    assert_eq!(set("* Task :a:   \n", 0, &[]), "* Task\n");
    // Clearing a heading that already has no tags is a no-op (even with trailing spaces).
    let d = doc("* Task   \n");
    assert!(set_tags(&d, 0, &[]).unwrap().splices.is_empty());
}

#[test]
fn toggle_tag_and_idempotency() {
    let t0 = "* Task\n";
    let t1 = toggle(t0, 0, "work");
    assert_eq!(t1, "* Task :work:\n");
    let t2 = toggle(&t1, 0, "urgent");
    assert_eq!(t2, "* Task :work:urgent:\n");
    let t3 = toggle(&t2, 0, "work");
    assert_eq!(t3, "* Task :urgent:\n");
    let t4 = toggle(&t3, 0, "urgent");
    assert_eq!(t4, "* Task\n");

    // Removing a duplicated tag removes all occurrences of it.
    assert_eq!(toggle("* Task :a:b:a:\n", 0, "a"), "* Task :b:\n");

    // Idempotency: setting the exact same tag list returns empty splices.
    assert!(set_tags(&doc("* Task\n"), 0, &[]).unwrap().splices.is_empty());
    assert!(set_tags(&doc("* Task :a:b:\n"), 0, &["a", "b"]).unwrap().splices.is_empty());
    assert!(set_tags(&doc("* Task     :a:b:\n"), 0, &["a", "b"]).unwrap().splices.is_empty());
    assert!(set_tags(&doc("* Task :a:b:\n"), 0, &["a", "b", "a"]).unwrap().splices.is_empty());
}

#[test]
fn invalid_tags_and_missing_heading_refused() {
    for bad in ["", "bad-tag", "a b", ":work:", "a\nb", "a/b", "a!b"] {
        assert_eq!(err("* Task\n", |d| set_tags(d, 0, &[bad])), OpError::InvalidTarget, "{bad:?}");
        assert_eq!(err("* Task\n", |d| toggle_tag(d, 0, bad)), OpError::InvalidTarget, "{bad:?}");
    }
    assert_eq!(err("* Task\n", |d| set_tags(d, 0, &["ok", "bad!"])), OpError::InvalidTarget);
    assert_eq!(err("* Task\n", |d| set_tags(d, 5, &["work"])), OpError::NotOnHeading);
    assert_eq!(err("* Task\n", |d| toggle_tag(d, 5, "work")), OpError::NotOnHeading);
    assert_eq!(err("preamble only\n", |d| set_tags(d, 0, &["work"])), OpError::NotOnHeading);
}

#[test]
fn byte_isolation_and_reparse_invariants() {
    let cases = [
        "* Plain\nBody line\n** Child :old:\n",
        "\u{feff}#+TITLE: Doc\r\n* TODO [#A] First :a:b:\r\nSCHEDULED: <2026-12-21 Mon>\r\n:PROPERTIES:\r\n:ID: 1\r\n:END:\r\n************ Deep 日本語\r\n* ",
        "* Empty body\n* Trailing   \n* Aligned     :x:y:  \n* EOF",
        "* :solo:\n** TODO\n*** [#B] COMMENT Title :é:\n",
    ];
    let tag_sets: [&[&str]; 5] = [
        &[],
        &["work"],
        &["work", "urgent"],
        &["é", "日本語", "tag_1@#%"],
        &["dup", "keep", "dup"],
    ];

    for text in cases {
        let base = doc(text);
        let n = base.outline.headlines.len();
        for idx in 0..n {
            let h = &base.outline.headlines[idx];
            let (ls, le) = (h.line_start, h.line_end);

            for &tags in &tag_sets {
                let res = set_tags(&base, idx, tags).unwrap();
                for s in &res.splices {
                    assert!(s.from >= ls && s.from <= s.to && s.to <= le, "{text:?} idx={idx} {s:?}");
                    assert!(text.is_char_boundary(s.from) && text.is_char_boundary(s.to));
                }
                assert_eq!(res.caret, ls);

                let out = apply_splices(text, &res.splices);
                // Every byte outside the target heading line (excluding its newline) is untouched.
                assert!(out.starts_with(&text[..ls]), "{text:?} -> {out:?}");
                assert!(out.ends_with(&text[le..]), "{text:?} -> {out:?}");
                assert!(out.is_char_boundary(res.caret));

                let reparsed = doc(&out);
                assert_eq!(reparsed.outline.headlines.len(), n);

                let mut expected: Vec<&str> = Vec::new();
                for &t in tags {
                    if !expected.contains(&t) {
                        expected.push(t);
                    }
                }
                assert_eq!(reparsed.outline.headlines[idx].tag_list(&out), expected);

                // Every other heading keeps its exact original tags.
                for other in 0..n {
                    if other != idx {
                        assert_eq!(
                            reparsed.outline.headlines[other].tag_list(&out),
                            base.outline.headlines[other].tag_list(text)
                        );
                    }
                }

                // Incremental Document::edit matches full Document::parse.
                let mut edited = base.clone();
                edited.edit(&res.splices, &Defaults::default());
                assert_eq!(edited, reparsed);

                // Idempotent on second application.
                assert!(set_tags(&reparsed, idx, &expected).unwrap().splices.is_empty());
            }

            // Also verify toggle_tag byte isolation.
            for tag in ["work", "a", "é", "solo"] {
                let res = toggle_tag(&base, idx, tag).unwrap();
                for s in &res.splices {
                    assert!(s.from >= ls && s.from <= s.to && s.to <= le, "{text:?} idx={idx} {s:?}");
                    assert!(text.is_char_boundary(s.from) && text.is_char_boundary(s.to));
                }
                let out = apply_splices(text, &res.splices);
                assert!(out.starts_with(&text[..ls]) && out.ends_with(&text[le..]));
                let reparsed = doc(&out);
                assert_eq!(reparsed.outline.headlines.len(), n);
                let had = base.outline.headlines[idx].tag_list(text).contains(&tag);
                assert_eq!(reparsed.outline.headlines[idx].tag_list(&out).contains(&tag), !had);
            }
        }
    }
}
