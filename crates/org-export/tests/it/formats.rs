use org_core::{Defaults, Document};
use org_export::html::to_html_fragment;
use org_export::ir::{org_to_ir, Export, Kind, Node, Scope};
use org_export::pdf::page_texts;
use org_export::{build, builtin, guess_kind, suggested_name, user_template, Assets, DocKind, Format, PageSize, Template};

fn ir(text: &str) -> Export {
    org_to_ir(&Document::parse(text.to_string(), &Defaults::default()), Scope::File, "notes")
}

fn template(id: &str) -> Template {
    builtin(id).expect("a built-in template")
}

fn html(e: &Export, id: &str) -> String {
    let bytes = build(e, Format::Html, &template(id), &Assets::default()).expect("HTML builds");
    String::from_utf8(bytes).expect("HTML is UTF-8")
}

#[test]
fn html_escapes_and_renders_tables() {
    let e = ir("#+SUBTITLE: <b>\n\
                prose <script>alert(1)</script> & \"q\" \0 end\n\n\
                | a | b |\n|---+---|\n| c | d |\n\n\
                #+BEGIN_EXPORT latex\nLATEXONLY\n#+END_EXPORT\n\n\
                #+TOC: headlines 2\n\n\
                #+BEGIN_SRC x\")#read(\"/etc/passwd\ncode\n#+END_SRC\n\n\
                * H\n:PROPERTIES:\n:CUSTOM_ID: a\"><b\n:END:\n");
    let page = html(&e, "document");
    for escaped in ["&lt;script&gt;", "&amp;", "&quot;q&quot;", "\u{FFFD}"] {
        assert!(page.contains(escaped), "{escaped} missing:\n{page}");
    }
    assert!(!page.contains("<script") && !page.contains('\0'));
    assert!(page.contains("<th>a</th>") && page.contains("<td>c</td>"), "{page}");
    assert!(!page.contains("LATEXONLY"));
    assert!(page.contains("class=\"language-x&quot;)#read(&quot;/etc/passwd\""), "{page}");
    assert!(!page.contains("x\")#read"));
    assert!(page.contains("id=\"a&quot;&gt;&lt;b\"") && page.contains("href=\"#a&quot;&gt;&lt;b\""), "{page}");
    assert!(!page.contains("a\"><b"));
    assert!(page.contains("&lt;b&gt;") && !page.contains("<b>"));
    assert!(page.contains("<title>notes</title>"));
}

#[test]
fn footnotes_render_as_notes() {
    let page = html(&ir(include_str!("../golden/footnotes.org")), "document");
    assert_eq!(page.matches("id=\"fnref-1\"").count(), 1, "{page}");
    assert_eq!(page.matches("href=\"#fn-1\"").count(), 1, "{page}");
    let (body, notes) = page.split_once("<section class=\"footnotes\">").expect("a footnotes section");
    assert!(notes.contains("id=\"fn-1\"") && notes.contains("The definition."), "{notes}");
    assert!(!body.contains("The definition."));
}

#[test]
fn templates_change_css_not_text_and_user_api_checked() {
    let manifest = "label = \"Mine\"\nkind = \"article\"\npage = \"a4\"\napi = 1\n";
    let user = |toml: &str, main: &str| user_template("mine", toml, main.to_string(), Vec::new(), None);

    let newer = user(&manifest.replace("api = 1", "api = 2"), "= Hi\n").expect_err("api 2 is refused");
    assert!(newer.contains("api 2") && newer.contains("newer Org Mode Zero"), "{newer}");
    let broken = user(manifest, "#let x = (\n").expect_err("a syntax error is refused");
    assert!(broken.contains("unclosed delimiter"), "{broken}");
    let missing = user(manifest, "").expect_err("a template without template.typ is refused");
    assert!(missing.contains("template.typ"), "{missing}");

    let t = user(manifest, "= Hi\n").expect("a valid user template");
    assert_eq!(t.formats, [Format::Markdown, Format::Html, Format::Pdf, Format::Docx, Format::Epub]);
    assert_eq!((t.default_format, t.kind, t.user), (Format::Pdf, DocKind::Article, true));
    assert_eq!(t.tokens.page, PageSize { w_pt: 595.28, h_pt: 841.89 });

    assert_eq!(guess_kind(&ir("#+TO: Jo Doe\n#+TO: 1 Road\n\nDear Jo,\n")), DocKind::Letter);

    let resume = ir("* Experience\n** Engineer\n:PROPERTIES:\n:ORG: Acme\n:DATES: 2020-2024\n:END:\nBuilt things.\n");
    let page = html(&resume, "resume-classic");
    assert!(page.contains("Acme") && page.contains("2020-2024"), "{page}");
    assert!(!page.contains(":ORG:"));

    let e = ir("#+TITLE: Same\n\n* One\nSome text.\n");
    let (document, article) = (html(&e, "document"), html(&e, "article"));
    let part = |page: &str, tag: &str| {
        let (from, to) = (format!("<{tag}>"), format!("</{tag}>"));
        let inner = page.split_once(&from).and_then(|(_, rest)| rest.split_once(&to));
        inner.unwrap_or_else(|| panic!("no <{tag}>:\n{page}")).0.to_string()
    };
    assert_eq!(part(&document, "body"), part(&article, "body"));
    assert_ne!(part(&document, "style"), part(&article, "style"));
}

#[test]
fn html_numbering_skips_unnumbered_headings() {
    let page = html(&ir("* A\n* C\n:PROPERTIES:\n:UNNUMBERED: t\n:END:\n"), "report");
    let marked = page.contains("class=\"unnumbered\">C</h1>") && page.contains("h1:not(.title):not(.unnumbered)");
    assert!(marked && !page.contains("class=\"unnumbered\">A<"), "{page}");
}

#[test]
fn suggested_name_is_safe() {
    assert_eq!(suggested_name("a/b:c?", Format::Pdf), "abc.pdf");
    assert_eq!(suggested_name("", Format::Markdown), "export.md");
}

#[test]
fn xhtml_is_closed_and_no_link_gains_a_scheme() {
    let e = ir("one \\\\\ntwo [[file:javascript:alert(1)][run]] [[file:a/b.org][b]]\n\n-----\n\n#+HTML: <br>RAW\n");
    let fragment = to_html_fragment(&e.root, true);
    assert!(fragment.contains("<br />") && fragment.contains("<hr />") && !fragment.contains("<br>"), "{fragment}");
    assert!(!fragment.contains("RAW"), "{fragment}");
    assert!(fragment.contains("href=\"./javascript:alert(1)\"") && fragment.contains("href=\"a/b.html\""), "{fragment}");
}

fn markdown(e: &Export) -> String {
    let bytes = build(e, Format::Markdown, &template("document"), &Assets::default()).expect("Markdown builds");
    String::from_utf8(bytes).expect("Markdown is UTF-8")
}

/// `md` as a CommonMark reader with the GFM extensions sees it.
fn commonmark(md: &str) -> String {
    use pulldown_cmark::{html, Options, Parser};
    let options = Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES | Options::ENABLE_STRIKETHROUGH;
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(md, options));
    out
}

/// The block tags of a page and the text between them, by the same rules for both renderers.
fn skeleton(page: &str) -> Vec<String> {
    const BLOCKS: [&str; 12] = ["h1", "h2", "h3", "h4", "h5", "h6", "p", "li", "pre", "blockquote", "th", "td"];
    fn flush(text: &mut String, out: &mut Vec<String>) {
        let mut decoded = std::mem::take(text);
        for (entity, c) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] {
            decoded = decoded.replace(entity, c);
        }
        let words = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
        if !words.is_empty() {
            out.push(words);
        }
    }
    let (mut out, mut text) = (Vec::new(), String::new());
    // Each open tag, and whether it is an event.
    let mut open: Vec<(String, bool)> = Vec::new();
    let mut rest = page;
    while let Some(at) = rest.find('<') {
        text.push_str(&rest[..at]);
        let end = at + rest[at..].find('>').expect("a closed tag");
        let tag = &rest[at + 1..end];
        rest = &rest[end + 1..];
        let name: String = tag.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect();
        if name == "br" {
            text.push(' ');
        } else if matches!(name.as_str(), "hr" | "img" | "input") {
        } else if tag.starts_with('/') {
            let (opened, event) = open.pop().expect("an open tag");
            assert_eq!(opened, name, "{page}");
            if event {
                flush(&mut text, &mut out);
                if matches!(name.as_str(), "th" | "td") && out.last() == Some(&format!("<{name}>")) {
                    out.pop();
                } else {
                    out.push(format!("</{name}>"));
                }
            }
        } else {
            // CommonMark decides a list's tightness, and so its items' paragraphs, per list.
            let in_item = name == "p" && open.last().is_some_and(|(parent, _)| parent == "li");
            let event = BLOCKS.contains(&name.as_str()) && !in_item;
            if event {
                flush(&mut text, &mut out);
                out.push(format!("<{name}>"));
            }
            open.push((name, event));
        }
    }
    text.push_str(rest);
    flush(&mut text, &mut out);
    out
}

/// Drops what has no CommonMark form: raw blocks are per backend, and there is no `<dl>`.
fn comparable(n: &mut Node) {
    n.children.retain(|c| !matches!(c.kind, Kind::Raw(_) | Kind::Descriptive));
    n.children.iter_mut().for_each(comparable);
}

fn assert_round_trip(name: &str, e: &Export) {
    let md = markdown(e);
    let ours = to_html_fragment(&e.root, false);
    assert_eq!(skeleton(&commonmark(&md)), skeleton(&ours), "{name}:\n{md}");
}

#[test]
fn markdown_round_trips_through_commonmark() {
    let fixtures = [
        ("blocks", include_str!("../golden/blocks.org")),
        ("inline", include_str!("../golden/inline.org")),
        ("lists", include_str!("../golden/lists.org")),
        ("tables", include_str!("../golden/tables.org")),
    ];
    for (name, text) in fixtures {
        let mut e = ir(text);
        comparable(&mut e.root);
        assert_round_trip(name, &e);
    }

    // What a raw block or a descriptive list holds is checked on the Markdown itself.
    let blocks = markdown(&ir(include_str!("../golden/blocks.org")));
    assert!(blocks.contains("raw md") && blocks.contains("raw markdown"), "{blocks}");
    assert!(!blocks.contains("raw html") && !blocks.contains("SECRET-LATEX"), "{blocks}");
    let lists = markdown(&ir(include_str!("../golden/lists.org")));
    for text in ["term", "description", "bold term", "description over", "two lines", "boxed term", "boxed description", "empty"] {
        assert!(lists.contains(text), "{text} missing:\n{lists}");
    }
    assert!(lists.lines().any(|l| l == "- **term**: description"), "{lists}");

    // Text that would open a block in Markdown stays in its paragraph, on any line of it.
    let mut e = ir("#+BEGIN_VERSE\n1. one\n# two\n- three\n---\n#+END_VERSE\n");
    let text = |text: &str| Node { text: text.to_string(), ..blank(Kind::Text) };
    let para = |children: Vec<Node>| Node { children, ..blank(Kind::Para) };
    e.root.children.push(para(vec![text("1. first"), blank(Kind::SoftBreak), text("# second")]));
    e.root.children.push(para(vec![text("# third"), blank(Kind::SoftBreak), text("=")]));
    assert_round_trip("markers", &e);
    let page = commonmark(&markdown(&e));
    assert!(page.matches("<p>").count() == 3 && !page.contains("<li") && !page.contains("<h") && !page.contains("<ol"), "{page}");
}

fn blank(kind: Kind) -> Node {
    Node { kind, text: String::new(), children: Vec::new(), anchor: None, lang: None, src: 0..0, tags: Vec::new(), props: Vec::new() }
}

#[test]
fn markdown_footnotes() {
    let md = markdown(&ir(include_str!("../golden/footnotes.org")));
    assert!(md.contains("[^1]") && md.contains("[^1]: "), "{md}");
}

const RESUME: &str = "* Experience\n** Engineer\n:PROPERTIES:\n:ORG: Acme\n:DATES: 2020-2024\n:END:\nBuilt things.\n";

fn bytes(e: &Export, format: Format, id: &str) -> Vec<u8> {
    build(e, format, &template(id), &Assets::default()).expect("it builds")
}

/// The entries of a store-only zip, from its local headers.
fn unzip(zip: &[u8]) -> Vec<(String, String)> {
    let word = |at: usize| usize::from(u16::from_le_bytes([zip[at], zip[at + 1]]));
    let mut out = Vec::new();
    let mut at = 0;
    while zip[at..].starts_with(b"PK\x03\x04") {
        assert_eq!(word(at + 8), 0, "stored");
        let size = word(at + 18) | word(at + 20) << 16;
        let name = at + 30..at + 30 + word(at + 26);
        let data = name.end + word(at + 28)..name.end + word(at + 28) + size;
        // Lossy: an image's bytes are not text.
        let text = String::from_utf8_lossy(&zip[data.clone()]).into_owned();
        out.push((String::from_utf8(zip[name].to_vec()).unwrap(), text));
        at = data.end;
    }
    out
}

fn part<'a>(parts: &'a [(String, String)], name: &str) -> &'a str {
    &parts.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no {name}")).1
}

fn assert_xml(parts: &[(String, String)]) {
    for (name, text) in parts {
        if [".xml", ".rels", ".xhtml", ".opf"].iter().any(|end| name.ends_with(end)) {
            if let Err(error) = roxmltree::Document::parse(text) {
                panic!("{name}: {error}\n{text}");
            }
        }
    }
}

#[test]
fn docx_and_epub_parts_are_well_formed() {
    let all = [
        "#+TITLE: A <&> \"title\"\n#+LANGUAGE: x\"><\n",
        include_str!("../golden/blocks.org"),
        include_str!("../golden/inline.org"),
        include_str!("../golden/lists.org"),
        include_str!("../golden/tables.org"),
        "\n#+HTML: <br>\n#+BEGIN_VERSE\nfirst line\nsecond & line\n#+END_VERSE\n\n\0 [[file:a.png]]\n",
        // Last: it ends in a section that is not exported.
        include_str!("../golden/footnotes.org"),
    ]
    .join("\n");
    let e = ir(&all);
    for format in [Format::Docx, Format::Epub] {
        assert_xml(&unzip(&bytes(&e, format, "novel")));
    }
    let epub = unzip(&bytes(&e, Format::Epub, "novel"));
    assert_eq!(epub[0], ("mimetype".to_string(), "application/epub+zip".to_string()));
    assert!(!epub.iter().any(|(_, text)| text.contains("class=\"footnotes\"") || text.contains("<img")));

    let docx = unzip(&bytes(&e, Format::Docx, "novel"));
    let body = part(&docx, "word/document.xml");
    assert!(body.contains("<w:tbl>") && body.contains("first line</w:t><w:br/>"), "{body}");
    assert!(part(&docx, "word/styles.xml").contains("<w:jc w:val=\"both\"/>"));

    let resume = unzip(&bytes(&ir(RESUME), Format::Docx, "resume-classic"));
    assert!(part(&resume, "word/document.xml").contains("Acme"));
}

#[test]
fn exports_are_deterministic() {
    let e = ir(include_str!("../golden/blocks.org"));
    for format in [Format::Markdown, Format::Html, Format::Docx, Format::Epub] {
        assert_eq!(bytes(&e, format, "document"), bytes(&e, format, "document"), "{format:?}");
    }
}

#[test]
fn private_text_absent_from_every_format() {
    // Every private word in the fixture holds `SECRET`; DOCX and EPUB are stored, so their
    // bytes hold their text as it is.
    let e = ir(include_str!("../golden/noexport_and_comment.org"));
    for format in [Format::Markdown, Format::Html, Format::Docx, Format::Epub] {
        let out = bytes(&e, format, "document");
        let holds = |word: &[u8]| out.windows(word.len()).any(|w| w == word);
        assert!(holds(b"Visible body."), "{format:?}");
        assert!(!holds(b"SECRET"), "{format:?}: {}", String::from_utf8_lossy(&out));
    }

    // A PDF's streams are compressed, so its pages' text is what is searched.
    assert!(bytes(&e, Format::Pdf, "document").starts_with(b"%PDF"));
    let pages = page_texts(&e, &template("document"), &Assets::default()).expect("PDF compiles").join("\n");
    assert!(pages.contains("Visible body."), "{pages}");
    assert!(!pages.contains("SECRET"), "{pages}");
}

#[test]
fn epub_chapters_at_level_one() {
    let chapters = |text: &str| {
        let parts = unzip(&bytes(&ir(text), Format::Epub, "novel"));
        let files: Vec<String> = parts.iter().filter(|(n, _)| n.starts_with("OEBPS/text/")).map(|(_, t)| t.clone()).collect();
        (files, part(&parts, "OEBPS/nav.xhtml").to_string())
    };
    let (files, nav) = chapters("Opening words.\n* A\n:PROPERTIES:\n:CUSTOM_ID: a\n:END:\n** A1\n* B\nSee [[#a][back]].\n");
    assert_eq!(files.len(), 3, "{files:?}");
    assert!(files[0].contains("Opening words.") && files[1].contains(">A1</h2>") && files[2].contains(">B</h1>"), "{files:?}");
    assert!(files[2].contains("href=\"ch002.xhtml#a\""), "{}", files[2]);
    assert!(nav.contains(">A</a>") && nav.contains(">B</a>") && !nav.contains("A1"), "{nav}");

    assert_eq!(chapters("* A\n* B\n").0.len(), 2);
    assert_eq!(chapters("No headings.\n").0.len(), 1);
}

/// A 2 x 2 grey PNG.
const PNG: &[u8] = b"\x89PNG\x0d\x0a\x1a\x0a\0\0\0\x0dIHDR\0\0\0\x02\0\0\0\x02\x08\0\0\0\0\x57\xdd\x52\xf8\
\0\0\0\x0cIDAT\x78\xda\x63\x60\xf8\x0f\x84\0\x06\0\x01\xff\xad\x2c\x37\x25\0\0\0\0IEND\xae\x42\x60\x82";

#[test]
fn images_embed_only_from_assets() {
    // `a.png` stands in the body and again in a footnote: one media entry, two parts using it.
    let e = ir("[[file:a.png]]\n\n[[file:b.png]]\n\nNoted.[fn:1]\n\n[fn:1] [[file:a.png]]\n");
    let assets = Assets { images: [("a.png".to_string(), PNG.to_vec())].into() };
    let parts = |format| unzip(&build(&e, format, &template("document"), &assets).expect("it builds"));
    let media = |parts: &[(String, String)], folder: &str| {
        let names = parts.iter().filter(|(n, _)| n.starts_with(folder)).map(|(n, _)| n.clone());
        names.collect::<Vec<_>>()
    };

    let docx = parts(Format::Docx);
    assert_xml(&docx);
    assert_eq!(media(&docx, "word/media/"), ["word/media/image1.png"]);
    let body = part(&docx, "word/document.xml");
    // 2 px at 9525 EMU each.
    assert!(body.contains("<wp:extent cx=\"19050\" cy=\"19050\"/>") && body.contains("b.png"), "{body}");
    for rels in ["word/_rels/document.xml.rels", "word/_rels/footnotes.xml.rels"] {
        assert!(part(&docx, rels).contains("Target=\"media/image1.png\""), "{rels}");
    }
    assert!(part(&docx, "[Content_Types].xml").contains("Extension=\"png\" ContentType=\"image/png\""));

    let epub = parts(Format::Epub);
    assert_xml(&epub);
    assert_eq!(media(&epub, "OEBPS/images/"), ["OEBPS/images/image1.png"]);
    let chapter = part(&epub, "OEBPS/text/ch001.xhtml");
    assert!(chapter.contains("src=\"../images/image1.png\"") && chapter.contains("b.png"), "{chapter}");
    assert!(!chapter.contains("src=\"b.png\""), "{chapter}");
    let opf = part(&epub, "OEBPS/content.opf");
    assert!(opf.contains("href=\"images/image1.png\" media-type=\"image/png\""), "{opf}");
}

#[test]
fn docx_and_epub_notes() {
    let e = ir(include_str!("../golden/footnotes.org"));

    let docx = unzip(&bytes(&e, Format::Docx, "document"));
    assert_xml(&docx);
    let (body, notes) = (part(&docx, "word/document.xml"), part(&docx, "word/footnotes.xml"));
    assert!(body.contains("<w:footnoteReference w:id=\"1\"/>") && !body.contains("The definition."), "{body}");
    assert!(notes.contains("The definition.") && notes.contains("inline text"), "{notes}");
    assert!(part(&docx, "word/_rels/document.xml.rels").contains("Target=\"footnotes.xml\""));
    assert!(part(&docx, "[Content_Types].xml").contains("PartName=\"/word/footnotes.xml\""));

    let epub = unzip(&bytes(&e, Format::Epub, "document"));
    assert_xml(&epub);
    let (chapter, notes) = (part(&epub, "OEBPS/text/ch001.xhtml"), part(&epub, "OEBPS/text/notes.xhtml"));
    assert!(chapter.contains("href=\"notes.xhtml#fn-1\"") && chapter.contains("id=\"fnref-1\""), "{chapter}");
    assert!(!chapter.contains("The definition."), "{chapter}");
    assert!(notes.contains("The definition.") && notes.contains("id=\"fn-1\""), "{notes}");
    assert!(notes.contains("href=\"ch001.xhtml#fnref-1\""), "{notes}");
    let opf = part(&epub, "OEBPS/content.opf");
    assert!(opf.contains("<itemref idref=\"notes\"/>\n  </spine>"), "{opf}");
}

#[test]
fn ebook_epub_css_follows_tokens() {
    let tokens = template("ebook").tokens;
    let parts = unzip(&bytes(&ir("* One\nSome text.\n"), Format::Epub, "ebook"));
    let css = part(&parts, "OEBPS/style.css");
    let body = css.lines().find(|l| l.starts_with("body {")).expect("a body rule");
    assert!(body.contains(&format!("font-family: {};", tokens.css_font)), "{body}");
    assert!(body.contains(tokens.font), "{body}");
    assert!(body.contains(&format!("line-height: {};", tokens.line_height)), "{body}");
    // A chapter opens low on its screen, under a centred title.
    let sink = tokens.opening_em.expect("a chapter opening");
    assert!(css.contains(&format!("h1 {{ margin: {sink}em 0 1.5em; text-align: center;")), "{css}");
    // Reflowable: no fixed layout.
    assert!(!part(&parts, "OEBPS/content.opf").contains("pre-paginated"));
}
