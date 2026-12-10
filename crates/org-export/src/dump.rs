//! The text form of an export tree that Org's goldens are compared in. The format is the one
//! `tools/org-golden-export.el` writes (see its header): one line per block, two spaces per level.

use crate::ir::{Export, Kind, LinkTo, Node};
use std::collections::HashMap;

/// The title, the body and then the footnotes of `export`, every line ending in `\n`.
pub fn dump(export: &Export) -> String {
    let mut out = String::new();
    push(&mut out, 0, &line("TITLE", &collapse(&export.title)));
    let mut notes = Notes::default();
    notes.number(&export.root, &definitions(&export.root));
    blocks(&notes.numbered(&export.root).children, 0, &mut out);
    // One `FN <n> <inl>` line per footnote, as the Emacs driver writes it.
    for (i, note) in notes.in_order.iter().enumerate() {
        let mut body = String::new();
        let children: Vec<Node> = note.children.iter().map(|c| notes.numbered(c)).collect();
        blocks(&children, 0, &mut body);
        let body: Vec<&str> = body.lines().map(|l| l.strip_prefix("P ").unwrap_or(l)).collect();
        push(&mut out, 0, &line(&format!("FN {}", i + 1), &collapse(&body.join(" "))));
    }
    out
}

/// The footnote of each label that holds its definition.
pub(crate) fn definitions(root: &Node) -> HashMap<&str, &Node> {
    let mut out = HashMap::new();
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if n.kind == Kind::Footnote && !n.text.is_empty() && !n.children.is_empty() {
            out.insert(n.text.as_str(), n);
        }
        stack.extend(&n.children);
    }
    out
}

/// Org's footnote numbers: in order of first reference, a definition's own references counted
/// where the definition is first referred to.
#[derive(Default)]
pub(crate) struct Notes<'a> {
    labels: HashMap<&'a str, usize>,
    /// The number of every `Footnote` node that is written.
    pub(crate) at: HashMap<*const Node, usize>,
    pub(crate) in_order: Vec<&'a Node>,
}

impl<'a> Notes<'a> {
    pub(crate) fn number(&mut self, n: &'a Node, definitions: &HashMap<&str, &'a Node>) {
        if n.kind != Kind::Footnote {
            n.children.iter().for_each(|c| self.number(c, definitions));
            return;
        }
        if let Some(&number) = self.labels.get(n.text.as_str()) {
            self.at.insert(n, number);
            return;
        }
        let note = definitions.get(n.text.as_str()).copied().unwrap_or(n);
        self.in_order.push(note);
        let number = self.in_order.len();
        self.at.insert(n, number);
        if !n.text.is_empty() {
            self.labels.insert(&n.text, number);
        }
        note.children.iter().for_each(|c| self.number(c, definitions));
    }

    /// A copy of `n` in which a footnote's text is its number and it has no children.
    fn numbered(&self, n: &Node) -> Node {
        let number = self.at.get(&std::ptr::from_ref(n));
        let children = n.children.iter();
        Node {
            kind: n.kind.clone(),
            text: number.map_or_else(|| n.text.clone(), usize::to_string),
            // A definition is written apart, not at its reference.
            children: if number.is_some() { Vec::new() } else { children.map(|c| self.numbered(c)).collect() },
            anchor: n.anchor.clone(),
            lang: n.lang.clone(),
            src: n.src.clone(),
            tags: n.tags.clone(),
            props: n.props.clone(),
        }
    }
}

fn push(out: &mut String, depth: usize, text: &str) {
    for _ in 0..depth {
        out.push_str("  ");
    }
    out.push_str(text);
    out.push('\n');
}

/// `TAG text`, or the tag alone when there is no text.
fn line(tag: &str, text: &str) -> String {
    if text.is_empty() {
        tag.to_string()
    } else {
        format!("{tag} {text}")
    }
}

/// Runs of blanks and newlines become one space, none at the ends. Only these four: a no-break or
/// ideographic space is text.
fn collapse(s: &str) -> String {
    let words = s.split([' ', '\t', '\n', '\r']).filter(|w| !w.is_empty());
    words.collect::<Vec<_>>().join(" ")
}

/// The inline nodes as written, blanks untouched.
fn raw_inline(nodes: &[Node], out: &mut String) {
    for n in nodes {
        let (open, close) = match &n.kind {
            Kind::Strong => ("[b:".to_string(), "]"),
            Kind::Em => ("[i:".to_string(), "]"),
            Kind::Underline => ("[u:".to_string(), "]"),
            Kind::Strike => ("[s:".to_string(), "]"),
            Kind::Link(to) => match to {
                LinkTo::Web(url) => (format!("[a web:{url}|"), "]"),
                LinkTo::File(path) => (format!("[a file:{path}|"), "]"),
                LinkTo::Anchor(anchor) => (format!("[a #{anchor}|"), "]"),
                LinkTo::None => (String::new(), ""),
            },
            Kind::InlineCode => ("[c:".to_string(), "]"),
            Kind::Image(src) => (format!("[img {src}"), "]"),
            // `Notes::numbered` made the text the number.
            Kind::Footnote => (format!("[fn {}", n.text), "]"),
            Kind::SoftBreak => ("\n".to_string(), ""),
            Kind::HardBreak => ("[br]".to_string(), ""),
            _ => (String::new(), ""),
        };
        out.push_str(&open);
        // An image's description is not written; a footnote's text is already its number.
        if !matches!(n.kind, Kind::Image(_) | Kind::Footnote) {
            out.push_str(&n.text);
            raw_inline(&n.children, out);
        }
        out.push_str(close);
    }
}

fn inline(nodes: &[Node]) -> String {
    let mut out = String::new();
    raw_inline(nodes, &mut out);
    collapse(&out)
}

/// Code, example and raw text on one line.
fn one_line(s: &str) -> String {
    s.replace('\n', "⏎")
}

fn blocks(nodes: &[Node], depth: usize, out: &mut String) {
    for n in nodes {
        block(n, depth, out);
    }
}

/// A line of its own, then the children indented.
fn container(tag: &str, n: &Node, depth: usize, out: &mut String) {
    push(out, depth, tag);
    blocks(&n.children, depth + 1, out);
}

fn block(n: &Node, depth: usize, out: &mut String) {
    match &n.kind {
        Kind::Doc => blocks(&n.children, depth, out),
        Kind::Para => {
            let text = inline(&n.children);
            if !text.is_empty() {
                push(out, depth, &line("P", &text));
            }
        }
        Kind::Heading(level) => push(out, depth, &line(&format!("H{level}"), &inline(&n.children))),
        Kind::Quote => container("QUOTE", n, depth, out),
        Kind::Center => container("CENTER", n, depth, out),
        Kind::Verse => {
            let mut text = String::new();
            raw_inline(&n.children, &mut text);
            push(out, depth, &format!("VERSE {}", one_line(text.trim_end_matches('\n'))));
        }
        Kind::Bullet => container("UL", n, depth, out),
        Kind::Ordered => container("OL", n, depth, out),
        Kind::Descriptive => container("DL", n, depth, out),
        Kind::Item => item(n, depth, out),
        Kind::Term => push(out, depth, &line("DT", &inline(&n.children))),
        Kind::CodeBlock => {
            let lang = n.lang.as_deref().unwrap_or("-");
            push(out, depth, &format!("CODE {lang} {}", one_line(&n.text)));
        }
        Kind::Example => push(out, depth, &format!("EXAMPLE {}", one_line(&n.text))),
        Kind::Rule => push(out, depth, "HR"),
        // Only the backends Org's dump keeps; the others are for formats we do not write.
        Kind::Raw(backend) => {
            let backend = backend.to_ascii_lowercase();
            if matches!(backend.as_str(), "html" | "md" | "markdown") {
                let end = if n.text.ends_with('\n') { "" } else { "\n" };
                push(out, depth, &format!("RAW {backend} {}", one_line(&format!("{}{end}", n.text))));
            }
        }
        Kind::Table => container("TABLE", n, depth, out),
        Kind::Row { header } => container(if *header { "TR head" } else { "TR body" }, n, depth, out),
        Kind::Cell => push(out, depth, &line("TD", &inline(&n.children))),
        Kind::Figure => blocks(&n.children, depth, out),
        Kind::Caption | Kind::TocHere(_) => {}
        // An inline node where a block belongs is still written, so that it cannot vanish.
        Kind::Em
        | Kind::Strong
        | Kind::Underline
        | Kind::Strike
        | Kind::InlineCode
        | Kind::Link(_)
        | Kind::Image(_)
        | Kind::Text
        | Kind::SoftBreak
        | Kind::HardBreak
        | Kind::Footnote => push(out, depth, &line("P", &inline(std::slice::from_ref(n)))),
    }
}

/// `LI`, with the item's first paragraph on the same line unless the item has a term.
fn item(n: &Node, depth: usize, out: &mut String) {
    let (head, rest) = match n.children.split_first() {
        Some((first, rest)) if first.kind == Kind::Para => (inline(&first.children), rest),
        _ => (String::new(), n.children.as_slice()),
    };
    push(out, depth, &line("LI", &head));
    blocks(rest, depth + 1, out);
}
