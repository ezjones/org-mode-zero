use org_core::*;

#[test] fn planning_then_drawer() {
    let t = "* TODO A\nSCHEDULED: <2026-11-17 Tue> DEADLINE: <2026-11-20 Fri>\n:PROPERTIES:\n:ID:       abc-123\n:CUSTOM_ID: a\n:END:\nbody\n";
    let d = Document::parse(t.into(), &Defaults::default()); let h = &d.outline.headlines[0];
    assert!(t[h.planning.clone().unwrap()].starts_with("SCHEDULED:"));
    let pd = h.properties.as_ref().unwrap();
    assert_eq!(&t[pd.range.clone()], ":PROPERTIES:\n:ID:       abc-123\n:CUSTOM_ID: a\n:END:\n");
    assert_eq!(d.id(Some(0)), Some("abc-123")); assert_eq!(d.property(Some(0), "custom_id"), Some("a"));
}
#[test] fn drawer_not_directly_after_headline_is_not_properties() {
    let d = Document::parse("* A\ntext\n:PROPERTIES:\n:ID: x\n:END:\n".into(), &Defaults::default());
    assert!(d.outline.headlines[0].properties.is_none());
}
#[test] fn file_level_drawer_is_an_org_roam_file_node() {
    let d = Document::parse("# comment\n:PROPERTIES:\n:ID: file-1\n:END:\n#+title: Note\n* H\n".into(), &Defaults::default());
    assert_eq!(d.id(None), Some("file-1"));
}
#[test] fn plus_keys_and_empty_values() {
    let d = Document::parse("* A\n:PROPERTIES:\n:VAR: a\n:VAR+: b\n:EMPTY:\n:END:\n".into(), &Defaults::default());
    assert_eq!(d.property(Some(0), "VAR"), Some("a b")); assert_eq!(d.property(Some(0), "EMPTY"), Some(""));
}
#[test] fn planning_with_trailing_text_still_counts() {
    let d = Document::parse("* A\nSCHEDULED: <2026-11-17 Tue> some note\n:PROPERTIES:\n:ID: x\n:END:\n".into(), &Defaults::default());
    assert!(d.outline.headlines[0].planning.is_some()); assert_eq!(d.id(Some(0)), Some("x"));
}
#[test] fn drawer_with_a_non_property_line_is_rejected_and_markers_ignore_case() {
    let d = Document::parse("* A\n:PROPERTIES:\nnot a property\n:END:\n".into(), &Defaults::default());
    assert!(d.outline.headlines[0].properties.is_none());
    let d2 = Document::parse("* A\n:properties:\n:ID: y\n:end:\n".into(), &Defaults::default());
    assert_eq!(d2.id(Some(0)), Some("y"));
}
#[test] fn keyword_before_file_drawer_means_none() {
    let d = Document::parse("#+title: T\n:PROPERTIES:\n:ID: f\n:END:\n".into(), &Defaults::default());
    assert_eq!(d.id(None), None);
}
#[test] fn unterminated_drawer_is_ignored() {
    let d = Document::parse("* A\n:PROPERTIES:\n:ID: x\n* B\n".into(), &Defaults::default());
    assert!(d.outline.headlines[0].properties.is_none()); assert_eq!(d.outline.headlines.len(), 2);
}
#[test] fn file_level_values_are_marked() {
    let d = Document::parse("#+PROPERTY: Effort 1:00\n* A\n:PROPERTIES:\n:ID: x\n:END:\n".into(), &Defaults::default());
    let ps = properties_with_file_level(&d, 0);
    assert!(ps.contains(&("ID", "x", false)) && ps.contains(&("Effort", "1:00", true)));
}
#[test] fn crlf_newline() { assert_eq!(Document::parse("* A\r\n".into(), &Defaults::default()).newline(), "\r\n"); }
