use org_core::{Defaults, Document};
use org_export::ir::{org_to_ir, plain, Export, Kind, LinkTo, Node, Scope, Toc};

fn ir(text: &str, scope: Scope) -> Export {
    org_to_ir(&Document::parse(text.to_string(), &Defaults::default()), scope, "stem")
}

/// Every node under `n`, `n` included, in document order.
fn all(n: &Node) -> Vec<&Node> {
    std::iter::once(n).chain(n.children.iter().flat_map(all)).collect()
}

/// All text anywhere in the tree.
fn texts(e: &Export) -> String {
    all(&e.root).iter().map(|n| n.text.as_str()).collect::<Vec<_>>().join("\n")
}

fn find<'a>(n: &'a Node, kind: &Kind) -> Option<&'a Node> {
    all(n).into_iter().find(|x| x.kind == *kind)
}

#[test]
fn blocks_smoke() {
    let e = ir(
        "A paragraph.\n\n- one\n  - nested\n- two\n\n#+BEGIN_SRC rust\n  fn main() {}\n#+END_SRC\n\n\
         * Hidden :noexport:\n** Child\nsecret child text\n* Shown\nafter\n",
        Scope::File,
    );
    assert_eq!(plain(find(&e.root, &Kind::Para).expect("a paragraph")), "A paragraph.");
    let outer = find(&e.root, &Kind::Bullet).expect("a bullet list");
    assert_eq!(outer.children.len(), 2);
    let item = &outer.children[0];
    assert_eq!(item.kind, Kind::Item);
    let inner = item.children.iter().find(|c| c.kind == Kind::Bullet).expect("Bullet > Item > Bullet");
    assert_eq!(plain(inner), "nested");
    let code = find(&e.root, &Kind::CodeBlock).expect("a code block");
    assert_eq!(code.lang.as_deref(), Some("rust"));
    assert_eq!(code.text, "fn main() {}\n");
    assert!(texts(&e).contains("after"));
    assert!(!texts(&e).contains("secret child text"));
    assert!(!texts(&e).contains("Hidden"));
}

#[test]
fn subtree_scope_promotes() {
    let text = "#+TITLE: File title\n#+LANGUAGE: en_US;x\npreamble prose\n* Top\n** TODO Root heading :tag:\n\
                root body\n**** Deep child\nchild body\n** Sibling\nsibling body\n";
    let e = ir(text, Scope::Subtree(1));
    assert_eq!(e.title, "Root heading");
    assert_eq!(e.language.as_deref(), Some("en"));
    let heading = all(&e.root).into_iter().find(|n| matches!(n.kind, Kind::Heading(_))).expect("the child heading");
    assert_eq!(heading.kind, Kind::Heading(1));
    assert_eq!(plain(heading), "Deep child");
    let t = texts(&e);
    assert!(t.contains("root body") && t.contains("child body"));
    for outside in ["preamble", "Top", "Sibling", "sibling body", "Root heading"] {
        assert!(!t.contains(outside), "{outside} is outside the subtree");
    }
}

#[test]
fn include_and_setupfile_are_dropped_lines() {
    let e = ir(
        "#+INCLUDE: \"/etc/passwd\"\n#+SETUPFILE: https://x/y.org\n#+BIND: a 1\n\
         #+MACRO: m (eval (shell-command \"x\"))\nkeep {{{m}}} here\n",
        Scope::File,
    );
    assert_eq!(e.root.children.len(), 1, "only the prose line gives a node: {:?}", e.root);
    assert_eq!(e.root.children[0].kind, Kind::Para);
    assert_eq!(plain(&e.root.children[0]), "keep {{{m}}} here");
}

#[test]
fn unclosed_block_and_crlf_bom_are_text() {
    let unclosed = ir("#+BEGIN_SRC rust\nlet x = 1;\n", Scope::File);
    assert!(find(&unclosed.root, &Kind::CodeBlock).is_none());
    assert!(!unclosed.root.children.is_empty() && unclosed.root.children.iter().all(|n| n.kind == Kind::Para));
    let t = texts(&unclosed);
    assert!(t.contains("#+BEGIN_SRC rust") && t.contains("let x = 1;"));

    let lf = "#+TITLE: T\n* Head\n:PROPERTIES:\n:CUSTOM_ID: c\n:END:\ntext one\ntext two\n\n- a\n  b\n\n\
              | x | y |\n\n#+BEGIN_SRC sh\necho\n\necho 2\n#+END_SRC\n";
    let crlf = format!("\u{FEFF}{}", lf.replace('\n', "\r\n"));
    let (a, b) = (ir(lf, Scope::File), ir(&crlf, Scope::File));
    // `src` is byte offsets, which CRs and the BOM shift: the text each one names must match,
    // and the trees must be equal otherwise.
    fn take_src(n: &mut Node, text: &str, out: &mut Vec<String>) {
        out.push(text[std::mem::take(&mut n.src)].replace("\r\n", "\n"));
        n.children.iter_mut().for_each(|c| take_src(c, text, out));
    }
    let (mut a, mut b) = (a, b);
    let (mut named_a, mut named_b) = (Vec::new(), Vec::new());
    take_src(&mut a.root, lf, &mut named_a);
    take_src(&mut b.root, &crlf, &mut named_b);
    assert_eq!(named_a, named_b);
    assert_eq!(a, b);
    assert_eq!(a.title, "T");
    assert_eq!(find(&a.root, &Kind::CodeBlock).expect("code").text, "echo\n\necho 2\n");
    assert!(texts(&a).contains("text two"));
}

#[test]
fn executable_links_are_text() {
    let e = ir("[[elisp:(delete-file \"x\")][run]]\n\n[[shell:rm -rf ~][go]]\n", Scope::File);
    assert!(!all(&e.root).iter().any(|n| matches!(n.kind, Kind::Link(_))));
    let paras: Vec<_> = e.root.children.iter().map(|p| &p.children).collect();
    assert_eq!(paras.len(), 2);
    for (children, want) in paras.into_iter().zip(["run", "go"]) {
        assert_eq!(children.len(), 1, "{children:?}");
        assert_eq!((&children[0].kind, children[0].text.as_str()), (&Kind::Text, want));
    }
}

#[test]
fn table_with_rule_has_header_and_drops_cookie_row() {
    let e = ir("| a | b |\n|---|\n| <l> | |\n| *x* | y |\n#+TBLFM: $2=1\n", Scope::File);
    assert_eq!(e.root.children.len(), 1, "{:?}", e.root);
    let rows = &e.root.children[0].children;
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0].kind, Kind::Row { header: true });
    assert_eq!(rows[0].children.iter().map(plain).collect::<Vec<_>>(), ["a", "b"]);
    assert_eq!(rows[1].kind, Kind::Row { header: false });
    assert_eq!(rows[1].children[0].children[0].kind, Kind::Strong);
    assert_eq!(plain(&rows[1].children[0]), "x");
    assert!(!texts(&e).contains("$2=1"));
}

#[test]
fn description_less_svg_is_an_image() {
    let e = ir("[[file:x.svg]]\n", Scope::File);
    assert!(find(&e.root, &Kind::Image("x.svg".into())).is_some(), "{:?}", e.root);
}

#[test]
fn footnotes_move_to_their_reference() {
    let e = ir("Text[fn:1] more.\n\n[fn:1] The *note*.\n", Scope::File);
    let para = &e.root.children[0];
    let note = para.children.iter().find(|n| n.kind == Kind::Footnote).expect("a footnote in the paragraph");
    assert_eq!(note.children[0].kind, Kind::Para);
    assert!(find(&note.children[0], &Kind::Strong).is_some(), "{note:?}");
    assert_eq!(e.root.children.len(), 1, "the definition left the flow: {:?}", e.root);

    let inline = ir("Word[fn:: anon].\n", Scope::File);
    let note = find(&inline.root, &Kind::Footnote).expect("an inline footnote");
    assert_eq!((note.text.as_str(), plain(note).as_str()), ("", "anon"));

    let missing = ir("Word[fn:missing].\n", Scope::File);
    assert!(find(&missing.root, &Kind::Footnote).is_none());
    assert_eq!(plain(&missing.root.children[0]), "Word[fn:missing].");
}

#[test]
fn caption_toc_and_scene_breaks() {
    let e = ir("#+OPTIONS: toc:nil\n#+TOC: headlines 2\n\n#+CAPTION: A table\n| a |\n\n  * * *\n", Scope::File);
    let figure = find(&e.root, &Kind::Figure).expect("a figure");
    let kinds: Vec<&Kind> = figure.children.iter().map(|n| &n.kind).collect();
    assert_eq!(kinds, [&Kind::Table, &Kind::Caption]);
    assert_eq!(plain(&figure.children[1]), "A table");
    assert!(find(&e.root, &Kind::TocHere(2)).is_some(), "{:?}", e.root);
    assert_eq!(e.toc, Toc::Off);
    assert_eq!(e.root.children.last().map(|n| &n.kind), Some(&Kind::Rule), "{:?}", e.root);
}

#[test]
fn headings_keep_tags_props_and_src() {
    let e = ir("* Jobs :part:\n:PROPERTIES:\n:ORG: Acme\n:END:\nBody\n", Scope::File);
    let jobs = &e.root.children[0];
    assert_eq!(jobs.tags, ["part"]);
    assert!(jobs.props.contains(&("ORG".to_string(), "Acme".to_string())), "{:?}", jobs.props);
    assert_eq!(jobs.src.start, 0);
    assert!(!jobs.src.is_empty());
    assert!(!texts(&e).contains(":PROPERTIES:"));

    let e = ir(
        "* One\n:PROPERTIES:\n:ID: same\n:END:\n* Two\n:PROPERTIES:\n:ID: same\n:END:\n[[id:same][go]]\n\
         * Hidden :noexport:\n#+TO: SECRETTO\n",
        Scope::File,
    );
    let anchors: Vec<&str> = e.root.children.iter().filter_map(|n| n.anchor.as_deref()).collect();
    assert_eq!(anchors.len(), 2);
    assert_ne!(anchors[0], anchors[1]);
    assert!(find(&e.root, &Kind::Link(LinkTo::Anchor(anchors[0].to_string()))).is_some(), "{:?}", e.root);
    assert!(!e.meta.iter().any(|(_, v)| v.contains("SECRETTO")), "{:?}", e.meta);
}

#[test]
fn meta_words_and_template() {
    let e = ir("#+TITLE: T\n#+TO: A\n#+TO: B\n#+EXPORT_TEMPLATE: novel\n#+INCLUDE: x\nOne two three.\n", Scope::File);
    let tos: Vec<&str> = e.meta.iter().filter(|(k, _)| k == "TO").map(|(_, v)| v.as_str()).collect();
    assert_eq!(tos, ["A", "B"]);
    assert!(!e.meta.iter().any(|(k, _)| k == "INCLUDE"), "{:?}", e.meta);
    assert_eq!(e.template.as_deref(), Some("novel"));
    assert_eq!(e.words, 3);

    let untitled = ir("text\n", Scope::File);
    assert_eq!(untitled.title, "");
    assert_eq!(untitled.stem, "stem");
}
