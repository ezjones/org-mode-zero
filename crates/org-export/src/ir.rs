//! The export tree every renderer reads (plan 11, Shared interfaces).

pub use crate::dump::dump;
pub use crate::from_org::org_to_ir;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTo {
    Web(String),
    File(String),
    Anchor(String),
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Doc,
    Para,
    Heading(usize),
    Quote,
    Center,
    Verse,
    Bullet,
    Ordered,
    Descriptive,
    Item,
    Term,
    /// `text` is the code.
    CodeBlock,
    /// `text` is the example.
    Example,
    Rule,
    /// The backend the raw block is for.
    Raw(String),
    Table,
    Row { header: bool },
    Cell,
    Em,
    Strong,
    Underline,
    Strike,
    /// Code and verbatim; in `text`.
    InlineCode,
    Link(LinkTo),
    /// The source.
    Image(String),
    Text,
    SoftBreak,
    HardBreak,
    /// At the reference; `text` is the label (`""` if anonymous), the children are the
    /// definition's blocks. A later reference to the same label has no children.
    Footnote,
    /// A table or an image paragraph, then its `Caption`.
    Figure,
    /// Inline children.
    Caption,
    /// A table of contents of this depth, where it stands.
    TocHere(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub kind: Kind,
    pub text: String,
    pub children: Vec<Node>,
    /// Headings only.
    pub anchor: Option<String>,
    /// Code blocks only.
    pub lang: Option<String>,
    /// Blocks and headings: the byte range in the source text. Inline nodes: `0..0`.
    pub src: std::ops::Range<usize>,
    /// Headings: lower-cased.
    pub tags: Vec<String>,
    /// Heading properties (keys upper-cased); image attributes.
    pub props: Vec<(String, String)>,
}

impl Node {
    /// Whether a heading takes no number: `UNNUMBERED` `t`, or front or back matter.
    pub(crate) fn unnumbered(&self) -> bool {
        self.props.iter().any(|(k, v)| k == "UNNUMBERED" && v.trim() == "t")
            || self.tags.iter().any(|t| t == "frontmatter" || t == "backmatter")
    }
}

/// What `#+OPTIONS: toc:` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Toc {
    /// The template decides.
    #[default]
    Default,
    Off,
    Depth(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    pub title: String,
    /// The file's stem.
    pub stem: String,
    pub author: Option<String>,
    pub language: Option<String>,
    /// `#+KEY: value` lines, key upper-cased, in order, repeats kept.
    pub meta: Vec<(String, String)>,
    /// `#+EXPORT_TEMPLATE`.
    pub template: Option<String>,
    /// The `#+EXPORT_TEMPLATE` line `template` is read from, without its newline; with only empty ones,
    /// the last of those.
    pub template_line: Option<std::ops::Range<usize>>,
    pub toc: Toc,
    pub words: usize,
    pub root: Node,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    File,
    /// A headline index.
    Subtree(usize),
}

/// The plain text under a node, marks removed.
pub fn plain(node: &Node) -> String {
    fn go(n: &Node, out: &mut String) {
        match n.kind {
            Kind::Text | Kind::InlineCode => out.push_str(&n.text),
            Kind::SoftBreak | Kind::HardBreak => out.push('\n'),
            _ => n.children.iter().for_each(|c| go(c, out)),
        }
    }
    let mut out = String::new();
    go(node, &mut out);
    out
}
