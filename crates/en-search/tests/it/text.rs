use en_search::fold::fold_with_map;
use en_search::text::*;
use std::path::Path;

fn corpus(files: &[(&str, &str, &str)]) -> Corpus {
    let mut c = Corpus::new();
    for (rel, title, text) in files {
        c.set_file(Path::new(rel), title, text.to_string());
    }
    c
}

#[test]
fn words_in_any_order_same_paragraph() {
    let c = corpus(&[("a.org", "A", "* A\n\nThe rain fell hard on the old roof.\n")]);
    let h = query(&c, "roof rain", 10);
    assert_eq!(h.len(), 1);
    let h = &h[0];
    assert_eq!(h.rel, Path::new("a.org"));
    assert_eq!(h.tier, Tier::Sentence);
    assert_eq!(h.words, vec![9..13, 35..39]);
    assert_eq!(h.paragraph, 5..40);
    assert_eq!(h.heading, Some(0));
    assert_eq!(h.excerpt, "The rain fell hard on the old roof.");
    assert_eq!(h.excerpt_marks, vec![4..8, 30..34]);
}

#[test]
fn tiers_rank_heading_phrase_first() {
    let t = "* Old roof\nThe old roof leaks.\n\nOld paint and a roof.\n\nOld paint. A roof.\n";
    let c = corpus(&[("a.org", "A", t)]);
    let tiers: Vec<Tier> = query(&c, "old roof", 10).iter().map(|h| h.tier).collect();
    assert_eq!(
        tiers,
        vec![
            Tier::PhraseInHeading,
            Tier::Phrase,
            Tier::Sentence,
            Tier::Paragraph
        ]
    );
}

#[test]
fn prefix_and_folding() {
    let c = corpus(&[("a.org", "A", "Café über Straße\n")]);
    for q in ["cafe ube", "strasse", "CAFÉ"] {
        assert_eq!(query(&c, q, 10).len(), 1, "{q}");
    }
    assert!(query(&c, "cafes", 10).is_empty());
}

#[test]
fn org_lines_skipped() {
    let t = "#+title: Roof\n* H\n:PROPERTIES:\n:ID: roof\n:END:\nSCHEDULED: <2026-11-18 Wed>\n#+begin_src\nroof code\n#+end_src\n# roof comment\nbody\n";
    let c = corpus(&[("a.org", "A", t)]);
    let h = query(&c, "roof", 10);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].excerpt, "roof code");
    assert!(query(&c, "wed", 10).is_empty());
    let u = units(t);
    assert_eq!(u, vec![(16..17, true), (87..96, false), (122..126, false)]);
    assert_eq!(&t[16..17], "H");
    assert_eq!(&t[87..96], "roof code");
    assert_eq!(&t[122..126], "body");
}

#[test]
fn unterminated_drawer_is_text() {
    let c = corpus(&[("a.org", "A", "* H\n:NOTES:\nroof\n* I\n")]);
    assert_eq!(query(&c, "roof", 10).len(), 1);
}

#[test]
fn heading_unit_keeps_keyword_and_tags() {
    assert_eq!(units("** TODO Fix roof :home:\n"), vec![(3..23, true)]);
    let c = corpus(&[("a.org", "A", "** TODO Fix roof :home:\n")]);
    let h = query(&c, "todo fix", 10);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].tier, Tier::PhraseInHeading);
    assert_eq!(h[0].heading, Some(0));
}

#[test]
fn crlf_and_bom_offsets() {
    let c = corpus(&[("a.org", "A", "\u{feff}* A\r\nroof here\r\n")]);
    let h = query(&c, "roof", 10);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].words, vec![8..12]);
    assert_eq!(h[0].paragraph, 8..17);
}

#[test]
fn title_unit_when_no_heading() {
    let c = corpus(&[("n.org", "Roof notes", "plain text\n")]);
    let h = query(&c, "notes", 10);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].tier, Tier::PhraseInHeading);
    assert!(h[0].words.is_empty());
    assert_eq!(h[0].excerpt, "Roof notes");
    assert_eq!(h[0].excerpt_marks, vec![5..10]);
}

#[test]
fn replace_and_remove() {
    let a = Path::new("a.org");
    let b = Path::new("b.org");
    let mut c = Corpus::new();
    c.set_file(a, "A", "roof\n".into());
    assert_eq!(query(&c, "roof", 10).len(), 1);
    c.set_file(a, "A", "none\n".into());
    assert_eq!(query(&c, "roof", 10).len(), 0);
    c.set_file(b, "B", "roof\n".into());
    assert_eq!(query(&c, "roof", 10).len(), 1);
    assert!(c.remove_file(b)); // gate: allowed (in-memory Corpus::remove_file, no fs)
    assert_eq!(query(&c, "roof", 10).len(), 0);
    assert!(!c.remove_file(b)); // gate: allowed (in-memory Corpus::remove_file, no fs)
    assert_eq!(c.len(), 1);
    assert_eq!(c.text(a), Some("none\n"));
    assert_eq!(c.bytes(), 5);
}

#[test]
fn path_order_and_limit() {
    let c = corpus(&[("b.org", "B", "roof\n"), ("a.org", "A", "roof\n")]);
    let rels: Vec<_> = query(&c, "roof", 10).into_iter().map(|h| h.rel).collect();
    assert_eq!(rels, vec![Path::new("a.org"), Path::new("b.org")]);
    assert_eq!(query(&c, "roof", 1).len(), 1);
    for q in [
        "",
        "   ",
        "***",
        "ß",
        "\u{0}",
        "日本語",
        "😀 roof",
        "’",
        "a\u{301}",
    ] {
        let _ = query(&c, q, 10);
    }
}

#[test]
fn excerpt_cuts_on_words() {
    let mut words: Vec<String> = (0..40).map(|i| format!("w{i}")).collect();
    words.push("roof".into());
    words.extend((40..80).map(|i| format!("w{i}")));
    let c = corpus(&[("a.org", "A", &format!("{}\n", words.join(" ")))]);
    let h = query(&c, "roof", 10);
    assert_eq!(h.len(), 1);
    let e = &h[0].excerpt;
    assert!(e.starts_with('…') && e.ends_with('…'), "{e}");
    assert!(e.chars().count() <= WINDOW_CHARS + 2, "{e}");
    assert_eq!(h[0].excerpt_marks.len(), 1);
    assert_eq!(&e[h[0].excerpt_marks[0].clone()], "roof");
}

#[test]
fn fold_map() {
    assert_eq!(
        fold_with_map("Straße"),
        ("strasse".to_string(), vec![0, 1, 2, 3, 4, 4, 6, 7])
    );
}

#[test]
fn read_text_matches_open() {
    let d = tempfile::tempdir().unwrap();
    let bom = d.path().join("bom.org");
    let bad = d.path().join("bad.org");
    let bom_bytes = b"\xef\xbb\xbf* A\nroof\n".to_vec();
    let bad_bytes = b"* A\nr\xffoof\n".to_vec();
    std::fs::write(&bom, &bom_bytes).unwrap(); // gate: allowed
    std::fs::write(&bad, &bad_bytes).unwrap(); // gate: allowed
    for (p, bytes) in [(&bom, &bom_bytes), (&bad, &bad_bytes)] {
        assert_eq!(
            en_search::load::read_text(p).unwrap(),
            String::from_utf8_lossy(bytes)
        );
    }
    assert!(
        en_search::load::read_text(&bom)
            .unwrap()
            .starts_with('\u{feff}')
    );
}
