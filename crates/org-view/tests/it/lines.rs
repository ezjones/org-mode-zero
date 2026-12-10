use org_core::{Defaults, Document};
use org_view::{classify, BlockKind::Src, LineKind, LineKind::*, Lines};

fn doc(s: &str) -> Document {
    Document::parse(s.to_string(), &Defaults::default())
}

fn kinds(l: &Lines) -> Vec<LineKind> {
    l.lines.iter().map(|x| x.kind).collect()
}

const FULL: &str = "#+TITLE: t\n* TODO A :x:\nSCHEDULED: <2026-01-01>\n:PROPERTIES:\n:ID: 1\n:END:\n:LOGBOOK:\n- n\n:END:\n#+begin_src rust\nfn\n#+end_src\n| a |\n# c\n: fw\n\ntext\n";

#[test]
fn kinds_of_a_full_entry() {
    let d = doc(FULL);
    assert_eq!(
        kinds(&classify(&d)),
        vec![
            Keyword, Heading(0), Planning(0), PropertiesBegin(Some(0)), Property, DrawerEnd, DrawerBegin,
            DrawerBody, DrawerEnd, BlockBegin(Src), BlockBody(Src), BlockEnd(Src), Table, Comment, FixedWidth,
            Blank, Text
        ]
    );
}

#[test]
fn file_level_drawer() {
    let d = doc(":PROPERTIES:\n:ID: f\n:END:\n#+title: x\n");
    assert_eq!(kinds(&classify(&d))[0], PropertiesBegin(None));
}

#[test]
fn crlf_and_bom() {
    for (name, text) in org_fixtures::edge_cases() {
        if name != "crlf" && name != "bom" {
            continue;
        }
        let d = doc(&text);
        let l = classify(&d);
        for li in &l.lines {
            let s = &d.text[li.start..li.end];
            assert!(!s.contains('\r') && !s.contains('\n'), "{name}: {s:?}");
        }
        if name == "bom" {
            assert_eq!(l.lines[0].start, 3);
        }
    }
}

#[test]
fn unclosed_block_is_text() {
    let d = doc("* A\n#+begin_quote\nx\n* B\n");
    let k = kinds(&classify(&d));
    assert_eq!(k[1], Text);
    assert_eq!(k[2], Text);
    assert_eq!(k[3], Heading(1));
}

#[test]
fn unclosed_drawer_is_text() {
    let d = doc("* A\n:LOGBOOK:\nx\n");
    assert_eq!(kinds(&classify(&d))[1], Text);
}

#[test]
fn body_start_skips_planning_and_drawer() {
    let d = doc(FULL);
    let l = classify(&d);
    assert_eq!(l.body_start(&d, 0), FULL.find(":LOGBOOK:").unwrap());
}

#[test]
fn owner_is_innermost_section() {
    let d = doc("p\n* A\n** B\nb\n");
    let l = classify(&d);
    assert_eq!(l.lines[0].owner, None);
    assert_eq!(l.lines[3].owner, Some(1));
    assert_eq!(l.line_at(d.text.find('b').unwrap()), 3);
}

#[test]
fn every_fixture_classifies() {
    for (name, text) in org_fixtures::edge_cases() {
        let d = doc(&text);
        let l = classify(&d);
        for w in l.lines.windows(2) {
            assert_eq!(w[0].next, w[1].start, "{name}");
        }
    }
}
