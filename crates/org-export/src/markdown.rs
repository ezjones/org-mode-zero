//! The export tree as CommonMark, with GFM pipe tables, strikethrough and footnotes.
//!
//! Every block is rendered to a string of its own, without a final line end; a container puts
//! its prefix on each line, and blocks are set apart by a blank line. Everything taken from the
//! document is escaped; the one exception is a raw Markdown block.

use crate::dump::{definitions, Notes};
use crate::ir::{Export, Kind, LinkTo, Node};

/// The body and then the footnote definitions of `e`; no title block.
pub(crate) fn document(e: &Export) -> String {
    let mut notes = Notes::default();
    notes.number(&e.root, &definitions(&e.root));
    let headings = e.root.children.iter().filter(|n| matches!(n.kind, Kind::Heading(_))).collect();
    let mut page = Page { headings, notes };
    let mut parts = vec![page.block(&e.root, false)];
    for (i, note) in page.notes.in_order.clone().into_iter().enumerate() {
        let body = indented(&page.blocks(&note.children), 4);
        let mark = format!("[^{}]: {}", i + 1, body.trim_start_matches(' '));
        parts.push(mark.trim_end_matches(' ').to_string());
    }
    parts.retain(|p| !p.is_empty());
    let mut out = parts.join("\n\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// `text` with `width` blanks before every line that is not empty.
fn indented(text: &str, width: usize) -> String {
    let pad = " ".repeat(width);
    let lines = text.split('\n').map(|l| if l.is_empty() { String::new() } else { format!("{pad}{l}") });
    lines.collect::<Vec<_>>().join("\n")
}

fn quoted(text: &str) -> String {
    let lines = text.split('\n').map(|l| if l.is_empty() { ">".to_string() } else { format!("> {l}") });
    lines.collect::<Vec<_>>().join("\n")
}

fn longest_backticks(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

fn fenced(text: &str, lang: &str) -> String {
    let body = text.trim_end_matches('\n');
    let fence = "`".repeat((longest_backticks(body) + 1).max(3));
    // A backtick fence's info string holds no backtick.
    let lang: String = lang.chars().filter(|&c| c != '`' && !c.is_whitespace()).collect();
    let end = if body.is_empty() { "" } else { "\n" };
    format!("{fence}{lang}\n{body}{end}{fence}")
}

/// A file link's address: an `.org` file's export is its neighbour `.md`. A colon before the
/// first `/` would be read as a scheme (`javascript:`), so such a path is marked relative.
fn file_href(path: &str) -> String {
    let stem = path.len().checked_sub(4).filter(|&at| path.get(at..).is_some_and(|e| e.eq_ignore_ascii_case(".org")));
    let path = stem.map_or_else(|| path.to_string(), |at| format!("{}.md", &path[..at]));
    if path.split('/').next().is_some_and(|first| first.contains(':')) {
        format!("./{path}")
    } else {
        path
    }
}

/// `url` as a link destination that a reader takes for exactly this address.
fn destination(url: &str, cell: bool) -> String {
    let angled = url.chars().any(|c| c.is_whitespace() || c.is_control() || "()<>".contains(c));
    let mut out = String::new();
    for (i, c) in url.char_indices() {
        match c {
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '\\' => out.push_str("%5C"),
            '|' if cell => out.push_str("%7C"),
            // What could be read as an entity (`&colon;`) stays an ampersand.
            '&' if url[i + 1..].starts_with(|n: char| n == '#' || n.is_ascii_alphanumeric()) && url[i..].contains(';') => {
                out.push_str("\\&");
            }
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            c => out.push(c),
        }
    }
    if angled {
        format!("<{out}>")
    } else {
        out
    }
}

/// Where inline content stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Within {
    Para,
    /// Every line end is a break, and indentation is kept.
    Verse,
    /// A heading: one line.
    Line,
    /// A table cell: one line, no bare `|`.
    Cell,
}

/// A run of inline content. Line ends wait until something follows them, so that none ends a
/// block.
struct Inline {
    out: String,
    within: Within,
    hard: usize,
    soft: bool,
    /// A footnote reference was just written.
    after_note: bool,
}

impl Inline {
    fn new(within: Within) -> Inline {
        Inline { out: String::new(), within, hard: 0, soft: false, after_note: false }
    }

    fn line_end(&mut self, hard: bool) {
        match self.within {
            Within::Line | Within::Cell => self.soft = true,
            Within::Verse => self.hard += 1,
            Within::Para if hard => self.hard += 1,
            Within::Para => self.soft = true,
        }
    }

    /// Writes the line ends that are waiting.
    fn flush(&mut self) {
        let (hard, soft) = (std::mem::take(&mut self.hard), std::mem::take(&mut self.soft));
        if matches!(self.within, Within::Line | Within::Cell) {
            if soft && !self.out.is_empty() && !self.out.ends_with(' ') {
                self.out.push(' ');
            }
        } else if hard > 0 {
            self.out.push_str(&"\\\n".repeat(hard));
            self.after_note = false;
        } else if soft && !self.out.is_empty() && !self.out.ends_with('\n') {
            // Blanks before a line end would make it a break.
            self.out.truncate(self.out.trim_end_matches([' ', '\t']).len());
            self.out.push('\n');
            self.after_note = false;
        }
    }

    /// Markup of the renderer's own.
    fn mark(&mut self, markup: &str) {
        self.flush();
        self.out.push_str(markup);
        self.after_note = false;
    }

    /// The `[` of a link or a reference: a `!` before it would make an image.
    fn bracket(&mut self, markup: &str) {
        self.flush();
        if self.out.ends_with('!') {
            self.out.pop();
            self.out.push_str("\\!");
        }
        self.mark(markup);
    }

    /// Nothing but blanks since the last line end.
    fn at_line_start(&self) -> bool {
        let before = self.out.trim_end_matches(|c: char| c != '\n' && c.is_whitespace());
        before.is_empty() || before.ends_with('\n')
    }

    /// Only digits since the line began: a `.` or `)` now would number a list.
    fn after_number(&self) -> bool {
        let before = self.out.trim_end_matches(|c: char| c.is_ascii_digit());
        if before.len() == self.out.len() {
            return false;
        }
        let before = before.trim_end_matches(|c: char| c != '\n' && c.is_whitespace());
        before.is_empty() || before.ends_with('\n')
    }

    /// The document's own text, escaped.
    fn text(&mut self, text: &str) {
        for c in text.chars() {
            if c == '\n' {
                self.line_end(false);
                continue;
            }
            self.flush();
            let c = match c {
                '\0' => '\u{FFFD}',
                '\r' => ' ',
                c => c,
            };
            if matches!(c, ' ' | '\t') && self.at_line_start() {
                // Dropped, as four would make a code block; a verse keeps its own as no-break spaces.
                if self.within == Within::Verse {
                    self.out.push('\u{A0}');
                }
                continue;
            }
            let escape = match c {
                '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '~' | '&' => true,
                '#' | '+' | '-' | '=' | ':' => self.at_line_start() || (c == ':' && self.after_note),
                '.' | ')' => self.after_number(),
                '(' => self.after_note,
                _ => false,
            };
            if escape {
                self.out.push('\\');
            }
            self.out.push(c);
            self.after_note = false;
        }
    }

    fn code(&mut self, code: &str) {
        if code.is_empty() {
            return;
        }
        // A line end in a span is a blank, and a new line could open a block.
        let mut code = code.replace(['\n', '\r'], " ");
        if self.within == Within::Cell {
            code = code.replace('|', "\\|");
        }
        let fence = "`".repeat(longest_backticks(&code) + 1);
        // A reader takes one blank off each side when both have one.
        let blanks = code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty();
        let pad = if blanks || code.starts_with('`') || code.ends_with('`') { " " } else { "" };
        self.mark(&format!("{fence}{pad}{code}{pad}{fence}"));
    }
}

struct Page<'a> {
    headings: Vec<&'a Node>,
    notes: Notes<'a>,
}

/// Whether `text` may follow a paragraph's line directly and still be a list.
fn interrupts(text: &str) -> bool {
    let rest = ["- ", "* ", "1. ", "1) "].into_iter().find_map(|m| text.strip_prefix(m));
    rest.is_some_and(|r| !r.trim().is_empty())
}

impl<'a> Page<'a> {
    /// `nodes` as blocks set apart by blank lines.
    fn blocks(&mut self, nodes: &'a [Node]) -> String {
        let mut out: Vec<String> = Vec::new();
        // The kind of list just written, and whether it took the second marker: two lists of
        // one marker would be read as one.
        let mut last: Option<(bool, bool)> = None;
        for node in nodes {
            let ordered = node.kind == Kind::Ordered;
            let list = matches!(node.kind, Kind::Bullet | Kind::Ordered | Kind::Descriptive);
            let other = list && last.is_some_and(|(kind, other)| kind == ordered && !other);
            let block = self.block(node, other);
            if !block.is_empty() {
                last = list.then_some((ordered, other));
                out.push(block);
            }
        }
        out.join("\n\n")
    }

    fn inline(&mut self, nodes: &'a [Node], within: Within) -> String {
        let mut line = Inline::new(within);
        nodes.iter().for_each(|n| self.span(n, &mut line));
        line.out
    }

    fn span(&mut self, node: &'a Node, line: &mut Inline) {
        let wrap = match &node.kind {
            Kind::Text => return line.text(&node.text),
            Kind::SoftBreak => return line.line_end(false),
            Kind::HardBreak => return line.line_end(true),
            Kind::InlineCode => return line.code(&node.text),
            Kind::Footnote => {
                if let Some(n) = self.notes.at.get(&std::ptr::from_ref(node)) {
                    line.bracket(&format!("[^{n}]"));
                    line.after_note = true;
                }
                return;
            }
            Kind::Image(src) => {
                line.mark("![");
                line.text(src.rsplit('/').next().unwrap_or(src));
                return line.mark(&format!("]({})", destination(src, line.within == Within::Cell)));
            }
            Kind::Link(to) => {
                let url = match to {
                    LinkTo::Web(url) => url.clone(),
                    LinkTo::File(path) => file_href(path),
                    LinkTo::Anchor(anchor) => format!("#{anchor}"),
                    LinkTo::None => return node.children.iter().for_each(|c| self.span(c, line)),
                };
                line.bracket("[");
                node.children.iter().for_each(|c| self.span(c, line));
                // A break left waiting stays inside the link.
                return line.mark(&format!("]({})", destination(&url, line.within == Within::Cell)));
            }
            Kind::Em => "*",
            Kind::Strong => "**",
            Kind::Strike => "~~",
            // Markdown has no underline (known): the words stand plain, as do any other node's.
            _ => "",
        };
        if wrap.is_empty() {
            return node.children.iter().for_each(|c| self.span(c, line));
        }
        line.flush();
        let from = line.out.len();
        line.mark(wrap);
        let inside = line.out.len();
        node.children.iter().for_each(|c| self.span(c, line));
        if line.out.len() == inside {
            line.out.truncate(from);
        } else {
            // Not `mark`: a waiting line end belongs after the closing mark.
            line.out.push_str(wrap);
            line.after_note = false;
        }
    }

    /// One block; `other`: a list takes its second marker.
    fn block(&mut self, node: &'a Node, other: bool) -> String {
        match &node.kind {
            Kind::Doc | Kind::Center | Kind::Figure | Kind::Item => self.blocks(&node.children),
            Kind::Para | Kind::Cell | Kind::Term | Kind::Row { .. } => self.inline(&node.children, Within::Para),
            Kind::Verse => self.inline(&node.children, Within::Verse),
            Kind::Heading(level) => {
                let mut title = self.inline(&node.children, Within::Line);
                title.truncate(title.trim_end().len());
                // A last `#` would be read as the heading's closing mark.
                if title.ends_with('#') && !title.ends_with("\\#") {
                    title.insert(title.len() - 1, '\\');
                }
                let hashes = "#".repeat((*level).clamp(1, 6));
                format!("{hashes} {title}").trim_end().to_string()
            }
            Kind::Caption => {
                let text = self.inline(&node.children, Within::Para);
                if text.is_empty() {
                    text
                } else {
                    format!("*{text}*")
                }
            }
            Kind::Quote => quoted(&self.blocks(&node.children)),
            Kind::Bullet | Kind::Descriptive => {
                let marker = if other { "* " } else { "- " };
                let items: Vec<String> = node.children.iter().map(|item| self.item(marker, item)).collect();
                items.join("\n")
            }
            Kind::Ordered => {
                let end = if other { ')' } else { '.' };
                let items = node.children.iter().enumerate();
                let items: Vec<String> = items.map(|(i, item)| self.item(&format!("{}{end} ", i + 1), item)).collect();
                items.join("\n")
            }
            Kind::CodeBlock => fenced(&node.text, node.lang.as_deref().unwrap_or("")),
            Kind::Example => fenced(&node.text, "text"),
            Kind::Rule => "---".to_string(),
            Kind::Raw(backend) if backend.eq_ignore_ascii_case("md") || backend.eq_ignore_ascii_case("markdown") => {
                node.text.trim_end_matches('\n').to_string()
            }
            Kind::Raw(_) => String::new(),
            Kind::Table => self.table(node),
            Kind::TocHere(depth) => self.contents(*depth),
            // An inline node where a block belongs is still written.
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
            | Kind::Footnote => self.inline(std::slice::from_ref(node), Within::Para),
        }
    }

    /// A list item: its first block after the marker, the rest indented to match. A term goes
    /// first, with what stands before it (a checkbox) and its first paragraph on the same line.
    fn item(&mut self, marker: &str, item: &'a Node) -> String {
        let mut rest = item.children.as_slice();
        let mut parts: Vec<String> = Vec::new();
        if let Some(at) = rest.iter().position(|n| n.kind == Kind::Term) {
            let mut head: Vec<String> = rest[..at].iter().map(|n| self.block(n, false)).collect();
            let term = &rest[at];
            let name = self.inline(&term.children, Within::Line);
            let bold = matches!(term.children.as_slice(), [only] if only.kind == Kind::Strong);
            head.push(if bold { format!("{name}:") } else { format!("**{name}**:") });
            rest = &rest[at + 1..];
            if let Some(first) = rest.first().filter(|n| n.kind == Kind::Para) {
                head.push(self.inline(&first.children, Within::Para));
                rest = &rest[1..];
            }
            parts.push(head.join(" "));
        }
        parts.extend(rest.iter().map(|n| self.block(n, false)));
        let mut body = String::new();
        for part in parts.iter().filter(|p| !p.is_empty()) {
            if !body.is_empty() {
                body.push_str(if interrupts(part) { "\n" } else { "\n\n" });
            }
            body.push_str(part);
        }
        let body = indented(&body, marker.len());
        format!("{marker}{}", body.trim_start_matches(' ')).trim_end_matches(' ').to_string()
    }

    /// A pipe table. It must have a header row: one of empty cells when the table has none,
    /// so that no row of data becomes one.
    fn table(&mut self, node: &'a Node) -> String {
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in &node.children {
            rows.push(row.children.iter().map(|c| self.inline(&c.children, Within::Cell)).collect());
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return String::new();
        }
        if node.children.first().is_none_or(|r| r.kind != Kind::Row { header: true }) {
            rows.insert(0, Vec::new());
        }
        let line = |mut cells: Vec<String>| {
            cells.resize(columns, String::new());
            format!("| {} |", cells.join(" | "))
        };
        let mut rows = rows.into_iter();
        let mut out = vec![line(rows.next().unwrap_or_default()), line(vec!["---".to_string(); columns])];
        out.extend(rows.map(line));
        out.join("\n")
    }

    /// The headings down to `depth` as a nested list of links.
    fn contents(&mut self, depth: usize) -> String {
        let mut out = Vec::new();
        // The levels of the entries this one is under.
        let mut open: Vec<usize> = Vec::new();
        for heading in self.headings.clone() {
            let Kind::Heading(level) = heading.kind else { continue };
            if level > depth {
                continue;
            }
            while open.last().is_some_and(|&l| l >= level) {
                open.pop();
            }
            let mut line = Inline::new(Within::Line);
            let anchor = heading.anchor.as_ref();
            if anchor.is_some() {
                line.mark("[");
            }
            entry_text(heading, &mut line);
            if let Some(anchor) = anchor {
                line.mark(&format!("]({})", destination(&format!("#{anchor}"), false)));
            }
            out.push(format!("{}- {}", "  ".repeat(open.len()), line.out));
            open.push(level);
        }
        out.join("\n")
    }
}

/// A heading's title as a contents entry shows it: no marks, links or footnotes.
fn entry_text(n: &Node, line: &mut Inline) {
    match n.kind {
        Kind::Text | Kind::InlineCode => line.text(&n.text),
        Kind::SoftBreak | Kind::HardBreak => line.line_end(false),
        Kind::Footnote => {}
        _ => n.children.iter().for_each(|c| entry_text(c, line)),
    }
}
