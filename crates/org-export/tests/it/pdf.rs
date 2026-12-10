use org_core::{Defaults, Document};
use org_export::ir::{org_to_ir, plain, Export, Kind, Node, Scope};
use org_export::pdf::{document, page_texts, Document as Pages};
use org_export::{build, builtin, builtins, sample_assets, user_template, Assets, ExportError, Format, Template};
use std::collections::BTreeSet;
use std::time::Instant;

fn ir(text: &str) -> Export {
    org_to_ir(&Document::parse(text.to_string(), &Defaults::default()), Scope::File, "notes")
}

fn plain_template() -> Template {
    builtin("document").expect("a built-in template")
}

fn user(main: &str, files: Vec<(String, Vec<u8>)>) -> Template {
    let manifest = "label = \"Mine\"\nkind = \"article\"\npage = \"a4\"\napi = 1\n";
    user_template("mine", manifest, main.to_string(), files, None).expect("a valid user template")
}

fn text_of(e: &Export, t: &Template) -> String {
    page_texts(e, t, &Assets::default()).expect("it compiles").join("\n")
}

/// The message of a PDF build that must fail, and not by a panic.
fn refused(e: &Export, t: &Template, a: &Assets) -> String {
    let ExportError::Pdf(message) = build(e, Format::Pdf, t, a).expect_err("the compile fails");
    assert!(!message.contains("Typst failed"), "a panic, not a compile error: {message}");
    message
}

#[test]
fn typst_syntax_in_prose_is_literal() {
    let prose = ir("#import \"@preview/x:1.0.0\": *\n#read(\"/etc/passwd\")\n$x$ @ref <lbl>\n");
    let text = text_of(&prose, &plain_template());
    for literal in ["#import", "#read", "$x$", "@ref", "<lbl>"] {
        assert!(text.contains(literal), "{literal} missing:\n{text}");
    }

    // An enum would show `7.` for `007.`; `1.` reads the same either way.
    let verse = ir("#+BEGIN_VERSE\n1. x\n007. y\n#+END_VERSE\n");
    let text = text_of(&verse, &plain_template());
    assert!(text.contains("1. x") && text.contains("007."), "{text}");

    let src = ir("#+BEGIN_SRC x\")#read(\"/etc/passwd\nthe code\n#+END_SRC\n");
    let text = text_of(&src, &plain_template());
    assert!(text.contains("the code") && !text.contains("root:"), "{text}");
}

#[test]
fn world_serves_only_its_files() {
    let e = ir("Body words.\n");

    let reads = "#let template(doc, body) = {\n  read(\"/etc/passwd\")\n  body\n}\n";
    let message = refused(&e, &user(reads, Vec::new()), &Assets::default());
    assert!(message.contains("access denied"), "{message}");

    let imports = "#import \"@preview/x:1.0.0\": *\n#let template(doc, body) = body\n";
    let message = refused(&e, &user(imports, Vec::new()), &Assets::default());
    assert!(message.contains("access denied"), "{message}");

    // The control: its own file, both imported and read.
    let own = "#import \"parts/a.typ\": part\n\
               #let template(doc, body) = {\n  assert(read(\"parts/a.typ\").contains(\"PARTMARKER\"))\n  part\n  body\n}\n";
    let files = vec![("parts/a.typ".to_string(), b"#let part = [PARTMARKER]\n".to_vec())];
    let text = text_of(&e, &user(own, files));
    assert!(text.contains("PARTMARKER") && text.contains("Body words."), "{text}");

    let image = ir("[[file:bad.png]]\n");
    let assets = Assets { images: [("bad.png".to_string(), b"not an image".to_vec())].into() };
    let message = refused(&image, &plain_template(), &assets);
    // Typst's own words for it.
    assert!(message.contains("unknown image format") || message.contains("failed to decode image"), "{message}");
}

#[test]
fn preview_document_is_the_pdf() {
    let e = ir("#+TITLE: Same\n\n* One\nSome text.\n");
    let (t, a) = (plain_template(), Assets::default());
    let doc = document(&e, &t, &a).expect("it compiles");
    let preview = doc.to_pdf().expect("the preview writes a PDF");
    let built = build(&e, Format::Pdf, &t, &a).expect("PDF builds");
    assert!(built.starts_with(b"%PDF"));
    assert!(preview == built, "the preview is not the file ({} and {} bytes)", preview.len(), built.len());

    assert!(doc.page_count() >= 1);
    let (w, h) = doc.page_size_pt(0).expect("a first page");
    let page = doc.render_page(0, 1.0).expect("it renders");
    assert_eq!((page.width, page.height), (w.round() as u32, h.round() as u32));
    assert_eq!(page.rgba.len(), page.width as usize * page.height as usize * 4);
}

#[test]
fn marks_rise_and_headings_land_on_their_page() {
    let source = "* A\nAlpha.\n\n* B\nBeta.\n";
    let breaks = "#let template(doc, body) = {\n  show heading: it => {\n    pagebreak(weak: true)\n    it\n  }\n  body\n}\n";
    let doc = document(&ir(source), &user(breaks, Vec::new()), &Assets::default()).expect("it compiles");
    let marks = doc.marks();
    assert!(marks.windows(2).all(|w| w[0].src < w[1].src), "{marks:?}");

    let at = |heading: &str| {
        let src = source.find(heading).expect("in the source");
        marks.iter().find(|m| m.src == src).unwrap_or_else(|| panic!("no mark at {src}: {marks:?}"))
    };
    for (line, title, page) in [("* A", "A", 0), ("* B", "B", 1)] {
        let mark = at(line);
        assert_eq!(mark.page, page, "{marks:?}");
        let heading = mark.heading.as_ref().map(|(level, title, _)| (*level, title.as_str()));
        assert_eq!(heading, Some((1, title)), "{marks:?}");
    }
    assert_eq!(doc.page_count(), 2);
}

#[test]
fn notes_in_headings_compile_and_end() {
    // The contents set a heading again; the last two notes cite themselves and each other.
    let source = "#+OPTIONS: toc:t\n\n* Title[fn:1] and[fn:s] too[fn:a]\nAgain[fn:1].\n\n\
                  [fn:1] The note.\n[fn:s] Me[fn:s].\n[fn:a] A[fn:b][fn:b].\n[fn:b] B[fn:a][fn:a].\n";
    let text = text_of(&ir(source), &plain_template());
    assert!(text.contains("The note.") && text.contains("Again"), "{text}");
}

/// A variant's name. No `_` arm: a new variant must be named here and in `ALL_KINDS`.
fn kind_name(k: &Kind) -> &'static str {
    match k {
        Kind::Doc => "Doc",
        Kind::Para => "Para",
        Kind::Heading(_) => "Heading",
        Kind::Quote => "Quote",
        Kind::Center => "Center",
        Kind::Verse => "Verse",
        Kind::Bullet => "Bullet",
        Kind::Ordered => "Ordered",
        Kind::Descriptive => "Descriptive",
        Kind::Item => "Item",
        Kind::Term => "Term",
        Kind::CodeBlock => "CodeBlock",
        Kind::Example => "Example",
        Kind::Rule => "Rule",
        Kind::Raw(_) => "Raw",
        Kind::Table => "Table",
        Kind::Row { .. } => "Row",
        Kind::Cell => "Cell",
        Kind::Em => "Em",
        Kind::Strong => "Strong",
        Kind::Underline => "Underline",
        Kind::Strike => "Strike",
        Kind::InlineCode => "InlineCode",
        Kind::Link(_) => "Link",
        Kind::Image(_) => "Image",
        Kind::Text => "Text",
        Kind::SoftBreak => "SoftBreak",
        Kind::HardBreak => "HardBreak",
        Kind::Footnote => "Footnote",
        Kind::Figure => "Figure",
        Kind::Caption => "Caption",
        Kind::TocHere(_) => "TocHere",
    }
}

const ALL_KINDS: [&str; 32] = [
    "Doc", "Para", "Heading", "Quote", "Center", "Verse", "Bullet", "Ordered", "Descriptive", "Item", "Term",
    "CodeBlock", "Example", "Rule", "Raw", "Table", "Row", "Cell", "Em", "Strong", "Underline", "Strike",
    "InlineCode", "Link", "Image", "Text", "SoftBreak", "HardBreak", "Footnote", "Figure", "Caption", "TocHere",
];

/// Every node, in document order.
fn nodes(root: &Node) -> Vec<&Node> {
    let mut out = vec![root];
    out.extend(root.children.iter().flat_map(nodes));
    out
}

/// A node's own words, without its footnotes'.
fn prose(n: &Node) -> String {
    match n.kind {
        Kind::Footnote => " ".to_string(),
        _ if n.children.is_empty() => plain(n),
        _ => n.children.iter().map(prose).collect(),
    }
}

/// Every plain word of `phrase` is on the pages. Words with punctuation are skipped: smart quotes
/// change them.
fn assert_set(pages: &str, phrase: &str, what: &str) {
    let trimmed = phrase.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()));
    let words: Vec<&str> = trimmed.filter(|w| !w.is_empty() && w.chars().all(char::is_alphanumeric)).collect();
    assert!(!words.is_empty(), "{what} has no words: {phrase:?}");
    for word in words {
        assert!(pages.contains(word), "{what}: {word:?} is not set:\n{pages}");
    }
}

/// A built-in with its sample read as an export.
fn sample_of(id: &str) -> (Template, Export) {
    let t = builtin(id).expect("a built-in template");
    let sample = t.sample.clone().unwrap_or_else(|| panic!("{id} ships no sample"));
    let e = org_to_ir(&Document::parse(sample, &Defaults::default()), Scope::File, id);
    (t, e)
}

/// The sample compiled with its own images, none missing, on the template's page.
fn set_sample(t: &Template, e: &Export) -> (Pages, String) {
    let assets = sample_assets(&t.id);
    let missing: Vec<&str> = nodes(&e.root)
        .into_iter()
        .filter_map(|n| match &n.kind {
            Kind::Image(src) if !assets.images.contains_key(src) => Some(src.as_str()),
            _ => None,
        })
        .collect();
    assert!(missing.is_empty(), "images without bytes: {missing:?}");

    let doc = document(e, t, &assets).expect("the sample compiles");
    let (w, h) = doc.page_size_pt(0).expect("a first page");
    let page = t.tokens.page;
    assert!((w - page.w_pt).abs() < 0.5 && (h - page.h_pt).abs() < 0.5, "{w}x{h}, not {page:?}");
    let text = page_texts(e, t, &assets).expect("it compiles").join("\n");
    (doc, text)
}

#[test]
fn document_sample_compiles_with_its_page_size() {
    let (t, e) = sample_of("document");
    let seen: BTreeSet<&str> = nodes(&e.root).iter().map(|n| kind_name(&n.kind)).collect();
    let missing: Vec<&str> = ALL_KINDS.into_iter().filter(|k| !seen.contains(k)).collect();
    assert!(missing.is_empty(), "the sample does not show: {missing:?}");

    let (doc, text) = set_sample(&t, &e);
    let first = nodes(&e.root).into_iter().filter(|n| n.kind == Kind::Para).map(prose).find(|p| !p.trim().is_empty());
    assert_set(&text, &first.expect("a paragraph"), "the first paragraph");

    let marks = doc.marks();
    assert!(!marks.is_empty());
    assert!(marks.windows(2).all(|w| w[0].src < w[1].src), "{marks:?}");

    for t in builtins() {
        if t.sample.is_some() {
            let (_, e) = sample_of(&t.id);
            assert_eq!(e.template.as_deref(), Some(t.id.as_str()), "the sample of {} names another", t.id);
        }
    }
}

#[test]
fn article_sample_compiles() {
    let (t, e) = sample_of("article");
    let (_, text) = set_sample(&t, &e);
    assert!(nodes(&e.root).iter().any(|n| matches!(n.kind, Kind::Image(_))), "no image in the sample");

    assert_set(&text, &e.title, "the title");
    let all = nodes(&e.root);
    let note = all.iter().find(|n| n.kind == Kind::Footnote && !n.children.is_empty()).expect("a footnote");
    assert_set(&text, &note.children.iter().map(prose).collect::<Vec<_>>().join(" "), "a footnote");
    let caption = all.iter().find(|n| n.kind == Kind::Caption).expect("a caption");
    assert_set(&text, &prose(caption), "a caption");
}

/// Runs of blanks as one space.
fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first paragraph after the heading titled `title`.
fn first_para_under<'a>(e: &'a Export, title: &str) -> &'a Node {
    let blocks = &e.root.children;
    let at = blocks.iter().position(|n| matches!(n.kind, Kind::Heading(_)) && plain(n) == title);
    let rest = &blocks[at.unwrap_or_else(|| panic!("no heading {title:?}")) + 1..];
    rest.iter().find(|n| n.kind == Kind::Para).expect("a paragraph under it")
}

#[test]
fn novel_sample_compiles() {
    let (t, e) = sample_of("novel");
    let (doc, text) = set_sample(&t, &e);
    assert_eq!(doc.page_size_pt(0), Some((432.0, 648.0)));

    assert_set(&text, &e.title, "the title");
    let all = nodes(&e.root);
    let note = all.iter().find(|n| n.kind == Kind::Footnote && !n.children.is_empty()).expect("a footnote");
    assert_set(&text, &note.children.iter().map(prose).collect::<Vec<_>>().join(" "), "a footnote");
    assert_set(&text, &prose(first_para_under(&e, "Dedication")), "the dedication");
}

#[test]
fn novel_chapters_start_pages_and_scene_breaks_show() {
    const ORNAMENT: &str = "\u{2766}";
    let (t, e) = sample_of("novel");
    let assets = sample_assets("novel");
    let marks = document(&e, &t, &assets).expect("the sample compiles").marks();
    let pages: Vec<String> = page_texts(&e, &t, &assets).expect("it compiles").iter().map(|p| squeezed(p)).collect();
    let page_of = |n: &Node| {
        let mark = marks.iter().find(|m| m.src == n.src.start);
        mark.unwrap_or_else(|| panic!("no mark at {}: {marks:?}", n.src.start)).page
    };

    // Level-1 headings, but for parts and the front and back matter; a part's level-2 headings.
    let (mut in_part, mut chapters) = (false, Vec::new());
    for n in &e.root.children {
        let tagged = |tag: &str| n.tags.iter().any(|t| t == tag);
        match n.kind {
            Kind::Heading(1) => {
                in_part = tagged("part");
                if !(in_part || tagged("frontmatter") || tagged("backmatter")) {
                    chapters.push(n);
                }
            }
            Kind::Heading(2) if in_part => chapters.push(n),
            _ => {}
        }
    }
    assert!(chapters.len() >= 3, "{} chapters", chapters.len());
    for chapter in &chapters {
        let (title, page) = (plain(chapter), page_of(chapter));
        assert!(pages[page].starts_with(&title), "{title:?} does not open page {page}: {}", pages[page]);
    }

    // Each break's ornament stands right before the paragraph that follows it.
    let blocks = &e.root.children;
    let breaks: Vec<usize> = (0..blocks.len()).filter(|&i| blocks[i].kind == Kind::Rule).collect();
    assert!(!breaks.is_empty(), "no scene break in the sample");
    let whole = pages.join(" ");
    let after: Vec<&str> = whole.split(ORNAMENT).skip(1).collect();
    assert_eq!(after.len(), breaks.len(), "ornaments and breaks:\n{whole}");
    for (&i, after) in breaks.iter().zip(after) {
        let next = prose(&blocks[i + 1]);
        let word = next.split_whitespace().next().expect("a paragraph after the break");
        assert!(after.trim_start().starts_with(word), "{word:?} does not follow the ornament: {after:.80}");
        assert!(pages[page_of(&blocks[i])].contains(ORNAMENT), "no ornament on the break's page");
    }

    let dedication = e.root.children.iter().find(|n| matches!(n.kind, Kind::Heading(1)) && plain(n) == "Dedication");
    let dedication = page_of(dedication.expect("a dedication"));
    assert!(dedication < page_of(chapters[0]), "the dedication is on page {dedication}");
}

#[test]
fn manuscript_sample_has_shunn_marks() {
    let (t, e) = sample_of("manuscript");
    set_sample(&t, &e);
    let pages: Vec<String> = page_texts(&e, &t, &sample_assets(&t.id)).expect("it compiles").iter().map(|p| squeezed(p)).collect();
    assert!(pages.len() >= 2, "{} pages", pages.len());

    let author = e.author.clone().expect("an author");
    let mut contact = vec![author.as_str()];
    for key in ["ADDRESS", "PHONE", "EMAIL"] {
        let before = contact.len();
        contact.extend(e.meta.iter().filter(|(k, _)| k == key).map(|(_, v)| v.trim()));
        assert!(contact.len() > before, "the sample has no {key}");
    }
    // To the nearest hundred, which is Shunn's rounding for a short story.
    assert!((100..40_000).contains(&e.words), "{} words", e.words);
    let count = format!("about {} words", (e.words + 50) / 100 * 100);
    for line in contact.into_iter().chain([count.as_str()]) {
        assert!(pages[0].contains(line), "{line:?} is not on page one: {}", pages[0]);
    }

    let surname = author.split_whitespace().last().expect("a surname");
    let header = format!("{surname} / {} / 2", e.title);
    assert!(pages[1].starts_with(&header), "page two does not open with {header:?}: {}", pages[1]);
    assert!(pages.last().expect("a last page").ends_with("END"), "{pages:?}");

    let breaks = e.root.children.iter().filter(|n| n.kind == Kind::Rule).count();
    assert!(breaks > 0, "no scene break in the sample");
    let marks = pages.iter().flat_map(|p| p.split(' ')).filter(|word| *word == "#").count();
    assert_eq!(marks, breaks, "{pages:?}");
}

#[test]
fn resume_sample_entries_show_org_and_dates() {
    let (t, e) = sample_of("resume-classic");
    set_sample(&t, &e);
    let pages = page_texts(&e, &t, &sample_assets(&t.id)).expect("it compiles");
    let first = squeezed(&pages[0]);
    let entry = e.root.children.iter().find(|n| n.kind == Kind::Heading(2)).expect("an entry");
    let prop = |key: &str| &entry.props.iter().find(|(k, _)| k == key).unwrap_or_else(|| panic!("no {key}")).1;
    for shown in [plain(entry).as_str(), prop("ORG"), prop("DATES")] {
        assert!(first.contains(shown), "{shown:?} is not on page one: {first}");
    }
    let whole = pages.join(" ");
    assert!(!whole.contains(":ORG:") && !whole.contains(":PROPERTIES:"), "{whole}");
}

#[test]
#[ignore = "release only: cargo nextest run --release -p org-export --run-ignored ignored-only"]
fn novel_retypeset_time() {
    let e = ir(&org_fixtures::novel(100_000, 1));
    let (t, a) = (builtin("novel").expect("a built-in template"), Assets::default());
    let mut times = Vec::new();
    let mut pages = 0;
    for _ in 0..3 {
        let start = Instant::now();
        pages = document(&e, &t, &a).expect("it compiles").page_count();
        times.push(start.elapsed());
    }
    let cold = times[0];
    times.sort();
    println!("novel_retypeset_time: cold {cold:.2?}, median {:.2?}, {pages} pages", times[1]);
    assert!(cold.as_secs_f64() < 10.0, "cold {cold:?} for {pages} pages");
    assert!(times[1].as_secs_f64() < 10.0, "median {:?} for {pages} pages", times[1]);
}

/// The latency of a small file: 300 KB of journal, compiled and page 0 drawn, in each batch-1 template.
#[test]
#[ignore = "release only: cargo nextest run --release -p org-export --run-ignored ignored-only"]
fn pdf_compile_budget() {
    let mut text = org_fixtures::journal(310_000, 7);
    let mut cut = 300_000;
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    // At a headline, as the reader's cap cuts.
    cut = text[..cut].rfind("\n*").expect("a headline") + 1;
    text.truncate(cut);
    let e = ir(&text);
    let mut over = Vec::new();
    for id in ["document", "article", "novel", "manuscript", "resume-classic"] {
        let (t, a) = (builtin(id).expect("a built-in template"), Assets::default());
        let mut times = Vec::new();
        let mut pages = 0;
        for _ in 0..3 {
            // Each run from nothing: a memoised compile would time the cache.
            org_export::pdf::evict_cache(0);
            let start = Instant::now();
            let doc = document(&e, &t, &a).expect("it compiles");
            doc.render_page(0, 1.5).expect("page 0 renders");
            times.push(start.elapsed());
            pages = doc.page_count();
        }
        times.sort();
        println!("pdf_compile_budget: {id}: median {:.0?}, {pages} pages, {} source bytes", times[1], text.len());
        if times[1].as_millis() >= 1_500 {
            over.push((id, times[1]));
        }
    }
    assert!(over.is_empty(), "over 1,500 ms: {over:?}");
}

#[test]
fn story_and_report_samples_compile() {
    let (t, e) = sample_of("story");
    let (_, text) = set_sample(&t, &e);
    assert_set(&text, &e.title, "the title");
    assert_set(&text, e.author.as_deref().expect("an author"), "the byline");
    let pages: Vec<String> = page_texts(&e, &t, &sample_assets(&t.id)).expect("it compiles").iter().map(|p| squeezed(p)).collect();
    assert!(pages.len() >= 2, "{} pages", pages.len());
    // The title once on page one: no running head over it.
    assert_eq!(pages[0].matches(&e.title).count(), 1, "{}", pages[0]);
    let breaks = e.root.children.iter().filter(|n| n.kind == Kind::Rule).count();
    assert!(breaks > 0, "no scene break in the sample");
    assert_eq!(pages.join(" ").matches('\u{2766}').count(), breaks, "{pages:?}");

    let (t, e) = sample_of("report");
    // `set_sample` fails on an image the template's sample assets do not hold.
    let (_, text) = set_sample(&t, &e);
    assert_set(&text, &e.title, "the title");
    assert_set(&text, "Contents", "the contents");
    let all = nodes(&e.root);
    assert!(all.iter().any(|n| matches!(n.kind, Kind::Image(_))), "no image in the sample");
    assert!(all.iter().any(|n| n.kind == Kind::Table), "no table in the sample");
    for caption in all.iter().filter(|n| n.kind == Kind::Caption) {
        assert_set(&text, &prose(caption), "a caption");
    }
    let note = all.iter().find(|n| n.kind == Kind::Footnote && !n.children.is_empty()).expect("a footnote");
    assert_set(&text, &note.children.iter().map(prose).collect::<Vec<_>>().join(" "), "a footnote");
}

#[test]
fn report_numbers_headings_except_unnumbered() {
    let e = ir("* A\n** B\n* C\n:PROPERTIES:\n:UNNUMBERED: t\n:END:\n");
    let t = builtin("report").expect("a built-in template");
    // The last page is the body: in the contents a page number stands before the next entry.
    let pages = page_texts(&e, &t, &Assets::default()).expect("it compiles");
    let body = squeezed(pages.last().expect("a page"));
    assert!(body.starts_with("1 A 1.1 B C"), "{pages:?}");
}

#[test]
fn letters_and_resume_samples_compile() {
    let (t, e) = sample_of("resume-modern");
    set_sample(&t, &e);
    let pages = page_texts(&e, &t, &sample_assets(&t.id)).expect("it compiles");
    let first = squeezed(&pages[0]);
    assert_set(&first, &e.title, "the name");
    let entry = e.root.children.iter().find(|n| n.kind == Kind::Heading(2)).expect("an entry");
    let prop = |key: &str| &entry.props.iter().find(|(k, _)| k == key).unwrap_or_else(|| panic!("no {key}")).1;
    for shown in [plain(entry).as_str(), prop("ORG"), prop("DATES")] {
        assert!(first.contains(shown), "{shown:?} is not on page one: {first}");
    }
    let whole = pages.join(" ");
    assert!(!whole.contains(":ORG:") && !whole.contains(":PROPERTIES:"), "{whole}");

    for id in ["cover-letter", "letter"] {
        let (t, e) = sample_of(id);
        let (_, text) = set_sample(&t, &e);
        let text = squeezed(&text);
        assert!(text.contains("Dear "), "{id}: no salutation: {text}");
        assert!(text.contains(e.author.as_deref().expect("an author")), "{id}: {text}");
        for key in ["ADDRESS", "EMAIL", "PHONE", "DATE", "TO"] {
            let values: Vec<&str> = e.meta.iter().filter(|(k, _)| k == key).map(|(_, v)| v.trim()).collect();
            assert!(!values.is_empty(), "{id}: the sample has no {key}");
            for value in values {
                assert!(text.contains(value), "{id}: {value:?} is not set: {text}");
            }
        }
    }
}

#[test]
fn letter_blocks_in_order() {
    let e = ir("#+AUTHOR: Ada Quill\n#+TO: Jo Marsh\n#+TO: 9 Pine Road\n\nDear Jo,\n\nThe body.\n\nWith warm thanks,\n");
    for id in ["letter", "cover-letter"] {
        let t = builtin(id).expect("a built-in template");
        let pages = page_texts(&e, &t, &Assets::default()).expect("it compiles");
        let first = squeezed(&pages[0]);
        let at = |what: &str| first.find(what).unwrap_or_else(|| panic!("{id}: no {what:?}: {first}"));
        assert!(at("Jo Marsh") < at("9 Pine Road") && at("9 Pine Road") < at("Dear Jo"), "{id}: {first}");

        let whole = squeezed(&pages.join(" "));
        let closing = whole.find("With warm thanks").expect("the closing");
        assert!(whole.rfind("Ada Quill").is_some_and(|signed| signed > closing), "{id}: not signed: {whole}");
    }
}

#[test]
fn ebook_and_mono_samples_compile() {
    let size = |t: &Template| (t.tokens.page.w_pt, t.tokens.page.h_pt);

    let (t, e) = sample_of("ebook");
    // 4.5 x 6.5 in; `set_sample` checks that the pages are the tokens' size.
    assert_eq!((size(&t), t.default_format), ((324.0, 468.0), Format::Epub));
    let (doc, text) = set_sample(&t, &e);
    let text = squeezed(&text);
    assert_set(&text, &e.title, "the title");
    assert_set(&text, e.author.as_deref().expect("an author"), "the byline");
    // Each chapter opens a page of its own.
    // A section's marks all name its heading: the first of each is where it opens.
    let mut opens: Vec<(String, usize)> =
        doc.marks().into_iter().filter_map(|m| m.heading.filter(|h| h.0 == 1).map(|h| (h.1, m.page))).collect();
    opens.dedup_by(|a, b| a.0 == b.0);
    let chapters: Vec<usize> = opens.into_iter().map(|(_, page)| page).collect();
    let headings = e.root.children.iter().filter(|n| n.kind == Kind::Heading(1)).count();
    assert!(headings >= 2, "{headings} chapters in the sample");
    assert_eq!(chapters.len(), headings, "{chapters:?}");
    assert!(chapters[0] > 0 && chapters.windows(2).all(|w| w[0] < w[1]), "{chapters:?}");

    let (t, e) = sample_of("manuscript-mono");
    assert_eq!(size(&t), (612.0, 792.0));
    set_sample(&t, &e);
    let pages: Vec<String> = page_texts(&e, &t, &sample_assets(&t.id)).expect("it compiles").iter().map(|p| squeezed(p)).collect();
    assert!(pages.len() >= 2, "{} pages", pages.len());
    assert_set(&pages[0], &e.title, "the title");
    let author = e.author.as_deref().expect("an author");
    assert_set(&pages[0], author, "the byline");
    // None of the Standard manuscript's marks: no running head, no END, and, in the formats
    // without Typst too, no contact block or word count.
    let surname = author.split_whitespace().last().expect("a surname");
    assert!(!pages[1].contains(&format!("{surname} /")), "{}", pages[1]);
    assert!(!pages.last().expect("a last page").ends_with("END"), "{pages:?}");
    let plain = ir("#+AUTHOR: Ada Quill\n#+PHONE: 555-0100\n\nBody.\n");
    let md = build(&plain, Format::Markdown, &t, &Assets::default()).expect("Markdown builds");
    let md = String::from_utf8(md).expect("UTF-8");
    assert!(!md.contains("555-0100") && !md.contains("about "), "{md}");
}
