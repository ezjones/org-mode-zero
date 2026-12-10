use crate::drawer::{line_bounds, parse_file_drawer, parse_planning, parse_property_drawer};
use crate::outline::{Headline, Outline};
use crate::settings::FileSettings;
use std::ops::Range;

pub trait HeadingScanner {
    fn scan(&self, text: &str) -> Outline;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgScanner<'a> {
    pub settings: &'a FileSettings,
}

impl HeadingScanner for OrgScanner<'_> {
    fn scan(&self, text: &str) -> Outline {
        parse_outline(text, self.settings)
    }
}

fn is_ws(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

fn skip_ws(b: &[u8], mut i: usize, end: usize) -> usize {
    while i < end && is_ws(b[i]) {
        i += 1;
    }
    i
}

/// End of the word starting at `i` (up to space, tab or `end`).
fn word_end(b: &[u8], mut i: usize, end: usize) -> usize {
    while i < end && !is_ws(b[i]) {
        i += 1;
    }
    i
}

fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '%')
}

fn is_tag_token(tok: &str) -> bool {
    tok.len() >= 3
        && tok.starts_with(':')
        && tok.ends_with(':')
        && tok[1..tok.len() - 1].split(':').all(|t| !t.is_empty() && t.chars().all(is_tag_char))
}

fn is_priority(rest: &str) -> bool {
    // `rest` is one whole word; it must be exactly "[#X]".
    let b = rest.as_bytes();
    if b.len() < 4 || b[0] != b'[' || b[1] != b'#' {
        return false;
    }
    let close = match rest.find(']') {
        Some(c) => c,
        None => return false,
    };
    let inner = &rest[2..close];
    let ok = match inner.len() {
        1 => inner.as_bytes()[0].is_ascii_uppercase() || inner.as_bytes()[0].is_ascii_digit(),
        2 => inner.bytes().all(|c| c.is_ascii_digit()) && inner.parse::<u32>().map_or(false, |n| n <= 64),
        _ => false,
    };
    ok && close + 1 == rest.len()
}

fn parse_headline(text: &str, settings: &FileSettings, line_start: usize, line_end: usize, next_line: usize, stars: usize) -> Headline {
    let b = text.as_bytes();
    let mut i = skip_ws(b, line_start + stars, line_end);
    let mut keyword = None;
    let mut priority = None;
    let mut commented = false;

    let we = word_end(b, i, line_end);
    if we > i && settings.is_keyword(&text[i..we]) {
        keyword = Some(i..we);
        i = skip_ws(b, we, line_end);
    }
    if i < line_end && b[i] == b'[' {
        let we = word_end(b, i, line_end);
        if is_priority(&text[i..we]) && (we == line_end || is_ws(b[we])) {
            priority = Some(i..we);
            i = skip_ws(b, we, line_end);
        }
    }
    let we = word_end(b, i, line_end);
    if &text[i..we] == "COMMENT" {
        commented = true;
        i = skip_ws(b, we, line_end);
    }

    // Title and tags: trim trailing blanks, then look for a trailing :tag: token.
    let mut end = line_end;
    while end > i && is_ws(b[end - 1]) {
        end -= 1;
    }
    let mut tags = None;
    let mut ts = end;
    while ts > i && !is_ws(b[ts - 1]) {
        ts -= 1;
    }
    if ts < end && is_tag_token(&text[ts..end]) {
        tags = Some(ts..end);
        end = ts;
        while end > i && is_ws(b[end - 1]) {
            end -= 1;
        }
    }
    Headline {
        level: stars,
        line_start,
        line_end,
        next_line,
        keyword,
        priority,
        commented,
        title: i..end.max(i),
        tags,
        planning: None,
        properties: None,
        subtree_end: 0,
        subtree_end_idx: 0,
        parent: None,
        first_child: None,
        next_sibling: None,
        prev_sibling: None,
    }
}

/// Start of the text after a BOM (0 without one).
pub(crate) fn bom_len(text: &str) -> usize {
    if text.starts_with('\u{FEFF}') { '\u{FEFF}'.len_utf8() } else { 0 }
}

/// Whether the first line ends in CRLF (the BOM does not count as part of the line).
pub(crate) fn first_line_crlf(text: &str) -> bool {
    let start = bom_len(text);
    match text[start..].find('\n') {
        Some(n) => n > 0 && text.as_bytes()[start + n - 1] == b'\r',
        None => false,
    }
}

/// Headlines whose line starts in `range`, unlinked, with absolute offsets. `range.start` must be
/// a line start and `range.end` a headline start or the text's end, so each headline's planning
/// line and property drawer are bounded by the next headline in the range (or by `range.end`).
pub fn scan_headlines(text: &str, settings: &FileSettings, range: Range<usize>) -> Vec<Headline> {
    let b = text.as_bytes();
    let mut headlines: Vec<Headline> = Vec::new();
    let mut pos = range.start.max(bom_len(text));
    let end = range.end;
    while pos < end {
        let (mut line_end, next_line) = match text[pos..].find('\n') {
            Some(n) => (pos + n, pos + n + 1),
            None => (text.len(), text.len()),
        };
        if line_end > pos && b[line_end - 1] == b'\r' && next_line > line_end {
            line_end -= 1;
        }
        if b[pos] == b'*' {
            let mut stars = 0;
            while pos + stars < line_end && b[pos + stars] == b'*' {
                stars += 1;
            }
            if pos + stars < line_end && is_ws_space(b[pos + stars]) {
                headlines.push(parse_headline(text, settings, pos, line_end, next_line, stars));
            }
        }
        pos = next_line;
    }
    let n = headlines.len();
    for i in 0..n {
        let limit = if i + 1 < n { headlines[i + 1].line_start } else { end };
        let mut pos = headlines[i].next_line;
        let planning = parse_planning(text, pos, limit);
        if planning.is_some() {
            pos = line_bounds(text, pos).1;
        }
        headlines[i].planning = planning;
        headlines[i].properties = parse_property_drawer(text, pos, limit);
    }
    headlines
}

/// Fill parent, first child, siblings and subtree ends of `headlines` (all of the document's).
pub fn link_outline(headlines: &mut [Headline], text_len: usize) {
    let n = headlines.len();
    let mut stack: Vec<usize> = Vec::new();
    let mut last_child: Vec<Option<usize>> = vec![None; n];
    let mut last_root: Option<usize> = None;
    for idx in 0..n {
        let stars = headlines[idx].level;
        let pos = headlines[idx].line_start;
        {
            let h = &mut headlines[idx];
            h.parent = None;
            h.first_child = None;
            h.next_sibling = None;
            h.prev_sibling = None;
        }
        while let Some(&top) = stack.last() {
            if headlines[top].level >= stars {
                headlines[top].subtree_end = pos;
                headlines[top].subtree_end_idx = idx;
                stack.pop();
            } else {
                break;
            }
        }
        let parent = stack.last().copied();
        headlines[idx].parent = parent;
        let prev = match parent {
            Some(p) => last_child[p],
            None => last_root,
        };
        if let Some(pv) = prev {
            if headlines[pv].level == stars {
                headlines[pv].next_sibling = Some(idx);
                headlines[idx].prev_sibling = Some(pv);
            }
        }
        match parent {
            Some(p) => {
                if headlines[p].first_child.is_none() {
                    headlines[p].first_child = Some(idx);
                }
                last_child[p] = Some(idx);
            }
            None => last_root = Some(idx),
        }
        stack.push(idx);
    }
    for i in stack {
        headlines[i].subtree_end = text_len;
        headlines[i].subtree_end_idx = n;
    }
}

pub fn parse_outline(text: &str, settings: &FileSettings) -> Outline {
    let bom = text.starts_with('\u{FEFF}');
    let start = bom_len(text);
    let crlf = first_line_crlf(text);
    let mut headlines = scan_headlines(text, settings, 0..text.len());
    link_outline(&mut headlines, text.len());
    let preamble_end = headlines.first().map_or(text.len(), |h| h.line_start);
    let file_properties = parse_file_drawer(text, start, preamble_end);
    Outline { headlines, preamble_end, file_properties, bom, crlf }
}

fn is_ws_space(b: u8) -> bool {
    b == b' '
}
