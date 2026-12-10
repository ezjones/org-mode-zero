//! The export tree as a .docx: WordprocessingML, a flat list of paragraphs of runs and tables.
//! Ported from ezwrite. The look is the template's tokens. A subset: headings, paragraphs,
//! marks, quotes, lists, verse, code, tables, captions, scene breaks; anything else becomes its
//! own text in an ordinary paragraph. Footnotes are Word's; images are those `Assets` holds.

use crate::dump::{definitions, Notes};
use crate::html::escape_html;
use crate::ir::{Kind, LinkTo, Node};
use crate::template::Tokens;
use crate::zip::{zip, ZipEntry};
use crate::{alt_text, Assets, Media};
use std::collections::{BTreeSet, HashSet};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Marks {
    bold: bool,
    italic: bool,
    mono: bool,
    underline: bool,
    strike: bool,
}

struct Run {
    text: String,
    marks: Marks,
    /// A run written as it is, a note reference or a drawing: never merged, never blank.
    xml: Option<String>,
}

struct Para {
    style: String,
    runs: Vec<Run>,
}

enum Block {
    Para(Para),
    /// Each row: whether it is a header row, and its cells.
    Table(Vec<(bool, Vec<Vec<Run>>)>),
}

const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";

/// The namespaces of a part that holds text, drawings included.
const PART_NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";

const RELATIONSHIP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The page inside its margins (9360 by 12960 twips), in EMU.
const TEXT_WIDTH: f64 = 5_943_600.0;
const TEXT_HEIGHT: f64 = 8_229_600.0;
const EMU_PER_PIXEL: f64 = 9525.0;

/// What the walk of the tree gathers beside its paragraphs.
struct Parts<'a> {
    notes: Notes<'a>,
    media: Media<'a>,
    /// The pictures the part being written uses.
    used: BTreeSet<usize>,
    /// Drawing ids, unique across the parts.
    drawings: usize,
    /// The notes that have their `w:footnoteReference`.
    referred: HashSet<usize>,
    in_note: bool,
}

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>
"#;

fn content_types(media: &Media, notes: bool) -> String {
    let mut images = String::new();
    let mut seen = BTreeSet::new();
    for p in &media.pictures {
        if seen.insert(p.extension) {
            images.push_str(&format!("<Default Extension=\"{}\" ContentType=\"{}\"/>\n", p.extension, p.mime));
        }
    }
    let part = |name: &str, kind: &str| {
        format!("<Override PartName=\"/word/{name}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml\"/>\n")
    };
    let mut parts = part("document", "document.main") + &part("styles", "styles");
    if notes {
        parts.push_str(&part("footnotes", "footnotes"));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>
<Default Extension=\"xml\" ContentType=\"application/xml\"/>
{images}{parts}</Types>
"
    )
}

fn relationship(id: &str, kind: &str, target: &str) -> String {
    format!("<Relationship Id=\"{id}\" Type=\"{RELATIONSHIP}/{kind}\" Target=\"{target}\"/>\n")
}

/// A part's relationships: `fixed`, then the pictures it uses.
fn rels(fixed: String, used: &BTreeSet<usize>, media: &Media) -> String {
    let images: String =
        used.iter().map(|&i| relationship(&format!("rIdImg{}", i + 1), "image", &format!("media/{}", media.pictures[i].name))).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">
{fixed}{images}</Relationships>
"
    )
}

/// The first family of a CSS stack.
fn first_family(stack: &str) -> &str {
    stack.split(',').next().unwrap_or(stack).trim().trim_matches('"')
}

/// A paragraph style based on Normal.
fn style(id: &str, name: &str, ppr: &str, rpr: &str) -> String {
    format!(
        "<w:style w:type=\"paragraph\" w:styleId=\"{id}\">
<w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/>
<w:pPr>{ppr}</w:pPr>
<w:rPr>{rpr}</w:rPr>
</w:style>\n"
    )
}

/// The styles in the template's font, size, line height, indent and justification. Sizes are
/// half-points, line heights 240ths of a line, indents twips.
fn styles_xml(t: &Tokens) -> String {
    let font = escape_html(t.font);
    let mono = escape_html(first_family(t.css_mono));
    let size = (t.size_pt * 2.0).round() as u32;
    let line = (t.line_height * 240.0).round() as u32;
    let indent = (t.indent_em.unwrap_or(0.0) * t.size_pt * 20.0).round() as u32;
    let jc = if t.justify { "<w:jc w:val=\"both\"/>" } else { "" };
    let flush = "<w:ind w:firstLine=\"0\"/>";
    let left = "<w:jc w:val=\"left\"/>";
    let mut styles = String::new();
    for (level, half_points) in [(1, 32), (2, 28), (3, 26), (4, 24), (5, 24), (6, 24)] {
        styles.push_str(&style(
            &format!("Heading{level}"),
            &format!("heading {level}"),
            &format!("<w:keepNext/><w:spacing w:before=\"480\" w:after=\"240\" w:line=\"240\" w:lineRule=\"auto\"/>{flush}{left}"),
            &format!("<w:b/><w:sz w:val=\"{half_points}\"/>"),
        ));
    }
    styles.push_str(&style("Quote", "Quote", "<w:ind w:left=\"720\" w:right=\"720\" w:firstLine=\"0\"/>", "<w:i/>"));
    styles.push_str(&style("ListParagraph", "List Paragraph", "<w:ind w:left=\"720\" w:firstLine=\"0\"/>", ""));
    styles.push_str(&style("Verse", "Verse", &format!("<w:ind w:left=\"720\" w:firstLine=\"0\"/>{left}"), ""));
    let code_font = format!("<w:rFonts w:ascii=\"{mono}\" w:hAnsi=\"{mono}\"/>");
    styles.push_str(&format!(
        "<w:style w:type=\"character\" w:styleId=\"CodeChar\"><w:name w:val=\"Code Char\"/><w:rPr>{code_font}</w:rPr></w:style>\n"
    ));
    let single = "<w:spacing w:line=\"240\" w:lineRule=\"auto\"/>";
    styles.push_str(&style("Code", "Code", &format!("{single}{flush}{left}"), &code_font));
    styles.push_str(&style("TableCell", "Table Cell", &format!("{single}{flush}{left}"), ""));
    styles.push_str(&style("Caption", "caption", &format!("{flush}<w:jc w:val=\"center\"/>"), "<w:i/>"));
    styles.push_str(&style("FootnoteText", "footnote text", &format!("{single}{flush}{left}"), "<w:sz w:val=\"18\"/>"));
    styles.push_str(
        "<w:style w:type=\"character\" w:styleId=\"FootnoteReference\"><w:name w:val=\"footnote reference\"/><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr></w:style>\n",
    );
    let around = format!("<w:spacing w:before=\"240\" w:after=\"240\" w:line=\"{line}\" w:lineRule=\"auto\"/>");
    styles.push_str(&style("SceneBreak", "Scene Break", &format!("{around}{flush}<w:jc w:val=\"center\"/>"), ""));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<w:styles {NS}>
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"{font}\" w:hAnsi=\"{font}\"/><w:sz w:val=\"{size}\"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\">
<w:name w:val=\"Normal\"/>
<w:pPr><w:spacing w:line=\"{line}\" w:lineRule=\"auto\"/><w:ind w:firstLine=\"{indent}\"/>{jc}</w:pPr>
</w:style>
{styles}</w:styles>
"
    )
}

fn plain_run(text: String, marks: Marks) -> Run {
    Run { text, marks, xml: None }
}

fn xml_run(xml: String) -> Run {
    Run { text: String::new(), marks: Marks::default(), xml: Some(xml) }
}

/// A reference to note `n`. Word wants one `w:footnoteReference` a note and none inside a note,
/// so any other reference is its number, raised.
fn note_ref(n: usize, cx: &mut Parts, out: &mut Vec<Run>) {
    if cx.in_note || !cx.referred.insert(n) {
        out.push(xml_run(format!("<w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:t>{n}</w:t></w:r>")));
        return;
    }
    out.push(xml_run(format!(
        "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteReference w:id=\"{n}\"/></w:r>"
    )));
    // A note cited only by a note is referred to here, after it, or Word would not show it.
    nested(n, cx, out);
}

fn nested(n: usize, cx: &mut Parts, out: &mut Vec<Run>) {
    let Some(&note) = cx.notes.in_order.get(n - 1) else { return };
    let mut stack: Vec<&Node> = note.children.iter().rev().collect();
    while let Some(node) = stack.pop() {
        if node.kind != Kind::Footnote {
            stack.extend(node.children.iter().rev());
        } else if let Some(&m) = cx.notes.at.get(&std::ptr::from_ref(node)) {
            if !cx.referred.contains(&m) {
                note_ref(m, cx, out);
            }
        }
    }
}

/// A `:width` as a length in EMU.
fn length(width: &str) -> Option<f64> {
    let digits = width.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(width.len());
    let (number, unit) = width.split_at(digits);
    let unit = match unit {
        "" | "px" => EMU_PER_PIXEL,
        "pt" => 12_700.0,
        "in" => 914_400.0,
        "cm" => 360_000.0,
        "mm" => 36_000.0,
        "%" => TEXT_WIDTH / 100.0,
        _ => return None,
    };
    number.parse::<f64>().ok().map(|n| n * unit).filter(|&n| n >= 1.0)
}

/// The image `node` as an inline drawing, or its alt text.
fn image(src: &str, node: &Node, marks: Marks, cx: &mut Parts, out: &mut Vec<Run>) {
    let Some(at) = cx.media.add(src) else {
        return push(out, alt_text(src), marks);
    };
    cx.used.insert(at);
    cx.drawings += 1;
    let p = &cx.media.pictures[at];
    // A raster at its pixel size; a vector image at its `:width`, else across the text.
    let width = if p.svg {
        let asked = node.props.iter().find(|(k, _)| k == "width").and_then(|(_, w)| length(w));
        asked.unwrap_or(TEXT_WIDTH)
    } else {
        p.width * EMU_PER_PIXEL
    };
    let height = width * p.height / p.width.max(1.0);
    let fit = (TEXT_WIDTH / width).min(TEXT_HEIGHT / height).min(1.0);
    let (wide, cy) = (((width * fit).round() as u64).max(1), ((height * fit).round() as u64).max(1));
    let (id, name, alt) = (cx.drawings, &p.name, escape_html(alt_text(src)));
    let relation = at + 1;
    out.push(xml_run(format!(
        "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{wide}\" cy=\"{cy}\"/>\
<wp:docPr id=\"{id}\" name=\"Picture {id}\" descr=\"{alt}\"/><a:graphic>\
<a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic>\
<pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"{name}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"rIdImg{relation}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{wide}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
    )));
}

/// Appends a run, merging into the previous one when the marks match.
fn push(out: &mut Vec<Run>, text: &str, marks: Marks) {
    if text.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(last) if last.marks == marks && last.xml.is_none() => last.text.push_str(text),
        _ => out.push(plain_run(text.to_string(), marks)),
    }
}

/// `verse`: a line end is a break, not a space.
fn runs_of(nodes: &[Node], marks: Marks, verse: bool, cx: &mut Parts, out: &mut Vec<Run>) {
    for n in nodes {
        let inner = match &n.kind {
            Kind::Footnote => {
                if let Some(&number) = cx.notes.at.get(&std::ptr::from_ref(n)) {
                    note_ref(number, cx, out);
                }
                continue;
            }
            Kind::Image(src) => {
                image(src, n, marks, cx, out);
                continue;
            }
            Kind::Text => {
                push(out, &n.text, marks);
                continue;
            }
            Kind::InlineCode => {
                push(out, &n.text, Marks { mono: true, ..marks });
                continue;
            }
            Kind::SoftBreak => {
                push(out, if verse { "\n" } else { " " }, marks);
                continue;
            }
            Kind::HardBreak => {
                push(out, "\n", marks);
                continue;
            }
            Kind::Em => Marks { italic: true, ..marks },
            Kind::Strong => Marks { bold: true, ..marks },
            Kind::Underline => Marks { underline: true, ..marks },
            Kind::Strike => Marks { strike: true, ..marks },
            Kind::Link(to) if *to != LinkTo::None => Marks { underline: true, ..marks },
            _ => marks,
        };
        runs_of(&n.children, inner, verse, cx, out);
    }
}

fn inline_runs(nodes: &[Node], marks: Marks, cx: &mut Parts) -> Vec<Run> {
    let mut runs = Vec::new();
    runs_of(nodes, marks, false, cx, &mut runs);
    if let Some(first) = runs.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = runs.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    runs
}

fn is_inline(n: &Node) -> bool {
    use Kind::{Em, Footnote, HardBreak, Image, InlineCode, Link, SoftBreak, Strike, Strong, Text, Underline};
    matches!(n.kind, Text | SoftBreak | HardBreak | Em | Strong | Underline | Strike | InlineCode | Link(_) | Image(_) | Footnote)
}

fn para(out: &mut Vec<Block>, style: &str, runs: Vec<Run>) {
    if runs.iter().any(|r| r.xml.is_some() || !r.text.trim().is_empty()) {
        out.push(Block::Para(Para { style: style.to_string(), runs }));
    }
}

/// A container's children: each run of inline ones is a paragraph.
fn container(nodes: &[Node], style: &str, cx: &mut Parts, out: &mut Vec<Block>) {
    let mut rest = nodes;
    while let Some(first) = rest.first() {
        let inline = rest.iter().take_while(|n| is_inline(n)).count();
        if inline == 0 {
            block(first, style, cx, out);
        } else {
            para(out, style, inline_runs(&rest[..inline], Marks::default(), cx));
        }
        rest = &rest[inline.max(1)..];
    }
}

/// Flattens a block into paragraphs and tables: Word's body has no nesting to keep.
fn block(node: &Node, style: &str, cx: &mut Parts, out: &mut Vec<Block>) {
    match &node.kind {
        Kind::Heading(level) => {
            let runs = inline_runs(&node.children, Marks::default(), cx);
            para(out, &format!("Heading{}", (*level).clamp(1, 6)), runs);
        }
        Kind::Para => container(&node.children, style, cx, out),
        Kind::Quote => container(&node.children, "Quote", cx, out),
        Kind::Bullet | Kind::Ordered | Kind::Descriptive => container(&node.children, "ListParagraph", cx, out),
        Kind::Term => para(out, style, inline_runs(&node.children, Marks { bold: true, ..Marks::default() }, cx)),
        Kind::Caption => para(out, "Caption", inline_runs(&node.children, Marks::default(), cx)),
        Kind::Verse => {
            // Its blanks are as written; only the last line end goes.
            let mut runs = Vec::new();
            runs_of(&node.children, Marks::default(), true, cx, &mut runs);
            if let Some(last) = runs.last_mut() {
                last.text.truncate(last.text.trim_end_matches('\n').len());
            }
            para(out, "Verse", runs);
        }
        Kind::CodeBlock | Kind::Example => {
            let text = node.text.trim_end_matches('\n').to_string();
            para(out, "Code", vec![plain_run(text, Marks { mono: true, ..Marks::default() })]);
        }
        // A rule is a scene break, set as a centred `* * *`, not a line across the page.
        Kind::Rule => para(out, "SceneBreak", vec![plain_run("* * *".to_string(), Marks::default())]),
        Kind::Table => {
            let rows = node.children.iter().map(|row| {
                let header = row.kind == Kind::Row { header: true };
                let marks = Marks { bold: header, ..Marks::default() };
                (header, row.children.iter().map(|cell| inline_runs(&cell.children, marks, cx)).collect())
            });
            out.push(Block::Table(rows.collect()));
        }
        // A raw block is another backend's; a contents list is the word processor's to make.
        Kind::Raw(_) | Kind::TocHere(_) => {}
        _ => container(&node.children, style, cx, out),
    }
}

fn run_xml(run: &Run) -> String {
    if let Some(xml) = &run.xml {
        return xml.clone();
    }
    let Marks { bold, italic, mono, underline, strike } = run.marks;
    let mut props = String::new();
    // The schema fixes this order.
    if mono {
        props.push_str("<w:rStyle w:val=\"CodeChar\"/>");
    }
    for (on, element) in [(bold, "<w:b/>"), (italic, "<w:i/>"), (strike, "<w:strike/>"), (underline, "<w:u w:val=\"single\"/>")] {
        if on {
            props.push_str(element);
        }
    }
    let rpr = if props.is_empty() { String::new() } else { format!("<w:rPr>{props}</w:rPr>") };
    // xml:space="preserve", or Word eats the space between two runs.
    let lines: Vec<String> =
        run.text.split('\n').map(|l| format!("<w:t xml:space=\"preserve\">{}</w:t>", escape_html(l))).collect();
    format!("<w:r>{rpr}{}</w:r>", lines.join("<w:br/>"))
}

fn para_xml(style: &str, runs: &[Run]) -> String {
    let style = if style == "Normal" { String::new() } else { format!("<w:pPr><w:pStyle w:val=\"{style}\"/></w:pPr>") };
    format!("<w:p>{style}{}</w:p>", runs.iter().map(run_xml).collect::<String>())
}

fn table_xml(rows: &[(bool, Vec<Vec<Run>>)]) -> String {
    let columns = rows.iter().map(|(_, cells)| cells.len()).max().unwrap_or(0);
    if columns == 0 {
        return String::new();
    }
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
        .iter()
        .map(|side| format!("<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>"))
        .collect();
    let mut out = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblBorders>{borders}</w:tblBorders></w:tblPr><w:tblGrid>{}</w:tblGrid>",
        "<w:gridCol/>".repeat(columns)
    );
    for (header, cells) in rows {
        out.push_str(if *header { "<w:tr><w:trPr><w:tblHeader/></w:trPr>" } else { "<w:tr>" });
        for i in 0..columns {
            // A cell holds a paragraph even when it is empty.
            let runs = cells.get(i).map_or(&[][..], Vec::as_slice);
            out.push_str(&format!("<w:tc>{}</w:tc>", para_xml("TableCell", runs)));
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
    out
}

fn blocks_xml(blocks: &[Block]) -> String {
    let body: Vec<String> = blocks
        .iter()
        .map(|b| match b {
            Block::Para(p) => para_xml(&p.style, &p.runs),
            Block::Table(rows) => table_xml(rows),
        })
        .collect();
    body.join("\n")
}

fn document_xml(root: &Node, cx: &mut Parts) -> String {
    let mut blocks = Vec::new();
    block(root, "Normal", cx, &mut blocks);
    let body = blocks_xml(&blocks);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<w:document {PART_NS}>
<w:body>
{body}
<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr>
</w:body>
</w:document>
"
    )
}

/// Word's two separator notes, then the notes by number, each opening with its own number.
fn footnotes_xml(cx: &mut Parts) -> String {
    cx.in_note = true;
    let mut notes = String::new();
    for (i, note) in cx.notes.in_order.clone().into_iter().enumerate() {
        let mut blocks = Vec::new();
        container(&note.children, "FootnoteText", cx, &mut blocks);
        let empty = || Block::Para(Para { style: "FootnoteText".to_string(), runs: Vec::new() });
        if !matches!(blocks.first(), Some(Block::Para(_))) {
            blocks.insert(0, empty());
        }
        // A note, as a cell, ends in a paragraph.
        if matches!(blocks.last(), Some(Block::Table(_))) {
            blocks.push(empty());
        }
        if let Some(Block::Para(first)) = blocks.first_mut() {
            let own = "<w:r><w:rPr><w:rStyle w:val=\"FootnoteReference\"/></w:rPr><w:footnoteRef/></w:r>";
            first.runs.insert(0, plain_run(" ".to_string(), Marks::default()));
            first.runs.insert(0, xml_run(own.to_string()));
        }
        notes.push_str(&format!("<w:footnote w:id=\"{}\">{}</w:footnote>\n", i + 1, blocks_xml(&blocks)));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>
<w:footnotes {PART_NS}>
<w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>
<w:footnote w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:footnote>
{notes}</w:footnotes>
"
    )
}

/// The .docx of the tree under `root`.
pub(crate) fn build(root: &Node, tokens: &Tokens, assets: &Assets) -> Vec<u8> {
    let mut notes = Notes::default();
    notes.number(root, &definitions(root));
    let mut cx = Parts {
        notes,
        media: Media::new(assets),
        used: BTreeSet::new(),
        drawings: 0,
        referred: HashSet::new(),
        in_note: false,
    };
    let document = document_xml(root, &mut cx);
    let in_document = std::mem::take(&mut cx.used);
    let footnotes = (!cx.notes.in_order.is_empty()).then(|| footnotes_xml(&mut cx));
    let mut fixed = relationship("rId1", "styles", "styles.xml");
    if footnotes.is_some() {
        fixed.push_str(&relationship("rId2", "footnotes", "footnotes.xml"));
    }
    let e = |name: &str, text: String| ZipEntry { name: name.to_string(), data: text.into_bytes() };
    let mut entries = vec![
        e("[Content_Types].xml", content_types(&cx.media, footnotes.is_some())),
        e("_rels/.rels", ROOT_RELS.to_string()),
        e("word/_rels/document.xml.rels", rels(fixed, &in_document, &cx.media)),
        e("word/styles.xml", styles_xml(tokens)),
        e("word/document.xml", document),
    ];
    if let Some(footnotes) = footnotes {
        entries.push(e("word/footnotes.xml", footnotes));
        if !cx.used.is_empty() {
            entries.push(e("word/_rels/footnotes.xml.rels", rels(String::new(), &cx.used, &cx.media)));
        }
    }
    let media = cx.media.pictures.iter();
    entries.extend(media.map(|p| ZipEntry { name: format!("word/media/{}", p.name), data: p.data.to_vec() }));
    zip(&entries)
}
