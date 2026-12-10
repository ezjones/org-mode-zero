//! The export tree as HTML (and, self-closed, as EPUB's XHTML). Ported from ezwrite's page.
//!
//! Everything taken from the document is escaped; the one exception is a raw HTML block in HTML.

use crate::dump::{definitions, Notes};
use crate::from_org::is_language;
use crate::ir::{Export, Kind, LinkTo, Node, Toc};
use crate::template::{Template, Tokens};
use crate::{alt_text, Assets, Media};
use std::collections::{HashMap, HashSet};

/// The five characters that must never reach the output as themselves; what XML cannot hold at
/// all becomes U+FFFD.
pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'.. => out.push(c),
            _ => out.push('\u{FFFD}'),
        }
    }
    out
}

/// The tree as an HTML fragment, its footnotes in a section at the end; `xhtml` self-closes void
/// elements and drops raw HTML, which nothing says is well-formed.
pub fn to_html_fragment(root: &Node, xhtml: bool) -> String {
    let mut notes = Notes::default();
    notes.number(root, &definitions(root));
    let mut page = Page {
        xhtml,
        verse: false,
        headings: headings(root),
        notes,
        linked: HashSet::new(),
        media: None,
        file: String::new(),
        first: HashMap::new(),
    };
    let mut out = page.render(root);
    out.push_str(&page.footnotes());
    out.trim_end_matches('\n').to_string()
}

fn headings(root: &Node) -> Vec<&Node> {
    root.children.iter().filter(|n| matches!(n.kind, Kind::Heading(_))).collect()
}

/// A heading's title as a contents entry shows it: no marks, links or footnotes.
pub(crate) fn entry_text(n: &Node, out: &mut String) {
    match n.kind {
        Kind::Text | Kind::InlineCode => out.push_str(&n.text),
        Kind::SoftBreak | Kind::HardBreak => out.push(' '),
        Kind::Footnote => {}
        _ => n.children.iter().for_each(|c| entry_text(c, out)),
    }
}

/// The contents down to `depth`, as nested lists; nothing when no heading is that high. Lists
/// nest six deep at most.
fn contents(headings: &[&Node], depth: usize) -> String {
    let mut out = String::new();
    // The level of each list that is open, each with an open item.
    let mut open: Vec<usize> = Vec::new();
    for h in headings {
        let Kind::Heading(level) = h.kind else { continue };
        if level > depth {
            continue;
        }
        let level = level.min(6);
        while open.len() > 1 && open.last().is_some_and(|&l| l > level) {
            out.push_str("</li>\n</ul>\n");
            open.pop();
        }
        match open.last_mut() {
            Some(l) if *l >= level => {
                // The first list also takes headings higher than the one that opened it.
                *l = level;
                out.push_str("</li>\n");
            }
            _ => {
                out.push_str("\n<ul>\n");
                open.push(level);
            }
        }
        let mut title = String::new();
        entry_text(h, &mut title);
        let title = escape_html(&title);
        match &h.anchor {
            Some(anchor) => out.push_str(&format!("<li><a href=\"#{}\">{title}</a>", escape_html(anchor))),
            None => out.push_str(&format!("<li>{title}")),
        }
    }
    if open.is_empty() {
        return out;
    }
    out.push_str(&"</li>\n</ul>\n".repeat(open.len()));
    format!("<nav class=\"toc\">{out}</nav>\n")
}

/// A file link's address: an `.org` file's export is its neighbour `.html`. A colon before the
/// first `/` would be read as a scheme (`javascript:`), so such a path is marked relative.
fn file_href(path: &str) -> String {
    let stem = path.len().checked_sub(4).filter(|&at| path.get(at..).is_some_and(|e| e.eq_ignore_ascii_case(".org")));
    let path = stem.map_or_else(|| path.to_string(), |at| format!("{}.html", &path[..at]));
    if path.split('/').next().is_some_and(|first| first.contains(':')) {
        format!("./{path}")
    } else {
        path
    }
}

pub(crate) struct Page<'a> {
    xhtml: bool,
    /// Inside a verse block, where a line end is a break.
    verse: bool,
    headings: Vec<&'a Node>,
    notes: Notes<'a>,
    /// The footnote numbers whose first reference, the one a note links back to, is written.
    linked: HashSet<usize>,
    /// Set for an EPUB: its images are embedded, its notes in a file of their own.
    media: Option<Media<'a>>,
    /// The EPUB file being written, and the one each note's first reference is in.
    file: String,
    first: HashMap<usize, String>,
}

/// An EPUB's notes file, beside its chapters.
pub(crate) const NOTES_FILE: &str = "notes.xhtml";

impl<'a> Page<'a> {
    /// The pages of an EPUB, whose notes are numbered through the whole book.
    pub(crate) fn book(notes: Notes<'a>, media: Media<'a>) -> Self {
        Page {
            xhtml: true,
            verse: false,
            headings: Vec::new(),
            notes,
            linked: HashSet::new(),
            media: Some(media),
            file: String::new(),
            first: HashMap::new(),
        }
    }

    /// The XHTML of the chapter `file`, without its notes.
    pub(crate) fn chapter(&mut self, file: String, body: &'a Node) -> String {
        self.file = file;
        self.headings = headings(body);
        self.render(body).trim_end_matches('\n').to_string()
    }

    /// The body of the notes file, after every chapter; `None` without notes.
    pub(crate) fn endnotes(&mut self, title: &str) -> Option<String> {
        let notes = self.notes.in_order.clone();
        if notes.is_empty() {
            return None;
        }
        self.file = NOTES_FILE.to_string();
        let mut out = format!("<section class=\"endnotes\" epub:type=\"footnotes\">\n<h1>{title}</h1>\n<ol>\n");
        for (i, note) in notes.into_iter().enumerate() {
            let n = i + 1;
            // A note's first reference is in a chapter or in an earlier note, so it is known.
            let back = self.first.get(&n).map(|file| format!("<a href=\"{file}#fnref-{n}\">\u{21A9}</a>\n"));
            let body = self.all(&note.children);
            out.push_str(&format!("<li id=\"fn-{n}\">\n{body}{}</li>\n", back.unwrap_or_default()));
        }
        out.push_str("</ol>\n</section>");
        Some(out)
    }

    /// The images the pages written so far embed.
    pub(crate) fn into_media(self) -> Option<Media<'a>> {
        self.media
    }

    /// `<img>`; in an EPUB the embedded file, or the alt text when there is none.
    fn image(&mut self, src: &str, node: &Node) -> String {
        let name = alt_text(src);
        let mut width = node.props.iter().find(|(k, _)| k == "width").map(|(_, w)| w.as_str());
        let src = match &mut self.media {
            None => src.to_string(),
            Some(media) => {
                let Some(at) = media.add(src) else { return escape_html(name) };
                // XHTML takes a count of pixels only.
                width = width.filter(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()));
                format!("../images/{}", media.pictures[at].name)
            }
        };
        let mut attributes = format!(" src=\"{}\" alt=\"{}\"", escape_html(&src), escape_html(name));
        if let Some(width) = width {
            attributes.push_str(&format!(" width=\"{}\"", escape_html(width)));
        }
        self.void("img", &attributes)
    }

    /// `<name attributes>`, self-closed in XHTML.
    fn void(&self, name: &str, attributes: &str) -> String {
        format!("<{name}{attributes}{}>", if self.xhtml { " /" } else { "" })
    }

    fn all(&mut self, nodes: &'a [Node]) -> String {
        nodes.iter().map(|c| self.render(c)).collect()
    }

    fn wrap(&mut self, tag: &str, node: &'a Node) -> String {
        format!("<{tag}>{}</{tag}>", self.all(&node.children))
    }

    fn block(&mut self, tag: &str, node: &'a Node) -> String {
        format!("<{tag}>\n{}</{tag}>\n", self.all(&node.children))
    }

    fn render(&mut self, node: &'a Node) -> String {
        match &node.kind {
            Kind::Doc => self.all(&node.children),
            Kind::Text => escape_html(&node.text),
            // A verse keeps its line ends as written, so a break there is the element alone.
            Kind::SoftBreak | Kind::HardBreak if self.verse => self.void("br", ""),
            Kind::SoftBreak => "\n".to_string(),
            Kind::HardBreak => format!("{}\n", self.void("br", "")),
            Kind::Rule => format!("{}\n", self.void("hr", "")),
            Kind::Heading(level) => {
                let level = (*level).clamp(1, 6);
                let id = node.anchor.as_ref().map(|a| format!(" id=\"{}\"", escape_html(a))).unwrap_or_default();
                let class = if node.unnumbered() { " class=\"unnumbered\"" } else { "" };
                format!("<h{level}{id}{class}>{}</h{level}>\n", self.all(&node.children).trim())
            }
            Kind::Para => format!("<p>{}</p>\n", self.all(&node.children).trim()),
            Kind::Quote => self.block("blockquote", node),
            Kind::Center => format!("<div class=\"center\">\n{}</div>\n", self.all(&node.children)),
            Kind::Verse => {
                self.verse = true;
                let lines = self.all(&node.children);
                self.verse = false;
                format!("<p class=\"verse\">{lines}</p>\n")
            }
            Kind::Bullet => self.block("ul", node),
            Kind::Ordered => self.block("ol", node),
            Kind::Descriptive => {
                let items: String = node.children.iter().map(|item| self.described(item)).collect();
                format!("<dl>\n{items}</dl>\n")
            }
            Kind::Item => {
                // A tight item's single paragraph is unwrapped, as CommonMark does.
                let inner = match node.children.as_slice() {
                    [only] if only.kind == Kind::Para => self.all(&only.children),
                    kids => self.all(kids),
                };
                format!("<li>{}</li>\n", inner.trim())
            }
            Kind::Term => format!("<dt>{}</dt>\n", self.all(&node.children)),
            Kind::CodeBlock => {
                let class = node.lang.as_ref().map(|l| format!(" class=\"language-{}\"", escape_html(l)));
                let code = escape_html(node.text.trim_end_matches('\n'));
                format!("<pre><code{}>{code}</code></pre>\n", class.unwrap_or_default())
            }
            Kind::Example => {
                // HTML drops a line end right after `<pre>`.
                let keep = if !self.xhtml && node.text.starts_with('\n') { "\n" } else { "" };
                format!("<pre>{keep}{}</pre>\n", escape_html(node.text.trim_end_matches('\n')))
            }
            Kind::Raw(backend) if backend == "html" && !self.xhtml => node.text.clone(),
            Kind::Raw(_) => String::new(),
            Kind::Table => {
                let head = node.children.iter().take_while(|r| r.kind == Kind::Row { header: true }).count();
                let mut out = "<table>\n".to_string();
                for (tag, rows) in [("thead", &node.children[..head]), ("tbody", &node.children[head..])] {
                    if !rows.is_empty() {
                        out.push_str(&format!("<{tag}>\n{}</{tag}>\n", self.all(rows)));
                    }
                }
                out.push_str("</table>\n");
                out
            }
            Kind::Row { header } => {
                let tag = if *header { "th" } else { "td" };
                let cells: String = node.children.iter().map(|c| self.wrap(tag, c)).collect();
                format!("<tr>{cells}</tr>\n")
            }
            Kind::Cell => self.all(&node.children),
            Kind::Em => self.wrap("em", node),
            Kind::Strong => self.wrap("strong", node),
            Kind::Underline => self.wrap("u", node),
            Kind::Strike => self.wrap("del", node),
            Kind::InlineCode => format!("<code>{}</code>", escape_html(&node.text)),
            Kind::Link(to) => {
                let inner = self.all(&node.children);
                let href = match to {
                    LinkTo::Web(url) => url.clone(),
                    LinkTo::File(path) => file_href(path),
                    LinkTo::Anchor(anchor) => format!("#{anchor}"),
                    LinkTo::None => return inner,
                };
                format!("<a href=\"{}\">{inner}</a>", escape_html(&href))
            }
            Kind::Image(src) => self.image(src, node),
            Kind::Footnote => {
                let Some(&n) = self.notes.at.get(&std::ptr::from_ref(node)) else { return String::new() };
                let id = if self.linked.insert(n) {
                    self.first.insert(n, self.file.clone());
                    format!(" id=\"fnref-{n}\"")
                } else {
                    String::new()
                };
                let (file, kind) = match self.media {
                    Some(_) => (NOTES_FILE, " epub:type=\"noteref\""),
                    None => ("", ""),
                };
                format!("<sup><a href=\"{file}#fn-{n}\"{id}{kind}>{n}</a></sup>")
            }
            Kind::Figure => self.block("figure", node),
            Kind::Caption => format!("<figcaption>{}</figcaption>\n", self.all(&node.children)),
            Kind::TocHere(depth) => contents(&self.headings, *depth),
        }
    }

    /// An item of a descriptive list. A checkbox paragraph may stand before the term; it goes
    /// with the description.
    fn described(&mut self, item: &'a Node) -> String {
        let (mut term, mut rest) = (String::new(), String::new());
        for child in &item.children {
            let part = if child.kind == Kind::Term { &mut term } else { &mut rest };
            part.push_str(&self.render(child));
        }
        format!("{term}<dd>{rest}</dd>\n")
    }

    /// The notes by number. A note's own references were numbered with the rest.
    fn footnotes(&mut self) -> String {
        let notes = self.notes.in_order.clone();
        if notes.is_empty() {
            return String::new();
        }
        let mut out = "<section class=\"footnotes\">\n<ol>\n".to_string();
        for (i, note) in notes.into_iter().enumerate() {
            let n = i + 1;
            let body = self.all(&note.children);
            out.push_str(&format!("<li id=\"fn-{n}\">\n{body}<a href=\"#fnref-{n}\">\u{21A9}</a>\n</li>\n"));
        }
        out.push_str("</ol>\n</section>\n");
        out
    }
}

/// The page's stylesheet: the template's look. Every value is a number or a built-in's own text.
fn css(t: &Tokens) -> String {
    let Tokens { css_font, css_mono, size_pt, line_height, accent, max_width_em, .. } = t;
    let mut css = format!(
        ":root {{ color-scheme: light; }}
body {{ margin: 0 auto; padding: 4rem 1.5rem 6rem; max-width: {max_width_em}em; background: #ffffff; color: #1a1a1a;
  font-family: {css_font}; font-size: {size_pt}pt; line-height: {line_height}; }}
h1, h2, h3, h4, h5, h6 {{ color: {accent}; line-height: 1.25; margin: 2.5em 0 0.6em; text-align: left; }}
h1 {{ font-size: 1.6em; }}
h2 {{ font-size: 1.35em; }}
h3 {{ font-size: 1.15em; }}
.title-block {{ text-align: center; margin-bottom: 3em; }}
.title-block p {{ margin: 0.3em 0; text-indent: 0; }}
blockquote {{ margin: 1.4em 0; padding-inline-start: 1.2em; border-inline-start: 3px solid #d8d8d8; color: #444444; }}
pre {{ overflow-x: auto; padding: 0.9em 1em; background: #f5f5f5; border-radius: 6px; font-size: 0.85em; line-height: 1.5; }}
code, pre {{ font-family: {css_mono}; }}
table {{ border-collapse: collapse; margin: 1.4em 0; }}
th, td {{ border: 1px solid #d8d8d8; padding: 0.3em 0.7em; text-align: left; }}
dt {{ font-weight: bold; }}
.center {{ text-align: center; }}
.verse {{ white-space: pre-wrap; text-align: left; }}
.center p, .verse, td p {{ text-indent: 0; }}
figure {{ margin: 1.4em 0; text-align: center; }}
figcaption {{ font-size: 0.9em; font-style: italic; }}
hr {{ margin: 2.5em 0; border: none; border-top: 1px solid #d8d8d8; }}
img {{ max-width: 100%; height: auto; }}
.footnotes {{ margin-top: 3em; border-top: 1px solid #d8d8d8; font-size: 0.9em; }}
@media print {{
  body {{ padding: 0; max-width: none; }}
  h1, h2, h3 {{ break-after: avoid; }}
  p {{ orphans: 2; widows: 2; }}
}}
"
    );
    let gap = t.para_gap_em.unwrap_or(0.0);
    css.push_str(&format!("p {{ margin: 0 0 {gap}em; }}\n"));
    if let Some(indent) = t.indent_em {
        css.push_str(&format!("p + p {{ text-indent: {indent}em; }}\n"));
    }
    if t.justify {
        css.push_str("body { text-align: justify; hyphens: auto; }\n");
    }
    if t.numbered {
        css.push_str(
            "body { counter-reset: h1 h2 h3; }
h1:not(.title):not(.unnumbered) { counter-increment: h1; counter-reset: h2 h3; }
h2:not(.unnumbered) { counter-increment: h2; counter-reset: h3; }
h3:not(.unnumbered) { counter-increment: h3; }
h1:not(.title):not(.unnumbered)::before { content: counter(h1) \". \"; }
h2:not(.unnumbered)::before { content: counter(h1) \".\" counter(h2) \" \"; }
h3:not(.unnumbered)::before { content: counter(h1) \".\" counter(h2) \".\" counter(h3) \" \"; }
",
        );
    }
    css
}

/// The title, subtitle, author and date, those there are.
fn title_block(e: &Export) -> String {
    let meta = |key: &str| {
        let values = e.meta.iter().filter(|(k, v)| k == key && !v.is_empty()).map(|(_, v)| v.as_str());
        values.collect::<Vec<_>>().join(" ")
    };
    let lines = [
        ("h1", "title", e.title.clone()),
        ("p", "subtitle", meta("SUBTITLE")),
        ("p", "author", e.author.clone().unwrap_or_default()),
        ("p", "date", meta("DATE")),
    ];
    let lines: String = lines
        .into_iter()
        .filter(|(_, _, text)| !text.is_empty())
        .map(|(tag, class, text)| format!("<{tag} class=\"{class}\">{}</{tag}>\n", escape_html(&text)))
        .collect();
    if lines.is_empty() {
        lines
    } else {
        format!("<header class=\"title-block\">\n{lines}</header>\n")
    }
}

/// A whole, self-contained page: no stylesheet to lose, no font to fetch. Images stay references,
/// so the assets are not read.
pub fn html_document(e: &Export, t: &Template, _a: &Assets) -> String {
    let language = e.language.as_deref().filter(|l| is_language(l)).unwrap_or("en");
    let title = if e.title.is_empty() { &e.stem } else { &e.title };
    let depth = match e.toc {
        Toc::Default => t.tokens.toc_default,
        Toc::Off => None,
        Toc::Depth(n) => Some(n),
    };
    let toc = depth.map(|n| contents(&headings(&e.root), n)).unwrap_or_default();
    format!(
        "<!doctype html>
<html lang=\"{language}\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>{}</title>
<style>
{}</style>
</head>
<body>
{}{toc}{}
</body>
</html>
",
        escape_html(title),
        css(&t.tokens),
        title_block(e),
        to_html_fragment(&e.root, false)
    )
}
