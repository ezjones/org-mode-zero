//! Inline objects of one chunk of text, found with orgize under `org_view`'s rules.
//!
//! Only the objects the tree models are taken from orgize's parse; everything between them is cut
//! from the chunk itself, so no text is lost however orgize reads the chunk (a cell `- x` as a
//! list, a title `# c` as a comment). Footnote references (and bare URLs) are found by hand and
//! hidden from orgize, which reads one at the start of a chunk as a definition and recurses
//! without bound into nested ones.

use crate::from_org::trim_ends;
use crate::ir::{Kind, LinkTo, Node};
use org_core::{parse_link, LinkTarget};
use orgize::rowan::ast::AstNode;
use orgize::{ParseConfig, SyntaxKind, SyntaxNode};
use std::ops::Range;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// How deep objects nest in the tree; the contents of a deeper one stay as plain text.
const MAX_DEPTH: usize = 32;

/// What a chunk asks of the rest of the document.
pub(crate) trait Context {
    /// The anchor and title of the heading in the export that a target names.
    fn resolve(&self, target: &LinkTarget) -> Option<(&str, &str)>;
    /// Whether some definition of `label` exists.
    fn defined(&self, label: &str) -> bool;
    /// The node of a reference (`own`: the definition written in it); `None`: it stays text.
    fn footnote(&self, label: &str, own: Option<&str>) -> Option<Node>;
}

/// The nodes of one chunk.
pub(crate) fn inlines(cfg: &ParseConfig, text: &str, ctx: &dyn Context) -> Vec<Node> {
    walk(cfg, text, ctx, false)
}

/// The nodes of a title taken as text elsewhere: no links (a link is its description or path)
/// and no footnotes.
pub(crate) fn flat_inlines(cfg: &ParseConfig, text: &str, ctx: &dyn Context) -> Vec<Node> {
    walk(cfg, text, ctx, true)
}

fn walk(cfg: &ParseConfig, text: &str, ctx: &dyn Context, flat: bool) -> Vec<Node> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if text.is_empty() {
        return Vec::new();
    }
    guarded(text, || {
        // The same length, so offsets hold; all text is cut from the chunk itself.
        let org = cfg.clone().parse(text.replace("[fn:", "[fn;"));
        let walk = Walk { cfg, text, ctx, flat };
        let mut out = Vec::new();
        walk.range(org.document().syntax(), 0..text.len(), 0, !flat, &mut out);
        out
    })
}

/// The nodes `f` makes of `chunk`; if it panics, the chunk as one `Text` (never lost). The one
/// `catch_unwind` of the crate.
pub(crate) fn guarded(chunk: &str, f: impl FnOnce() -> Vec<Node>) -> Vec<Node> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| vec![node(Kind::Text, chunk, Vec::new())])
}

fn node(kind: Kind, text: &str, children: Vec<Node>) -> Node {
    Node {
        kind,
        text: text.to_string(),
        children,
        anchor: None,
        lang: None,
        src: 0..0,
        tags: Vec::new(),
        props: Vec::new(),
    }
}

struct Walk<'w> {
    cfg: &'w ParseConfig,
    text: &'w str,
    ctx: &'w dyn Context,
    /// This chunk makes no links and no footnotes.
    flat: bool,
}

/// A `[fn:LABEL]`, `[fn:LABEL:DEFINITION]` or `[fn::DEFINITION]`.
pub(crate) struct FnRef {
    pub range: Range<usize>,
    pub label: Range<usize>,
    pub definition: Option<Range<usize>>,
}

/// Every footnote reference of `text`, nested ones included, by where it starts. Brackets in a
/// definition are balanced. One pass, so unclosed ones cost nothing more.
pub(crate) fn footnote_refs(text: &str) -> Vec<FnRef> {
    let mut open = Vec::new();
    let mut out = Vec::new();
    for (i, b) in text.bytes().enumerate() {
        match b {
            b'[' => open.push(i),
            b']' => out.extend(open.pop().and_then(|at| footnote_ref(text, at, i))),
            _ => {}
        }
    }
    out.sort_by_key(|r| r.range.start);
    out
}

/// The reference between the brackets at `open` and `close`, if it is one.
fn footnote_ref(text: &str, open: usize, close: usize) -> Option<FnRef> {
    let body = text[open..close].strip_prefix("[fn:")?;
    let rest = body.trim_start_matches(is_label_char);
    let label = open + 4..close - rest.len();
    let definition = match rest.strip_prefix(':') {
        Some(definition) => Some(close - definition.len()..close),
        None if rest.is_empty() && !label.is_empty() => None,
        None => return None,
    };
    Some(FnRef { range: open..close + 1, label, definition })
}

/// As orgize reads a label.
pub(crate) fn is_label_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

fn range_of(r: orgize::TextRange) -> Range<usize> {
    u32::from(r.start()) as usize..u32::from(r.end()) as usize
}

impl Walk<'_> {
    /// The nodes of `span`, whose objects are descendants of `parent`. `links`: bare and angle
    /// URLs in it become links (not inside a link's description).
    fn range(&self, parent: &SyntaxNode, span: Range<usize>, depth: usize, links: bool, out: &mut Vec<Node>) {
        let mut found = Vec::new();
        if depth < MAX_DEPTH {
            objects(parent, &span, &mut found);
        }
        let urls = if links { urls(self.text, span.clone()) } else { Vec::new() };
        let mut urls = urls.into_iter().peekable();
        let notes = footnote_refs(self.text.get(span.clone()).unwrap_or(""));
        let mut notes = notes.into_iter().peekable();
        let mut found = found.into_iter().peekable();
        let mut done = span.start;
        loop {
            // Whichever of the next object, URL and footnote reference starts first wins.
            let object_at = found.peek().map(|o| range_of(o.text_range()).start);
            let url_at = urls.peek().map(|(r, _)| r.start);
            let first = |at: usize| object_at.is_none_or(|o| at <= o) && url_at.is_none_or(|u| at <= u);
            if let Some(note) = notes.next_if(|n| first(span.start + n.range.start)) {
                let r = span.start + note.range.start..span.start + note.range.end;
                if r.start >= done {
                    self.plain(done..r.start, out);
                    self.footnote(span.start, &note, out);
                    done = r.end;
                }
            } else if let Some((r, url)) = urls.next_if(|(r, _)| object_at.is_none_or(|at| r.start <= at)) {
                if r.start >= done {
                    self.plain(done..r.start, out);
                    let shown = vec![node(Kind::Text, &self.text[url.clone()], Vec::new())];
                    out.push(node(Kind::Link(LinkTo::Web(self.text[url].to_string())), "", shown));
                    done = r.end;
                }
            } else if let Some(object) = found.next() {
                let r = range_of(object.text_range());
                if r.start >= done {
                    self.plain(done..r.start, out);
                    self.object(&object, r.clone(), depth, links, out);
                    done = r.end;
                }
            } else {
                break;
            }
        }
        self.plain(done..span.end, out);
    }

    /// A reference found at `base`: a `Footnote`, or its own text when nothing defines it.
    fn footnote(&self, base: usize, note: &FnRef, out: &mut Vec<Node>) {
        let part = |r: &Range<usize>| &self.text[base + r.start..base + r.end];
        let (label, own) = (part(&note.label), note.definition.as_ref().map(part));
        if self.flat {
            // A note's content is never part of a title taken as text.
            if own.is_none() && !self.ctx.defined(label) {
                self.plain(base + note.range.start..base + note.range.end, out);
            }
            return;
        }
        match self.ctx.footnote(label, own) {
            Some(n) => out.push(n),
            None => self.plain(base + note.range.start..base + note.range.end, out),
        }
    }

    /// The chunk's own text: `\n` becomes a `SoftBreak`.
    fn plain(&self, span: Range<usize>, out: &mut Vec<Node>) {
        for (i, line) in self.text.get(span).unwrap_or("").split('\n').enumerate() {
            if i > 0 {
                out.push(node(Kind::SoftBreak, "", Vec::new()));
            }
            push_text(line, out);
        }
    }

    fn object(&self, n: &SyntaxNode, r: Range<usize>, depth: usize, links: bool, out: &mut Vec<Node>) {
        let kind = match n.kind() {
            SyntaxKind::BOLD => Kind::Strong,
            SyntaxKind::ITALIC => Kind::Em,
            SyntaxKind::UNDERLINE => Kind::Underline,
            SyntaxKind::STRIKE => Kind::Strike,
            SyntaxKind::CODE | SyntaxKind::VERBATIM => Kind::InlineCode,
            SyntaxKind::LINK => return self.link(n, r, depth, out),
            SyntaxKind::LINE_BREAK => return out.push(node(Kind::HardBreak, "", Vec::new())),
            // Org exports no statistics cookies.
            SyntaxKind::COOKIE => return,
            _ => return self.plain(r, out),
        };
        // Both markers are one byte.
        let inner = r.start + 1..r.end.saturating_sub(1).max(r.start + 1);
        if kind == Kind::InlineCode {
            out.push(node(kind, self.text.get(inner).unwrap_or(""), Vec::new()));
        } else {
            let mut children = Vec::new();
            self.range(n, inner, depth + 1, links, &mut children);
            out.push(node(kind, "", children));
        }
    }

    /// A `[[path]]` or `[[path][description]]`. A link that leads nowhere, or could run something,
    /// is no link: its description (else its path) stands as text.
    fn link(&self, n: &SyntaxNode, r: Range<usize>, depth: usize, out: &mut Vec<Node>) {
        let token = |kind| n.children_with_tokens().find(|c| c.kind() == kind).map(|c| range_of(c.text_range()));
        let Some(path) = token(SyntaxKind::LINK_PATH) else {
            return self.plain(r, out);
        };
        let path = self.text.get(path).unwrap_or("");
        let mut children = Vec::new();
        if let Some((open, close)) = token(SyntaxKind::L_BRACKET).zip(token(SyntaxKind::R_BRACKET2)) {
            self.range(n, open.end..close.start, depth + 1, false, &mut children);
        }
        let described = !children.is_empty();
        let target = parse_link(path);
        let mut title = None;
        let to = match (&target, self.flat) {
            (_, true) => LinkTo::None,
            (LinkTarget::Web(url), _) => LinkTo::Web(url.clone()),
            (LinkTarget::File { path, .. }, _) => {
                if !described && is_image(path) {
                    return out.push(node(Kind::Image(path.clone()), "", Vec::new()));
                }
                LinkTo::File(path.clone())
            }
            (LinkTarget::Internal(_) | LinkTarget::Id { .. }, false) => match self.ctx.resolve(&target) {
                Some((anchor, heading)) => {
                    title = Some(heading);
                    LinkTo::Anchor(anchor.to_string())
                }
                None => LinkTo::None,
            },
            (LinkTarget::Other { kind, rest }, _) if kind == "mailto" => LinkTo::Web(format!("mailto:{rest}")),
            (LinkTarget::Other { .. }, _) => LinkTo::None,
        };
        // Without a description a link to a heading shows the heading's title.
        if let Some(title) = title.filter(|_| !described) {
            children = flat_inlines(self.cfg, title, self.ctx);
            trim_ends(&mut children);
        }
        if children.is_empty() {
            push_text(path, &mut children);
        }
        if to == LinkTo::None {
            for child in children {
                match child.kind {
                    Kind::Text => push_text(&child.text, out),
                    _ => out.push(child),
                }
            }
        } else {
            out.push(node(Kind::Link(to), "", children));
        }
    }
}

/// The outermost nodes inside `span` that are objects, in document order. An object the tree does
/// not model (footnote reference, macro, target, ...) is listed too, so that nothing inside it is
/// taken apart: it stays its own source text.
fn objects(parent: &SyntaxNode, span: &Range<usize>, out: &mut Vec<SyntaxNode>) {
    use SyntaxKind::*;
    let mut stack: Vec<SyntaxNode> = parent.children().collect();
    stack.reverse();
    while let Some(n) = stack.pop() {
        let r = range_of(n.text_range());
        if r.end <= span.start || r.start >= span.end {
            continue;
        }
        let object = matches!(
            n.kind(),
            BOLD | ITALIC | UNDERLINE | STRIKE | CODE | VERBATIM | LINK | LINE_BREAK
                | MACROS | TARGET | RADIO_TARGET | SNIPPET | INLINE_CALL | INLINE_SRC
                | LATEX_FRAGMENT | ENTITY | COOKIE | TIMESTAMP_ACTIVE | TIMESTAMP_INACTIVE | TIMESTAMP_DIARY
        );
        if object && r.start >= span.start && r.end <= span.end {
            out.push(n);
        } else {
            let at = stack.len();
            stack.extend(n.children());
            stack[at..].reverse();
        }
    }
}

/// A `file` link with no description is an image when it has one of the types of
/// `org-export-default-inline-image-rule`, or is SVG (Org's HTML export inlines it too).
fn is_image(path: &str) -> bool {
    const TYPES: [&str; 12] = ["png", "jpeg", "jpg", "gif", "svg", "tiff", "tif", "xbm", "xpm", "pbm", "pgm", "ppm"];
    path.rsplit_once('.').is_some_and(|(_, e)| TYPES.iter().any(|t| e.eq_ignore_ascii_case(t)))
}

/// The bare and angle `http(s)`/`mailto` links of `span`: the whole range and the URL in it.
fn urls(text: &str, span: Range<usize>) -> Vec<(Range<usize>, Range<usize>)> {
    let Some(part) = text.get(span.clone()) else { return Vec::new() };
    let scheme = |s: &str| ["http://", "https://", "mailto:"].into_iter().find(|p| s.starts_with(p)).map(str::len);
    let mut out = Vec::new();
    let mut done = 0;
    for (i, c) in part.char_indices() {
        if i < done {
            continue;
        }
        if c == '<' {
            let Some(n) = scheme(&part[i + 1..]) else { continue };
            let from = i + 1 + n;
            let Some(len) = part[from..].find(['<', '>', '\n']) else { continue };
            let close = from + len;
            if len > 0 && part[close..].starts_with('>') {
                out.push((span.start + i..span.start + close + 1, span.start + i + 1..span.start + close));
                done = close + 1;
            }
        } else if c == 'h' || c == 'm' {
            let Some(n) = scheme(&part[i..]) else { continue };
            if text[..span.start + i].chars().next_back().is_some_and(char::is_alphanumeric) {
                continue;
            }
            let len = url_path(&part[i + n..]);
            if len > 0 {
                let r = span.start + i..span.start + i + n + len;
                out.push((r.clone(), r));
                done = i + n + len;
            }
        }
    }
    out
}

/// The length of a bare URL's path: no blanks, brackets or angles, parentheses balanced (two deep
/// at most), and no punctuation but `/` at the end.
fn url_path(s: &str) -> usize {
    let (mut depth, mut end) = (0u8, 0);
    for (i, c) in s.char_indices() {
        match c {
            '(' if depth < 2 => depth += 1,
            ')' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    end = i + 1;
                }
            }
            '(' | ')' | '[' | ']' | '<' | '>' => break,
            c if c.is_whitespace() => break,
            c if depth == 0 && (c == '/' || !c.is_ascii_punctuation()) => end = i + c.len_utf8(),
            _ => {}
        }
    }
    end
}

/// Adds text, joined to a `Text` just before it.
fn push_text(text: &str, out: &mut Vec<Node>) {
    if text.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(last) if last.kind == Kind::Text => last.text.push_str(text),
        _ => out.push(node(Kind::Text, text, Vec::new())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orgize_panic_keeps_the_chunk() {
        let chunk = "*bold* and [[a][b]]";
        let out = guarded(chunk, || panic!("orgize"));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, Kind::Text);
        assert_eq!(out[0].text, chunk);
    }
}
