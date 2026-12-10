//! The line table: one entry per source line, with its kind and owning headline.
use org_core::{Document, Reparse};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    Src,
    Example,
    Quote,
    Verse,
    Center,
    Comment,
    Export,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Headline index.
    Heading(usize),
    Planning(usize),
    /// Owner headline; `None` is the file-level drawer.
    PropertiesBegin(Option<usize>),
    Property,
    DrawerBegin,
    /// Also closes a property drawer.
    DrawerEnd,
    DrawerBody,
    /// `#+KEY: value` outside blocks.
    Keyword,
    BlockBegin(BlockKind),
    BlockBody(BlockKind),
    BlockEnd(BlockKind),
    Table,
    /// `# ` or `#` alone.
    Comment,
    /// `: `
    FixedWidth,
    Blank,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineInfo {
    pub start: usize,
    /// Before `"\r\n"` or `"\n"`.
    pub end: usize,
    pub next: usize,
    pub kind: LineKind,
    /// Innermost headline whose section holds the line.
    pub owner: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines {
    pub lines: Vec<LineInfo>,
}

/// `(content_end, next)` of the line at `pos`; one `\r` before `\n` is not content.
fn line_bounds(text: &str, pos: usize) -> (usize, usize) {
    let (mut end, next) = match text[pos..].find('\n') {
        Some(n) => (pos + n, pos + n + 1),
        None => (text.len(), text.len()),
    };
    if end > pos && next > end && text.as_bytes()[end - 1] == b'\r' {
        end -= 1;
    }
    (end, next)
}

fn block_kind(name: &str) -> BlockKind {
    match name.to_ascii_lowercase().as_str() {
        "src" => BlockKind::Src,
        "example" => BlockKind::Example,
        "quote" => BlockKind::Quote,
        "verse" => BlockKind::Verse,
        "center" => BlockKind::Center,
        "comment" => BlockKind::Comment,
        "export" => BlockKind::Export,
        _ => BlockKind::Other,
    }
}

/// Name of `#+begin_NAME ...`, if the trimmed line is a block begin.
fn block_begin_name(t: &str) -> Option<&str> {
    let rest = t.get(..8).filter(|p| p.eq_ignore_ascii_case("#+begin_")).map(|_| &t[8..])?;
    let name = rest.split([' ', '\t']).next().unwrap_or("");
    (!name.is_empty()).then_some(name)
}

fn is_block_end(t: &str, name: &str) -> bool {
    t.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("#+end_"))
        && t[6..].trim_end_matches([' ', '\t']).eq_ignore_ascii_case(name)
}

/// Name of a `:NAME:` drawer line (not `:END:`).
fn drawer_name(t: &str) -> Option<&str> {
    let n = t.strip_prefix(':')?.strip_suffix(':')?;
    (!n.is_empty() && !n.contains([' ', '\t', ':']) && !n.eq_ignore_ascii_case("END")).then_some(n)
}

fn is_keyword(t: &str) -> bool {
    t.strip_prefix("#+").is_some_and(|r| {
        r.find(':').is_some_and(|c| c > 0 && !r[..c].contains([' ', '\t']))
    })
}

pub fn classify(doc: &Document) -> Lines {
    Lines { lines: classify_range(doc, 0..doc.text.len(), 0) }
}

/// Lines of `range`, which starts at a headline (`next_h` is its index) or at the file start
/// (`next_h` 0, preamble) and ends at a headline start or the end of the text. A section owns its
/// state, so the result equals the same lines of `classify`.
fn classify_range(doc: &Document, range: Range<usize>, next_h: usize) -> Vec<LineInfo> {
    let text = doc.text.as_str();
    let o = &doc.outline;
    let hs = &o.headlines;
    let mut lines: Vec<LineInfo> = Vec::new();
    let mut pos = if range.start == 0 && o.bom { 3 } else { range.start };
    let mut next_h = next_h; // next headline not yet reached
    let mut owner: Option<usize> = None;
    let mut limit = hs.get(next_h).map_or(text.len(), |h| h.line_start);
    // Active constructs: (block name, kind) or drawer.
    let mut in_block: Option<(String, BlockKind)> = None;
    let mut in_drawer = false;
    // Property drawer currently being walked: (end offset, owner).
    let mut prop: Option<(usize, Option<usize>)> = None;
    // Memo for lookahead: per section, a block name with no closing line, and "no :END: ahead".
    let mut no_block_end: Vec<String> = Vec::new();
    let mut no_drawer_end = false;
    let mut planning_line: Option<(usize, usize)> = None; // (line start, headline)
    while pos < range.end {
        let (end, next) = line_bounds(text, pos);
        let t = text[pos..end].trim_matches([' ', '\t']);
        let kind;
        if next_h < hs.len() && hs[next_h].line_start == pos {
            let h = &hs[next_h];
            owner = Some(next_h);
            limit = hs.get(next_h + 1).map_or(text.len(), |n| n.line_start);
            planning_line = h.planning.as_ref().map(|r| {
                (line_start_of(text, r.start), next_h)
            });
            in_block = None;
            in_drawer = false;
            prop = None;
            no_block_end.clear();
            no_drawer_end = false;
            kind = LineKind::Heading(next_h);
            next_h += 1;
        } else if planning_line.is_some_and(|(s, _)| s == pos) {
            kind = LineKind::Planning(planning_line.unwrap().1);
        } else if let Some((pend, _)) = prop {
            kind = if next >= pend {
                prop = None;
                LineKind::DrawerEnd
            } else {
                LineKind::Property
            };
        } else if let Some((name, bk)) = in_block.clone() {
            if is_block_end(t, &name) {
                in_block = None;
                kind = LineKind::BlockEnd(bk);
            } else {
                kind = LineKind::BlockBody(bk);
            }
        } else if in_drawer {
            if t.eq_ignore_ascii_case(":END:") {
                in_drawer = false;
                kind = LineKind::DrawerEnd;
            } else {
                kind = LineKind::DrawerBody;
            }
        } else if let Some((start_end, own)) = drawer_range_at(doc, pos) {
            // A property drawer known to the outline.
            prop = Some((start_end, own));
            kind = LineKind::PropertiesBegin(own);
        } else if let Some(name) = block_begin_name(t) {
            let closed = !no_block_end.iter().any(|n| n.eq_ignore_ascii_case(name)) && {
                let mut p = next;
                let mut found = false;
                while p < limit {
                    let (e, n) = line_bounds(text, p);
                    if is_block_end(text[p..e].trim_matches([' ', '\t']), name) {
                        found = true;
                        break;
                    }
                    p = n;
                }
                found
            };
            if closed {
                let bk = block_kind(name);
                in_block = Some((name.to_string(), bk));
                kind = LineKind::BlockBegin(bk);
            } else {
                no_block_end.push(name.to_string());
                kind = LineKind::Text;
            }
        } else if drawer_name(t).is_some() {
            let closed = !no_drawer_end && {
                let mut p = next;
                let mut found = false;
                while p < limit {
                    let (e, n) = line_bounds(text, p);
                    if text[p..e].trim_matches([' ', '\t']).eq_ignore_ascii_case(":END:") {
                        found = true;
                        break;
                    }
                    p = n;
                }
                found
            };
            if closed {
                in_drawer = true;
                kind = LineKind::DrawerBegin;
            } else {
                no_drawer_end = true;
                kind = LineKind::Text;
            }
        } else if t.is_empty() {
            kind = LineKind::Blank;
        } else if is_keyword(t) {
            kind = LineKind::Keyword;
        } else if t.starts_with('|') {
            kind = LineKind::Table;
        } else if t == "#" || t.starts_with("# ") {
            kind = LineKind::Comment;
        } else if t == ":" || t.starts_with(": ") {
            kind = LineKind::FixedWidth;
        } else {
            kind = LineKind::Text;
        }
        lines.push(LineInfo { start: pos, end, next, kind, owner });
        pos = next;
    }
    lines
}

fn line_start_of(text: &str, off: usize) -> usize {
    text[..off].rfind('\n').map_or(0, |i| i + 1)
}

/// The property drawer (headline's or file-level) whose range starts at `pos`:
/// `(range end, owner)`.
fn drawer_range_at(doc: &Document, pos: usize) -> Option<(usize, Option<usize>)> {
    let o = &doc.outline;
    if let Some(d) = o.file_properties.as_ref().filter(|d| d.range.start == pos) {
        return Some((d.range.end, None));
    }
    // The drawer follows the headline (and its planning line): look at the owner via the headline
    // whose properties start here.
    let i = o.headlines.partition_point(|h| h.line_start < pos).checked_sub(1)?;
    o.headlines[i]
        .properties
        .as_ref()
        .filter(|d| d.range.start == pos)
        .map(|d| (d.range.end, Some(i)))
}

/// Line indices replaced by `Lines::apply`: `old` in the table before, `new_len` lines after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinesChange {
    pub old: Range<usize>,
    pub new_len: usize,
}

impl Lines {
    /// Patch the table after `Document::edit` returned `r`: re-classify the re-scanned region,
    /// shift the offsets and headline indices of the lines after it.
    pub fn apply(&mut self, doc: &Document, r: &Reparse) -> LinesChange {
        if r.full {
            let old = 0..self.lines.len();
            *self = classify(doc);
            return LinesChange { old, new_len: self.lines.len() };
        }
        let a = self.lines.partition_point(|l| l.start < r.old.start);
        let b = a + self.lines[a..].partition_point(|l| l.start < r.old.end);
        let delta = r.new_len as isize - (r.old.end - r.old.start) as isize;
        let hd = r.new_heads as isize - r.heads.len() as isize;
        let fresh = classify_range(doc, r.old.start..r.old.start + r.new_len, r.heads.start);
        let new_len = fresh.len();
        let sh = |v: usize, d: isize| (v as isize + d) as usize;
        for l in &mut self.lines[b..] {
            l.start = sh(l.start, delta);
            l.end = sh(l.end, delta);
            l.next = sh(l.next, delta);
            // The headline count is the same after most edits: then only the offsets move.
            if hd != 0 {
                l.owner = l.owner.map(|h| sh(h, hd));
                l.kind = match l.kind {
                    LineKind::Heading(h) => LineKind::Heading(sh(h, hd)),
                    LineKind::Planning(h) => LineKind::Planning(sh(h, hd)),
                    LineKind::PropertiesBegin(Some(h)) => LineKind::PropertiesBegin(Some(sh(h, hd))),
                    k => k,
                };
            }
        }
        self.lines.splice(a..b, fresh);
        LinesChange { old: a..b, new_len }
    }

    /// Index of the line containing `offset` (offsets before the first line map to 0).
    pub fn line_at(&self, offset: usize) -> usize {
        self.lines.partition_point(|l| l.start <= offset).saturating_sub(1)
    }

    /// Offset of the first line after headline `h`, its planning line and its property drawer.
    pub fn body_start(&self, doc: &Document, h: usize) -> usize {
        let hl = &doc.outline.headlines[h];
        let mut at = hl.next_line;
        if let Some(r) = &hl.planning {
            at = at.max(self.lines[self.line_at(r.start)].next);
        }
        if let Some(d) = &hl.properties {
            at = at.max(d.range.end);
        }
        at
    }
}
