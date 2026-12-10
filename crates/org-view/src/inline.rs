//! Inline objects (links, emphasis) found with orgize plus bare/angle links.
use crate::display::Face;
use org_core::Document;
use orgize::config::UseSubSuperscript;
use orgize::rowan::ast::AstNode;
use orgize::{ParseConfig, SyntaxKind, SyntaxNode};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineObject {
    pub raw: Range<usize>,
    pub kind: Face,
    pub hidden: Vec<Range<usize>>,
    pub shown_text: Option<String>,
    /// Raw bytes of a link's path.
    pub target: Option<Range<usize>>,
}

/// The one `ParseConfig` of a document: its todo sequences flattened, no sub/superscripts.
pub fn config_for(doc: &Document) -> ParseConfig {
    let mut cfg = ParseConfig::default();
    let mut active = Vec::new();
    let mut done = Vec::new();
    for seq in &doc.settings.todo {
        active.extend(seq.active.iter().cloned());
        done.extend(seq.done.iter().cloned());
    }
    if !active.is_empty() || !done.is_empty() {
        cfg.todo_keywords = (active, done);
    }
    cfg.use_sub_superscript = UseSubSuperscript::Nil;
    cfg
}

pub fn inline_objects(doc: &Document, chunk: Range<usize>) -> Vec<InlineObject> {
    inline_objects_with(&config_for(doc), doc, chunk)
}

pub(crate) fn inline_objects_with(
    cfg: &ParseConfig,
    doc: &Document,
    chunk: Range<usize>,
) -> Vec<InlineObject> {
    let Some(text) = doc.text.get(chunk.clone()) else {
        return Vec::new();
    };
    let base = chunk.start;
    let cfg = cfg.clone();
    let mut out = catch_unwind(AssertUnwindSafe(|| {
        let org = cfg.parse(text);
        let mut v = Vec::new();
        collect(&org.document().syntax().clone(), base, &mut v);
        v
    }))
    .unwrap_or_default();
    add_urls(text, base, &mut out);
    out.sort_by_key(|o| o.raw.start);
    out
}

fn rng(r: orgize::TextRange, base: usize) -> Range<usize> {
    let s: usize = u32::from(r.start()) as usize;
    let e: usize = u32::from(r.end()) as usize;
    base + s..base + e
}

fn collect(root: &SyntaxNode, base: usize, out: &mut Vec<InlineObject>) {
    for n in root.descendants() {
        let kind = match n.kind() {
            SyntaxKind::LINK => Face::Link,
            SyntaxKind::BOLD => Face::Bold,
            SyntaxKind::ITALIC => Face::Italic,
            SyntaxKind::UNDERLINE => Face::Underline,
            SyntaxKind::STRIKE => Face::Strike,
            SyntaxKind::CODE => Face::Code,
            SyntaxKind::VERBATIM => Face::Verbatim,
            _ => continue,
        };
        let raw = rng(n.text_range(), base);
        let mut hidden = Vec::new();
        let mut target = None;
        if kind == Face::Link {
            let mut desc_open = None;
            let mut close = None;
            let mut open2 = None;
            for c in n.children_with_tokens() {
                let r = rng(c.text_range(), base);
                match c.kind() {
                    SyntaxKind::LINK_PATH => target = Some(r),
                    SyntaxKind::L_BRACKET2 => open2 = Some(r),
                    SyntaxKind::L_BRACKET => desc_open = Some(r),
                    SyntaxKind::R_BRACKET2 => close = Some(r),
                    _ => {}
                }
            }
            match (desc_open, open2) {
                (Some(d), _) => hidden.push(raw.start..d.end),
                (None, Some(o)) => hidden.push(o),
                _ => {}
            }
            if let Some(c) = close {
                hidden.push(c);
            }
        } else {
            let mut it = n.children_with_tokens();
            let first = it.next();
            let last = n.last_child_or_token();
            if let (Some(f), Some(l)) = (first, last) {
                let (f, l) = (rng(f.text_range(), base), rng(l.text_range(), base));
                if f != l {
                    hidden.push(f);
                    hidden.push(l);
                }
            }
        }
        out.push(InlineObject {
            raw,
            kind,
            hidden,
            shown_text: None,
            target,
        });
    }
}

fn is_url_start(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

/// Bare `http(s)://` and angle `<http…>` links, which orgize leaves as text.
fn add_urls(text: &str, base: usize, out: &mut Vec<InlineObject>) {
    let skip: Vec<Range<usize>> = out
        .iter()
        .filter(|o| matches!(o.kind, Face::Link | Face::Code | Face::Verbatim))
        .map(|o| o.raw.clone())
        .collect();
    let inside = |at: usize, sk: &[Range<usize>]| sk.iter().any(|r| r.start <= at && at < r.end);
    let mut found: Vec<InlineObject> = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' && is_url_start(&text[i + 1..]) && !inside(base + i, &skip) {
            let line_end = text[i..].find('\n').map_or(text.len(), |n| i + n);
            if let Some(c) = text[i..line_end].find('>') {
                let close = i + c;
                found.push(InlineObject {
                    raw: base + i..base + close + 1,
                    kind: Face::Link,
                    hidden: vec![base + i..base + i + 1, base + close..base + close + 1],
                    shown_text: None,
                    target: Some(base + i + 1..base + close),
                });
                i = close + 1;
                continue;
            }
        } else if b[i] == b'h'
            && is_url_start(&text[i..])
            && (i == 0
                || !text[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric()))
            && !inside(base + i, &skip)
        {
            let mut end = text[i..]
                .find(|c: char| c.is_whitespace() || c == '>' || c == ']')
                .map_or(text.len(), |n| i + n);
            while end > i && matches!(b[end - 1], b'.' | b',' | b';' | b':' | b'!' | b'?' | b')') {
                end -= 1;
            }
            let scheme = if text[i..].starts_with("https") { 8 } else { 7 };
            if end > i + scheme {
                found.push(InlineObject {
                    raw: base + i..base + end,
                    kind: Face::Link,
                    hidden: Vec::new(),
                    shown_text: None,
                    target: Some(base + i..base + end),
                });
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out.extend(found);
}
