use org_core::*;
fn p(t: &str) -> Outline { parse_outline(t, &file_settings(t, &Defaults::default())) }
#[test] fn full_headline() {
    let t = "**** TODO [#A] COMMENT Title words :tag:a2%:\n";
    let h = &p(t).headlines[0];
    assert_eq!(h.level, 4); assert_eq!(&t[h.keyword.clone().unwrap()], "TODO");
    assert_eq!(&t[h.priority.clone().unwrap()], "[#A]"); assert!(h.commented);
    assert_eq!(&t[h.title.clone()], "Title words"); assert_eq!(h.tag_list(t), ["tag", "a2%"]);
}
#[test] fn numeric_priority_and_unknown_keyword() {
    let t = "* NEXT [#27] x\n"; let h = &p(t).headlines[0];
    assert!(h.keyword.is_none()); assert_eq!(&t[h.title.clone()], "NEXT [#27] x");
    let t2 = "* [#27] x\n"; assert_eq!(&t2[p(t2).headlines[0].priority.clone().unwrap()], "[#27]");
}
#[test] fn keyword_only_and_empty_title() {
    let t = "** DONE\n* \n"; let o = p(t);
    assert_eq!(&t[o.headlines[0].keyword.clone().unwrap()], "DONE"); assert!(o.headlines[0].title.is_empty());
    assert_eq!(o.headlines[1].level, 1);
}
#[test] fn unicode_title_and_tags_are_on_char_boundaries() {
    let t = "** March 3, 2015 El paseo hasta llegar al Faro                :important:\n** Año nuevo :viaje_ñ:\n";
    let o = p(t);
    assert_eq!(&t[o.headlines[0].title.clone()], "March 3, 2015 El paseo hasta llegar al Faro");
    assert_eq!(o.headlines[1].tag_list(t), ["viaje_ñ"]);
}
#[test] fn tree_links_and_subtrees() {
    let t = "pre\n* A\n** A1\n*** A1a\n** A2\n* B\n";
    let o = p(t);
    assert_eq!(o.preamble_end, 4);
    assert_eq!(o.headlines[0].first_child, Some(1)); assert_eq!(o.headlines[1].next_sibling, Some(3));
    assert_eq!(o.headlines[3].prev_sibling, Some(1)); assert_eq!(o.headlines[2].parent, Some(1));
    assert_eq!(subtree_range(&o, 0), 4..t.find("* B").unwrap()); assert_eq!(o.headlines[4].subtree_end, t.len());
    assert_eq!(o.headlines[0].subtree_end_idx, 4);
    assert_eq!(outline_path(&o, t, 2), ["A", "A1", "A1a"]);
    assert_eq!(heading_index_at(&o, 0), None); assert_eq!(heading_index_at(&o, t.len()), Some(4));
}
#[test] fn level_jump_and_deep() {
    let t = "* A\n*** deep\n** mid\n"; let o = p(t);
    assert_eq!(o.headlines[1].parent, Some(0)); assert_eq!(o.headlines[2].parent, Some(0));
    assert_eq!(o.headlines[1].next_sibling, None); assert_eq!(o.headlines[2].prev_sibling, None);
    assert_eq!(o.headlines[0].first_child, Some(1));
    let (_, d) = org_fixtures::edge_cases().into_iter().find(|(n, _)| *n == "deep").unwrap();
    assert_eq!(p(&d).headlines.iter().map(|h| h.level).max(), Some(40));
}
// Review Focus 1
#[test] fn crlf() {
    let t = "* TODO A :x:\r\nbody\r\n** B\r\n"; let o = p(t);
    assert!(o.crlf); let h = &o.headlines[0];
    assert_eq!(&t[h.title.clone()], "A"); assert_eq!(h.tag_list(t), ["x"]);
    assert_eq!(&t[h.line_end..h.next_line], "\r\n");
}
// Review Focus 2
#[test] fn bom() {
    let t = "\u{FEFF}* Heading\n"; let o = p(t);
    assert!(o.bom); assert_eq!(o.headlines[0].line_start, 3); assert_eq!(o.preamble_end, 3);
}
// Review Focus 4
#[test] fn lookalikes_are_not_headlines() {
    let t = "*bold* text\n***\n * indented\n*\tTab\n#+begin_src org\n,* escaped\n#+end_src\n* Real\n";
    let o = p(t); assert_eq!(o.headlines.len(), 1); assert_eq!(&t[o.headlines[0].title.clone()], "Real");
}
#[test] fn extra_whitespace_around_parts() {
    let t = "*   TODO  A   :x:  \t\n"; let h = &p(t).headlines[0];
    assert_eq!(&t[h.keyword.clone().unwrap()], "TODO"); assert_eq!(&t[h.title.clone()], "A"); assert_eq!(h.tag_list(t), ["x"]);
}
#[test] fn no_final_newline() { let t = "* A\n** B"; let o = p(t); assert_eq!(o.headlines[1].next_line, t.len()); }
