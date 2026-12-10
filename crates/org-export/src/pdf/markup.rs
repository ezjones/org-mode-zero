//! The export tree as Typst source (API v1, `typst/en.typ`). Every string from the document is
//! escaped: the only markup that exists is what this file puts there.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use typst::visualize::ExchangeFormat;

use crate::dump::definitions;
use crate::from_org::is_language;
use crate::html::entry_text;
use crate::ir::{Export, Kind, LinkTo, Node, Toc};
use crate::{alt_text, Assets, Template};

/// The longest address Typst takes as a link.
const MAX_URL: usize = 8000;

/// The Typst label of a heading's anchor: the anchor, unless it could be one of the labels
/// written here, which would make a link to it ambiguous and fail the compile.
pub(super) fn label_of(anchor: &str) -> Cow<'_, str> {
    if anchor == "en-src" || anchor.starts_with("en-fn-") || anchor.starts_with("en-id-") {
        Cow::Owned(format!("en-id-{anchor}"))
    } else {
        Cow::Borrowed(anchor)
    }
}

/// How deep one note's body is written inside another's.
const MAX_NOTE_DEPTH: usize = 8;

/// A heading of the export, for the marks.
#[derive(Debug)]
pub(super) struct Head {
    pub(super) src: usize,
    pub(super) level: usize,
    pub(super) title: String,
    pub(super) anchor: String,
}

pub(super) struct Generated<'a> {
    pub(super) main: String,
    /// The images `main` reads, by their path in the world.
    pub(super) images: Vec<(String, &'a [u8])>,
    /// In source order.
    pub(super) headings: Vec<Head>,
}

/// Prose into Typst markup: each character Typst gives a meaning is escaped, as is the dot of a
/// number that could start a line (a numbered list), and characters Typst source cannot hold
/// become U+FFFD. Quotes and `...` are left for Typst to set by language.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    // Nothing but blanks so far on this line, then nothing but digits.
    let (mut leading, mut number) = (true, false);
    for c in text.chars() {
        match c {
            '\\' | '#' | '*' | '_' | '$' | '@' | '<' | '>' | '[' | ']' | '`' | '/' | '~' | '-' | '=' | '+' | '{' | '}' => {
                out.push('\\');
                out.push(c);
            }
            '.' if number => out.push_str("\\."),
            '\n' => out.push('\n'),
            '\t' => out.push(' '),
            c if c.is_control() => out.push('\u{FFFD}'),
            c => out.push(c),
        }
        number = c.is_numeric() && (leading || number);
        // U+2028 and U+2029 end a line for Typst too.
        leading = matches!(c, '\n' | '\u{2028}' | '\u{2029}') || (leading && c.is_whitespace());
    }
    out
}

/// A Typst string literal.
fn string_lit(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push('\u{FFFD}'),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// An array of Typst expressions; the trailing comma keeps one item an array.
fn array(items: impl IntoIterator<Item = String>) -> String {
    let items: String = items.into_iter().map(|i| i + ",").collect();
    format!("({items})")
}

/// A dictionary of Typst expressions; the keys differ.
fn dictionary(entries: impl IntoIterator<Item = (String, String)>) -> String {
    let entries: String = entries.into_iter().map(|(k, v)| format!("{}: {v},", string_lit(&k))).collect();
    if entries.is_empty() {
        "(:)".to_string()
    } else {
        format!("({entries})")
    }
}

/// `text(lang:, region:)` for a BCP-47 tag: Typst takes a two or three letter language only.
fn text_language(tag: &str) -> String {
    let mut parts = tag.split('-');
    let lang = parts.next().filter(|l| matches!(l.len(), 2..=3)).unwrap_or("en");
    let region = parts.find(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_alphabetic()));
    let region = region.map(|r| format!(", region: {}", string_lit(r))).unwrap_or_default();
    format!("#set text(lang: {}{region})\n", string_lit(lang))
}

/// A `:width` in points or percent; other units are left to the image's own size.
fn width(node: &Node) -> String {
    let width = node.props.iter().find(|(k, _)| k == "width").map_or("", |(_, w)| w.as_str());
    let (number, unit) = match (width.strip_suffix("pt"), width.strip_suffix('%')) {
        (Some(n), _) => (n, "pt"),
        (None, Some(n)) => (n, "%"),
        (None, None) => return String::new(),
    };
    match number.parse::<f64>() {
        Ok(n) if n > 0.0 && n <= 100_000.0 => format!(", width: {n}{unit}"),
        _ => String::new(),
    }
}

/// The extension an image is served under. Typst believes it over the bytes, so a raster's is
/// told by its bytes; `bin` leaves Typst to look.
fn extension(src: &str, data: &[u8]) -> &'static str {
    match ExchangeFormat::detect(data) {
        Some(ExchangeFormat::Png) => "png",
        Some(ExchangeFormat::Jpg) => "jpg",
        Some(ExchangeFormat::Gif) => "gif",
        Some(ExchangeFormat::Webp) => "webp",
        None => {
            let named = src.rsplit_once('.').map_or("", |(_, e)| e);
            ["svg", "svgz", "pdf"].into_iter().find(|e| named.eq_ignore_ascii_case(e)).unwrap_or("bin")
        }
    }
}

fn mark(n: &Node, marked: bool) -> String {
    if marked {
        format!("#metadata({})<en-src>", n.src.start)
    } else {
        String::new()
    }
}

struct Writer<'a> {
    assets: &'a Assets,
    images: Vec<(&'a str, String, &'a [u8])>,
    anchors: HashSet<&'a str>,
    definitions: HashMap<&'a str, &'a Node>,
    /// How often each footnote label is referred to, where it is set once.
    references: HashMap<&'a str, usize>,
    /// The labels already written whose note is referred to again.
    noted: HashMap<&'a str, usize>,
    /// The labels whose note has been written, and how many notes are being written.
    written: HashSet<&'a str>,
    depth: usize,
    headings: Vec<Head>,
    /// Inside a verse, where a line end is a break and indentation stays.
    verse: bool,
    /// Inside what may be set again: a heading's title (by a contents list) or a table's header
    /// (on every page).
    repeated: bool,
}

impl<'a> Writer<'a> {
    fn inline(&mut self, nodes: &'a [Node]) -> String {
        let mut out = String::new();
        let mut line_start = true;
        for n in nodes {
            match &n.kind {
                Kind::Text if self.verse && line_start => {
                    let rest = n.text.trim_start_matches([' ', '\t']);
                    out.push_str(&"~".repeat(n.text.len() - rest.len()));
                    out.push_str(&esc(rest));
                }
                _ => out.push_str(&self.inline_one(n)),
            }
            line_start = matches!(n.kind, Kind::SoftBreak | Kind::HardBreak);
        }
        out
    }

    /// A function of one content argument. The `;` ends the expression, so that the text after
    /// it is never read as more of it.
    fn call(&mut self, function: &str, n: &'a Node) -> String {
        format!("#{function}[{}];", self.inline(&n.children))
    }

    fn inline_one(&mut self, n: &'a Node) -> String {
        match &n.kind {
            Kind::Text => esc(&n.text),
            Kind::SoftBreak if !self.verse => "\n".to_string(),
            Kind::SoftBreak | Kind::HardBreak => "#linebreak();\n".to_string(),
            Kind::Em => self.call("emph", n),
            Kind::Strong => self.call("strong", n),
            Kind::Underline => self.call("underline", n),
            Kind::Strike => self.call("strike", n),
            Kind::InlineCode => format!("#raw({});", string_lit(&n.text)),
            Kind::Link(LinkTo::Web(url)) if !url.is_empty() && url.len() <= MAX_URL => {
                self.call(&format!("link({})", string_lit(url)), n)
            }
            Kind::Link(LinkTo::Anchor(anchor)) if self.anchors.contains(anchor.as_str()) => {
                self.call(&format!("link(label({}))", string_lit(&label_of(anchor))), n)
            }
            Kind::Image(src) => match self.image(src, n) {
                Some(image) => format!("#box({image});"),
                None => esc(alt_text(src)),
            },
            Kind::Footnote => self.footnote(n),
            // A link that leads nowhere here, and anything out of place: its content.
            _ if n.children.is_empty() => esc(&n.text),
            _ => self.inline(&n.children),
        }
    }

    /// The `image(..)` call for `src`, if `Assets` has it. Bytes that are no image are passed
    /// on: Typst refuses them.
    fn image(&mut self, src: &'a str, n: &Node) -> Option<String> {
        let path = match self.images.iter().find(|(s, ..)| *s == src) {
            Some((_, path, _)) => path.clone(),
            None => {
                let data = self.assets.images.get(src)?;
                let extension = extension(src, data);
                let path = format!("assets/{}.{extension}", self.images.len() + 1);
                self.images.push((src, path.clone(), data));
                path
            }
        };
        Some(format!("image({}{})", string_lit(&path), width(n)))
    }

    /// A note is written where it is first referred to; later references point to it. A note
    /// written in what is set again takes no label (it would be placed twice, and the compile
    /// fail), so the text's first reference writes it again.
    fn footnote(&mut self, n: &'a Node) -> String {
        let key = n.text.as_str();
        if let Some(number) = self.noted.get(key) {
            return format!("#footnote(label(\"en-fn-{number}\"));");
        }
        // Without a label to point to, a note cited from inside another is written there only if
        // it has not been yet: one that cites itself would never end, and a chain of notes that
        // cite each other twice would double at every step. The reference stays its text.
        let again = !key.is_empty() && !self.written.insert(key);
        if self.depth >= MAX_NOTE_DEPTH || (again && self.depth > 0) {
            return esc(&format!("[fn:{key}]"));
        }
        let note = self.definitions.get(key).copied().unwrap_or(n);
        let mut label = String::new();
        if !self.repeated && self.references.get(key).is_some_and(|&count| count > 1) {
            let number = self.noted.len() + 1;
            // Before the body, which may refer to the note itself.
            self.noted.insert(key, number);
            label = format!("#label(\"en-fn-{number}\")");
        }
        let verse = std::mem::replace(&mut self.verse, false);
        self.depth += 1;
        let body = self.blocks(&note.children, false);
        self.depth -= 1;
        self.verse = verse;
        format!("#footnote[{}]{label};", body.trim_end())
    }

    fn blocks(&mut self, nodes: &'a [Node], marked: bool) -> String {
        nodes.iter().map(|n| self.block(n, marked)).collect()
    }

    /// `n`'s blocks as one argument.
    fn content(&mut self, nodes: &'a [Node], marked: bool) -> String {
        format!("[{}]", self.blocks(nodes, marked).trim_end())
    }

    fn block(&mut self, n: &'a Node, marked: bool) -> String {
        let mark = mark(n, marked);
        let body = match &n.kind {
            // The mark stands inside the paragraph, where it cannot part it from its neighbours.
            Kind::Para => {
                let image = match n.children.as_slice() {
                    [only] => match &only.kind {
                        Kind::Image(src) => self.image(src, only),
                        _ => None,
                    },
                    _ => None,
                };
                let body = image.map_or_else(|| self.inline(&n.children), |i| format!("#{i};"));
                if body.trim().is_empty() {
                    return String::new();
                }
                body
            }
            Kind::Verse => {
                self.verse = true;
                let lines = self.inline(&n.children);
                self.verse = false;
                lines
            }
            Kind::Quote => format!("#quote(block: true){}", self.content(&n.children, marked)),
            Kind::Center => format!("#align(center){}", self.content(&n.children, marked)),
            Kind::Bullet | Kind::Ordered => {
                let function = if n.kind == Kind::Bullet { "list" } else { "enum" };
                let items: String = n.children.iter().map(|item| self.content(&item.children, marked) + ", ").collect();
                format!("#{function}(tight: true, {items})")
            }
            Kind::Descriptive => {
                let items: String = n.children.iter().map(|item| self.described(item, marked)).collect();
                format!("#terms(tight: true, {items})")
            }
            Kind::CodeBlock => {
                let lang = n.lang.as_ref().map(|l| format!("lang: {}, ", string_lit(l))).unwrap_or_default();
                format!("#raw(block: true, {lang}{})", string_lit(n.text.trim_end_matches('\n')))
            }
            Kind::Example => format!("#raw(block: true, {})", string_lit(n.text.trim_end_matches('\n'))),
            Kind::Rule => "#(hooks.scene-break)()".to_string(),
            Kind::TocHere(depth) if *depth > 0 => format!("#(hooks.toc)({})", (*depth).min(i32::MAX as usize)),
            // A raw block is for another backend.
            Kind::TocHere(_) | Kind::Raw(_) => return String::new(),
            Kind::Table => match self.table(n) {
                Some(table) => format!("#{table}"),
                None => return String::new(),
            },
            Kind::Figure => {
                let (caption, element): (Vec<&Node>, Vec<&Node>) = n.children.iter().partition(|c| c.kind == Kind::Caption);
                let element: String = element.into_iter().map(|c| self.block(c, false)).collect();
                let caption = caption.first().map(|c| format!(", caption: [{}]", self.inline(&c.children)));
                format!("#figure([{}]{})", element.trim_end(), caption.unwrap_or_default())
            }
            // Anything out of place keeps its text.
            _ => self.inline_one(n),
        };
        format!("{mark}{body}\n\n")
    }

    /// An item of a descriptive list. A checkbox paragraph may stand before the term; it goes
    /// with the description.
    fn described(&mut self, item: &'a Node, marked: bool) -> String {
        let (mut term, mut rest) = (String::new(), String::new());
        for child in &item.children {
            if child.kind == Kind::Term {
                term.push_str(&self.inline(&child.children));
            } else {
                rest.push_str(&self.block(child, marked));
            }
        }
        format!("terms.item([{term}], [{}]), ", rest.trim_end())
    }

    fn table(&mut self, n: &'a Node) -> Option<String> {
        let columns = n.children.iter().map(|row| row.children.len()).max().filter(|&c| c > 0)?;
        let (mut head, mut body) = (String::new(), String::new());
        for row in &n.children {
            let header = row.kind == (Kind::Row { header: true });
            let out = if header { &mut head } else { &mut body };
            let repeated = self.repeated;
            self.repeated |= header;
            for cell in &row.children {
                out.push_str(&format!("[{}], ", self.inline(&cell.children)));
            }
            self.repeated = repeated;
            // A short row is filled out, or the next would move up into it.
            out.push_str(&"[], ".repeat(columns - row.children.len()));
        }
        if !head.is_empty() {
            head = format!("table.header({head}), ");
        }
        Some(format!("table(columns: {columns}, {head}{body})"))
    }

    /// The call of the `section` hook for heading `n` and the blocks under it.
    fn section(&mut self, n: &'a Node, level: usize, under: &'a [Node]) -> String {
        let anchor = n.anchor.clone().unwrap_or_default();
        let mut plain = String::new();
        entry_text(n, &mut plain);
        self.headings.push(Head { src: n.src.start, level, title: plain, anchor: anchor.clone() });
        let props: std::collections::BTreeMap<&str, &str> = n.props.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        self.repeated = true;
        let title = self.inline(&n.children);
        self.repeated = false;
        let info = format!(
            "(level: {level}, title: [{}], tags: {}, props: {}, anchor: {}, numbered: {})",
            title,
            array(n.tags.iter().map(|t| string_lit(t))),
            dictionary(props.into_iter().map(|(k, v)| (k.to_string(), string_lit(v)))),
            string_lit(&label_of(&anchor)),
            !n.unnumbered(),
        );
        let mut body = String::new();
        let mut under = under;
        if let Some((first, rest)) = under.split_first().filter(|(first, _)| level == 1 && first.kind == Kind::Quote) {
            body = format!("{}#(hooks.epigraph){}\n\n", mark(first, true), self.content(&first.children, true));
            under = rest;
        }
        body.push_str(&self.blocks(under, true));
        format!("#(hooks.section)({info})[\n{body}]\n\n")
    }
}

/// `main.typ` for `e` set in `t`, and what it reads.
pub(super) fn generate<'a>(e: &'a Export, t: &Template, a: &'a Assets) -> Generated<'a> {
    let mut writer = Writer {
        assets: a,
        images: Vec::new(),
        anchors: HashSet::new(),
        definitions: definitions(&e.root),
        references: HashMap::new(),
        noted: HashMap::new(),
        written: HashSet::new(),
        depth: 0,
        headings: Vec::new(),
        verse: false,
        repeated: false,
    };
    let mut stack = vec![&e.root];
    while let Some(n) = stack.pop() {
        match n.kind {
            Kind::Footnote if !n.text.is_empty() => *writer.references.entry(n.text.as_str()).or_default() += 1,
            Kind::Heading(_) => {
                writer.anchors.extend(n.anchor.as_deref());
                continue;
            }
            Kind::Row { header: true } => continue,
            _ => {}
        }
        stack.extend(&n.children);
    }

    let author = e.author.as_deref().unwrap_or("");
    let language = e.language.as_deref().filter(|l| is_language(l)).unwrap_or("en");
    let toc = match e.toc {
        Toc::Default => string_lit("default"),
        Toc::Off | Toc::Depth(0) => string_lit("off"),
        Toc::Depth(n) => n.min(i32::MAX as usize).to_string(),
    };
    let mut meta: Vec<(&str, Vec<String>)> = Vec::new();
    for (key, value) in &e.meta {
        match meta.iter_mut().find(|(k, _)| k == key) {
            Some((_, values)) => values.push(string_lit(value)),
            None => meta.push((key, vec![string_lit(value)])),
        }
    }
    let title = if e.title.is_empty() { &e.stem } else { &e.title };
    let pdf_author = if author.is_empty() { String::new() } else { format!(", author: {}", string_lit(author)) };
    let mut main = format!(
        "#import \"en.typ\": *\n#import \"template.typ\" as tpl\n#let hooks = en-hooks(tpl)\n\
         #let doc = (title: {}, stem: {}, author: {}, language: {}, words: {}, toc: {toc}, meta: {}, kind: {})\n\
         #set document(title: {}{pdf_author})\n{}#show: tpl.template.with(doc)\n\n",
        string_lit(&e.title),
        string_lit(&e.stem),
        string_lit(author),
        string_lit(language),
        e.words,
        dictionary(meta.into_iter().map(|(k, v)| (k.to_string(), array(v)))),
        string_lit(t.kind.id()),
        string_lit(title),
        text_language(language),
    );

    let blocks = &e.root.children;
    let heading = |n: &Node| matches!(n.kind, Kind::Heading(_));
    let mut i = 0;
    while let Some(n) = blocks.get(i) {
        i += 1;
        if let Kind::Heading(level) = n.kind {
            let under = blocks[i..].iter().position(heading).unwrap_or(blocks.len() - i);
            main.push_str(&writer.section(n, level, &blocks[i..i + under]));
            i += under;
        } else {
            main.push_str(&writer.block(n, true));
        }
    }
    let images = writer.images.into_iter().map(|(_, path, data)| (path, data)).collect();
    Generated { main, images, headings: writer.headings }
}
