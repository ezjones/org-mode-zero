//! The export tree as an EPUB 3: one XHTML file per top-level heading, what stands before the
//! first in a file of its own. Ported from ezwrite.
//!
//! No XML comments in anything generated here: `--` is illegal inside one.

use crate::from_org::is_language;
use crate::dump::{definitions, Notes};
use crate::html::{entry_text, escape_html, Page, NOTES_FILE};
use crate::ir::{Export, Kind, LinkTo, Node};
use crate::template::Tokens;
use crate::zip::{zip, ZipEntry};
use crate::{Assets, Media};
use std::collections::HashMap;

const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#;

struct Chapter {
    /// Plain text, for the contents.
    title: String,
    body: Node,
}

/// The template's look, as far as a reflowable book takes it: no page and no text size.
fn stylesheet(t: &Tokens) -> String {
    let Tokens { css_font, css_mono, line_height, accent, .. } = t;
    let gap = t.para_gap_em.unwrap_or(0.0);
    let mut css = format!(
        "html {{ font-size: 100%; }}
body {{ margin: 0 5%; font-family: {css_font}; line-height: {line_height}; }}
h1, h2, h3, h4, h5, h6 {{ color: {accent}; line-height: 1.25; page-break-after: avoid; text-align: left; }}
p {{ margin: 0 0 {gap}em; }}
blockquote {{ margin: 1em 2em; }}
code, pre {{ font-family: {css_mono}; }}
pre {{ white-space: pre-wrap; }}
table {{ border-collapse: collapse; }}
th, td {{ border: 1px solid currentColor; padding: 0.3em 0.7em; text-align: left; }}
dt {{ font-weight: bold; }}
.center {{ text-align: center; }}
.verse {{ white-space: pre-wrap; text-align: left; }}
figure {{ margin: 1em 0; text-align: center; }}
figcaption {{ font-style: italic; }}
hr {{ border: none; border-top: 1px solid currentColor; margin: 1.5em 25%; }}
"
    );
    if let Some(indent) = t.indent_em {
        css.push_str(&format!("p + p {{ text-indent: {indent}em; }}\n"));
    }
    if let Some(sink) = t.opening_em {
        css.push_str(&format!(
            "h1 {{ margin: {sink}em 0 1.5em; text-align: center; font-weight: normal; font-style: italic; }}\n"
        ));
    }
    if t.justify {
        css.push_str("body { text-align: justify; hyphens: auto; }\n");
    }
    css
}

/// A chapter's XHTML file name: stable, ASCII, in reading order.
fn file_name(index: usize) -> String {
    format!("ch{:03}.xhtml", index + 1)
}

/// A link to a heading of another chapter names that chapter's file.
fn across(n: &mut Node, anchors: &HashMap<String, usize>, here: usize) {
    // A footnote is written in the notes file, which is no chapter.
    let here = if n.kind == Kind::Footnote { usize::MAX } else { here };
    if let Kind::Link(LinkTo::Anchor(anchor)) = &n.kind {
        if let Some(&there) = anchors.get(anchor).filter(|&&there| there != here) {
            n.kind = Kind::Link(LinkTo::File(format!("{}#{anchor}", file_name(there))));
        }
    }
    n.children.iter_mut().for_each(|c| across(c, anchors, here));
}

/// The chapters of the tree under `root`: split at each level-1 heading.
fn chapters(root: &Node, book: &str) -> Vec<Chapter> {
    let starts: Vec<usize> =
        (0..root.children.len()).filter(|&i| root.children[i].kind == Kind::Heading(1)).collect();
    let mut bounds = Vec::new();
    // The opening, if anything stands before the first heading, or there is none.
    let first = starts.first().copied().unwrap_or(root.children.len());
    if first > 0 || starts.is_empty() {
        bounds.push((0..first, book.to_string()));
    }
    for (i, &start) in starts.iter().enumerate() {
        let mut title = String::new();
        entry_text(&root.children[start], &mut title);
        let title = title.trim();
        let title = if title.is_empty() { book } else { title };
        bounds.push((start..starts.get(i + 1).copied().unwrap_or(root.children.len()), title.to_string()));
    }
    let mut anchors = HashMap::new();
    for (i, (range, _)) in bounds.iter().enumerate() {
        for anchor in root.children[range.clone()].iter().filter_map(|n| n.anchor.clone()) {
            anchors.entry(anchor).or_insert(i);
        }
    }
    let mut blocks = root.children.iter().cloned();
    bounds
        .into_iter()
        .enumerate()
        .map(|(i, (range, title))| {
            let mut body = Node { children: blocks.by_ref().take(range.len()).collect(), ..root_like(root) };
            // The book's contents are its nav.
            body.children.retain(|c| !matches!(c.kind, Kind::TocHere(_)));
            across(&mut body, &anchors, i);
            Chapter { title, body }
        })
        .collect()
}

/// `root` without its children.
fn root_like(root: &Node) -> Node {
    Node {
        kind: root.kind.clone(),
        text: String::new(),
        children: Vec::new(),
        anchor: None,
        lang: None,
        src: root.src.clone(),
        tags: Vec::new(),
        props: Vec::new(),
    }
}

fn xhtml(language: &str, title: &str, head: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"{language}\" lang=\"{language}\">
<head>
<meta charset=\"utf-8\"/>
<title>{}</title>
{head}</head>
<body>
{body}
</body>
</html>
",
        escape_html(title)
    )
}

/// `dcterms:modified` is fixed, so two exports of an unchanged book match.
fn content_opf(identifier: &str, title: &str, language: &str, chapters: usize, notes: bool, media: &Media) -> String {
    let mut items: String = (0..chapters)
        .map(|i| {
            format!("    <item id=\"ch{}\" href=\"text/{}\" media-type=\"application/xhtml+xml\"/>\n", i + 1, file_name(i))
        })
        .collect();
    let mut spine: String = (0..chapters).map(|i| format!("    <itemref idref=\"ch{}\"/>\n", i + 1)).collect();
    if notes {
        items.push_str(&format!(
            "    <item id=\"notes\" href=\"text/{NOTES_FILE}\" media-type=\"application/xhtml+xml\"/>\n"
        ));
        spine.push_str("    <itemref idref=\"notes\"/>\n");
    }
    for (i, p) in media.pictures.iter().enumerate() {
        let (name, mime) = (&p.name, p.mime);
        items.push_str(&format!("    <item id=\"img{}\" href=\"images/{name}\" media-type=\"{mime}\"/>\n", i + 1));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"pub-id\">
  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">
    <dc:identifier id=\"pub-id\">{identifier}</dc:identifier>
    <dc:title>{}</dc:title>
    <dc:language>{language}</dc:language>
    <meta property=\"dcterms:modified\">1980-01-01T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>
    <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>
{items}  </manifest>
  <spine>
{spine}  </spine>
</package>
",
        escape_html(title)
    )
}

/// The notes file's title.
const NOTES: &str = "Notes";

fn nav(chapters: &[Chapter], notes: bool) -> String {
    let files = chapters.iter().enumerate().map(|(i, c)| (file_name(i), c.title.as_str()));
    let items: String = files
        .chain(notes.then(|| (NOTES_FILE.to_string(), NOTES)))
        .map(|(file, title)| format!("<li><a href=\"text/{file}\">{}</a></li>\n", escape_html(title)))
        .collect();
    format!("<nav epub:type=\"toc\" id=\"toc\">\n<h1>Contents</h1>\n<ol>\n{items}</ol>\n</nav>")
}

/// The book of `e`. `mimetype` is first and stored: the format's one hard ordering rule.
pub(crate) fn build(e: &Export, tokens: &Tokens, assets: &Assets) -> Vec<u8> {
    // Only what matches the language pattern is written, so it needs no escaping.
    let language = e.language.as_deref().filter(|l| is_language(l)).unwrap_or("en");
    let title = if e.title.is_empty() { &e.stem } else { &e.title };
    // No clock and no random number: the same book keeps its identifier. The stem stands in
    // for the source path, which an `Export` does not carry.
    let hash = blake3::hash(format!("{}\0{}", e.stem, e.title).as_bytes());
    let identifier = format!("urn:emacsnext:{}", hash.to_hex());
    let chapters = chapters(&e.root, title);
    // One numbering for the book; a later reference's definition may be in an earlier chapter.
    let defined = chapters.iter().flat_map(|c| definitions(&c.body)).collect();
    let mut numbers = Notes::default();
    chapters.iter().for_each(|c| numbers.number(&c.body, &defined));
    let mut page = Page::book(numbers, Media::new(assets));
    let link = "<link rel=\"stylesheet\" type=\"text/css\" href=\"../style.css\"/>\n";
    let entry = |name: String, data: Vec<u8>| ZipEntry { name, data };
    let file = |name: &str, text: String| entry(name.to_string(), text.into_bytes());
    let mut texts = Vec::new();
    for (i, c) in chapters.iter().enumerate() {
        let name = file_name(i);
        let body = page.chapter(name.clone(), &c.body);
        texts.push(file(&format!("OEBPS/text/{name}"), xhtml(language, &c.title, link, &body)));
    }
    let notes = page.endnotes(NOTES);
    let noted = notes.is_some();
    if let Some(body) = notes {
        texts.push(file(&format!("OEBPS/text/{NOTES_FILE}"), xhtml(language, NOTES, link, &body)));
    }
    let media = page.into_media().unwrap_or_else(|| Media::new(assets));
    let opf = content_opf(&identifier, title, language, chapters.len(), noted, &media);
    let mut entries = vec![
        file("mimetype", "application/epub+zip".to_string()),
        file("META-INF/container.xml", CONTAINER.to_string()),
        file("OEBPS/content.opf", opf),
        file("OEBPS/nav.xhtml", xhtml(language, title, "", &nav(&chapters, noted))),
        file("OEBPS/style.css", stylesheet(tokens)),
    ];
    entries.extend(texts);
    entries.extend(media.pictures.iter().map(|p| entry(format!("OEBPS/images/{}", p.name), p.data.to_vec())));
    zip(&entries)
}
