//! The first words of a file, for its card: prose, headings and table rows without Org's markup.
use org_core::Outline;

const MAX_CHARS: usize = 240;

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

fn trimmed(text: &str, pos: usize, end: usize) -> &str {
    text[pos..end].trim_matches([' ', '\t'])
}

/// Start of the first line in `pos..limit` that `closes` accepts.
fn closing_line(text: &str, mut pos: usize, limit: usize, closes: impl Fn(&str) -> bool) -> Option<usize> {
    while pos < limit {
        let (end, next) = line_bounds(text, pos);
        if closes(trimmed(text, pos, end)) {
            return Some(pos);
        }
        pos = next;
    }
    None
}

fn block_begin_name(t: &str) -> Option<&str> {
    let rest = t.get(..8).filter(|p| p.eq_ignore_ascii_case("#+begin_")).map(|_| &t[8..])?;
    rest.split([' ', '\t']).next().filter(|n| !n.is_empty())
}

fn is_block_end(t: &str, name: &str) -> bool {
    t.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("#+end_")) && t[6..].eq_ignore_ascii_case(name)
}

/// A `:NAME:` line other than `:END:`.
fn is_drawer_begin(t: &str) -> bool {
    t.strip_prefix(':')
        .and_then(|r| r.strip_suffix(':'))
        .is_some_and(|n| !n.is_empty() && !n.contains([' ', '\t', ':']) && !n.eq_ignore_ascii_case("END"))
}

/// A keyword, comment or table rule line.
fn is_markup(t: &str) -> bool {
    let keyword = t.strip_prefix("#+").is_some_and(|r| r.find(':').is_some_and(|c| c > 0 && !r[..c].contains([' ', '\t'])));
    keyword || t == "#" || t.starts_with("# ") || t.starts_with("|-")
}

/// Append `chunk`'s words, one space apart. False once the excerpt is full.
fn push_words(out: &mut String, chars: &mut usize, chunk: &str) -> bool {
    for word in chunk.split_whitespace() {
        let space = (!out.is_empty()).then_some(' ');
        for c in space.into_iter().chain(word.chars()) {
            out.push(c);
            *chars += 1;
            if *chars == MAX_CHARS {
                return false;
            }
        }
    }
    true
}

/// At most `MAX_CHARS` chars of `text`. Drawers and blocks count only when closed before the next headline.
/// Stops reading once full.
pub(crate) fn excerpt(text: &str, o: &Outline) -> String {
    let mut out = String::new();
    let mut chars = 0;
    let mut pos = if o.bom { '\u{FEFF}'.len_utf8() } else { 0 };
    let mut next_h = 0;
    let mut limit = o.headlines.first().map_or(text.len(), |h| h.line_start);
    let mut planning = None;
    // Start of the closing line of the block we are in.
    let mut block_end = None;
    // Failed lookaheads of this section, so that each is made once.
    let mut no_drawer_end = false;
    let mut no_block_end: Vec<&str> = Vec::new();
    while pos < text.len() {
        let (end, mut next) = line_bounds(text, pos);
        let t = trimmed(text, pos, end);
        let mut keep = None;
        if let Some(h) = o.headlines.get(next_h).filter(|h| h.line_start == pos) {
            next_h += 1;
            limit = o.headlines.get(next_h).map_or(text.len(), |n| n.line_start);
            planning = h.planning.as_ref().map(|_| h.next_line);
            no_drawer_end = false;
            no_block_end.clear();
            keep = Some(&text[h.title.clone()]);
        } else if planning == Some(pos) {
        } else if let Some(close) = block_end {
            if pos == close {
                block_end = None;
            } else {
                keep = Some(t);
            }
        } else if let Some(name) = block_begin_name(t) {
            if !no_block_end.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                block_end = closing_line(text, next, limit, |l| is_block_end(l, name));
                if block_end.is_none() {
                    no_block_end.push(name);
                }
            }
            if block_end.is_none() {
                keep = Some(t);
            }
        } else if is_drawer_begin(t) {
            let close = if no_drawer_end { None } else { closing_line(text, next, limit, |l| l.eq_ignore_ascii_case(":END:")) };
            match close {
                Some(close) => next = line_bounds(text, close).1,
                None => {
                    no_drawer_end = true;
                    keep = Some(t);
                }
            }
        } else if !is_markup(t) {
            keep = Some(t);
        }
        if keep.is_some_and(|k| !push_words(&mut out, &mut chars, k)) {
            break;
        }
        pos = next;
    }
    out.truncate(out.trim_end().len());
    out
}
