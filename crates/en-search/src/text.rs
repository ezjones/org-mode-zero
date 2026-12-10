//! Text search over Org units: headings and paragraphs, tiered like ezwrite's search.
//!
//! Layout for scale: each document keeps its text, a sorted vocabulary of folded words and one
//! `Tok` per word (`rank` = index in the vocabulary). A query word's matches are the contiguous
//! rank range of vocabulary entries that start with it.

use crate::fold::fold_into;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How well a unit matched, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    PhraseInHeading,
    Phrase,
    Sentence,
    Paragraph,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub rel: PathBuf,
    pub title: String,
    /// Byte offset of the heading line above the unit.
    pub heading: Option<usize>,
    pub tier: Tier,
    /// Byte ranges in the file's text of each matched word, ascending.
    pub words: Vec<Range<usize>>,
    /// Byte range in the file's text of the paragraph (or heading text); `0..0` for a title.
    pub paragraph: Range<usize>,
    /// One line, cut on word boundaries around the first match; `…` where cut.
    pub excerpt: String,
    /// Byte ranges in `excerpt` of the matched words.
    pub excerpt_marks: Vec<Range<usize>>,
}

pub const LIMIT: usize = 60;
pub const WINDOW_CHARS: usize = 90;
pub const BEFORE_CHARS: usize = 30;

const NO_HEADING: u32 = u32::MAX;

#[derive(Debug, Clone, Copy)]
struct Tok {
    start: u32,
    end: u32,
    rank: u32,
    sent: u32,
}

#[derive(Debug)]
struct Unit {
    range: Range<usize>,
    heading: bool,
    /// Line start of the last heading at or before this unit.
    heading_line: u32,
    toks: Range<u32>,
}

#[derive(Debug)]
struct Doc {
    title: String,
    text: String,
    vocab: Vec<Box<str>>,
    toks: Vec<Tok>,
    units: Vec<Unit>,
    /// The title as a unit of its own, for a text with no heading (token offsets index the title).
    title_unit: Option<Unit>,
}

/// A file's text made searchable, ready for `Corpus::set_prepared`. Building it is the costly part of
/// `set_file` (it reads the whole text), so a caller on the UI thread builds it elsewhere first.
#[derive(Debug, Clone)]
pub struct Prepared(Option<Arc<Doc>>);

/// Tokenises `text` for the corpus. A text or title of `u32::MAX` bytes or more prepares to nothing.
pub fn prepare(title: &str, text: String) -> Prepared {
    if text.len() >= u32::MAX as usize || title.len() >= u32::MAX as usize {
        return Prepared(None);
    }
    Prepared(Some(Arc::new(build_doc(title, text))))
}

#[derive(Debug, Clone, Default)]
pub struct Corpus {
    docs: BTreeMap<PathBuf, Arc<Doc>>,
}

impl Corpus {
    pub fn new() -> Corpus {
        Corpus::default()
    }

    /// Adds or replaces a file. A text of `u32::MAX` bytes or more is skipped (and drops any
    /// earlier version of the file).
    pub fn set_file(&mut self, rel: &Path, title: &str, text: String) {
        self.set_prepared(rel, prepare(title, text));
    }

    /// `set_file` with the tokenising already done (see `prepare`): only the map changes here.
    pub fn set_prepared(&mut self, rel: &Path, doc: Prepared) {
        match doc.0 {
            Some(d) => self.docs.insert(rel.to_path_buf(), d),
            None => self.docs.remove(rel),
        };
    }

    #[rustfmt::skip]
    pub fn remove_file(&mut self, rel: &Path) -> bool { // gate: allowed (in-memory, no fs)
        self.docs.remove(rel).is_some()
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.docs.values().map(|d| d.text.len()).sum()
    }

    /// Number of word tokens over all documents (for the memory estimate).
    pub fn tokens(&self) -> usize {
        self.docs.values().map(|d| d.toks.len()).sum()
    }

    /// Every file as `(rel, text)`, in path order.
    pub fn files(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.docs.iter().map(|(p, d)| (p.as_path(), d.text.as_str()))
    }

    pub fn text(&self, rel: &Path) -> Option<&str> {
        self.docs.get(rel).map(|d| d.text.as_str())
    }
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c)
}

struct Raw {
    start: usize,
    end: usize,
    folded: String,
}

/// Words of `s` with byte ranges in `s` (plus `base`). A word is letters and digits, an
/// apostrophe between two of them, and any combining marks.
fn tokenize(s: &str, base: usize) -> Vec<Raw> {
    let mut out = Vec::new();
    let mut cur: Option<(usize, String)> = None;
    let mut it = s.char_indices().peekable();
    let mut prev_alnum = false;
    while let Some((i, c)) = it.next() {
        let join = (c == '\'' || c == '’')
            && prev_alnum
            && it.peek().is_some_and(|&(_, n)| n.is_alphanumeric());
        if is_word_char(c) && (cur.is_some() || c.is_alphanumeric()) || (join && cur.is_some()) {
            let entry = cur.get_or_insert_with(|| (i, String::new()));
            if !join {
                fold_into(&mut entry.1, c);
            }
            prev_alnum = c.is_alphanumeric();
        } else {
            if let Some((start, folded)) = cur.take() {
                out.push(Raw {
                    start: base + start,
                    end: base + i,
                    folded,
                });
            }
            prev_alnum = false;
        }
    }
    if let Some((start, folded)) = cur.take() {
        out.push(Raw {
            start: base + start,
            end: base + s.len(),
            folded,
        });
    }
    out.retain(|t| !t.folded.is_empty());
    out
}

/// Sentence number of each token, starting at `first`.
fn sentences(text: &str, toks: &[Raw], first: u32) -> Vec<u32> {
    let mut n = first;
    let mut out = Vec::with_capacity(toks.len());
    for (i, t) in toks.iter().enumerate() {
        if i > 0 {
            let gap = &text[toks[i - 1].end..t.start];
            let mut chars = gap.chars().peekable();
            while let Some(c) = chars.next() {
                if matches!(c, '.' | '!' | '?' | '…')
                    && chars.peek().is_some_and(|n| n.is_whitespace())
                {
                    n += 1;
                    break;
                }
            }
        }
        out.push(n);
    }
    out
}

struct RawUnit {
    range: Range<usize>,
    heading: bool,
    heading_line: u32,
}

fn heading_start(line: &str) -> Option<usize> {
    let stars = line.bytes().take_while(|&b| b == b'*').count();
    if stars == 0 {
        return None;
    }
    match line.as_bytes().get(stars) {
        None => Some(stars),
        Some(b' ') | Some(b'\t') => Some(stars + 1),
        _ => None,
    }
}

fn is_drawer_start(t: &str) -> bool {
    let Some(inner) = t.strip_prefix(':').and_then(|r| r.strip_suffix(':')) else {
        return false;
    };
    !inner.is_empty()
        && !inner.eq_ignore_ascii_case("end")
        && inner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_skipped(line: &str) -> bool {
    let t = line.trim_start_matches([' ', '\t']);
    t.starts_with("#+")
        || t == "#"
        || t.starts_with("# ")
        || t.starts_with("SCHEDULED:")
        || t.starts_with("DEADLINE:")
        || t.starts_with("CLOSED:")
}

fn scan(text: &str) -> Vec<RawUnit> {
    let from = if text.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut off = from;
    for raw in text[from..].split_inclusive('\n') {
        lines.push((off, raw.trim_end_matches(['\n', '\r'])));
        off += raw.len();
    }
    let mut out = Vec::new();
    let mut cur: Option<Range<usize>> = None;
    let mut heading_line = NO_HEADING;
    let mut i = 0;
    while i < lines.len() {
        let (start, line) = lines[i];
        i += 1;
        let flush = |cur: &mut Option<Range<usize>>, out: &mut Vec<RawUnit>, hl: u32| {
            if let Some(r) = cur.take() {
                out.push(RawUnit {
                    range: r,
                    heading: false,
                    heading_line: hl,
                });
            }
        };
        if let Some(skip) = heading_start(line) {
            flush(&mut cur, &mut out, heading_line);
            heading_line = start as u32;
            out.push(RawUnit {
                range: start + skip..start + line.len(),
                heading: true,
                heading_line,
            });
        } else if line.trim().is_empty() || is_skipped(line) {
            flush(&mut cur, &mut out, heading_line);
        } else if is_drawer_start(line.trim()) {
            flush(&mut cur, &mut out, heading_line);
            let mut j = i;
            while j < lines.len() && heading_start(lines[j].1).is_none() {
                if lines[j].1.trim().eq_ignore_ascii_case(":end:") {
                    i = j + 1;
                    break;
                }
                j += 1;
            }
        } else {
            let end = start + line.len();
            cur = Some(match cur.take() {
                Some(r) => r.start..end,
                None => start..end,
            });
        }
    }
    if let Some(r) = cur.take() {
        out.push(RawUnit {
            range: r,
            heading: false,
            heading_line,
        });
    }
    out
}

/// The searchable units of an Org text: byte range and whether it is a heading.
pub fn units(text: &str) -> Vec<(Range<usize>, bool)> {
    scan(text)
        .into_iter()
        .map(|u| (u.range, u.heading))
        .collect()
}

fn build_doc(title: &str, text: String) -> Doc {
    let raw_units = scan(&text);
    let mut raw: Vec<Raw> = Vec::new();
    let mut sents: Vec<u32> = Vec::new();
    let mut units = Vec::with_capacity(raw_units.len());
    let mut sent_base = 0u32;
    for u in raw_units {
        let toks = tokenize(&text[u.range.clone()], u.range.start);
        let s = sentences(&text, &toks, sent_base);
        sent_base = s.last().map_or(sent_base, |n| n + 1);
        let a = raw.len() as u32;
        raw.extend(toks);
        sents.extend(s);
        units.push(Unit {
            range: u.range,
            heading: u.heading,
            heading_line: u.heading_line,
            toks: a..raw.len() as u32,
        });
    }
    let title_unit = (!units.iter().any(|u| u.heading)).then(|| {
        let toks = tokenize(title, 0);
        let s = sentences(title, &toks, 0);
        let a = raw.len() as u32;
        raw.extend(toks);
        sents.extend(s);
        Unit {
            range: 0..0,
            heading: true,
            heading_line: NO_HEADING,
            toks: a..raw.len() as u32,
        }
    });
    let mut vocab: Vec<&str> = raw.iter().map(|r| r.folded.as_str()).collect();
    vocab.sort_unstable();
    vocab.dedup();
    let toks: Vec<Tok> = raw
        .iter()
        .zip(&sents)
        .map(|(r, &sent)| Tok {
            start: r.start as u32,
            end: r.end as u32,
            rank: vocab
                .binary_search(&r.folded.as_str())
                .expect("word is in the vocabulary") as u32,
            sent,
        })
        .collect();
    let vocab = vocab.into_iter().map(Box::from).collect();
    Doc {
        title: title.to_string(),
        text,
        vocab,
        toks,
        units,
        title_unit,
    }
}

/// One query word's rank range in a document's vocabulary.
struct QWord {
    lo: u32,
    hi: u32,
    /// The vocabulary holds the word itself (at `lo`).
    exact: bool,
}

impl QWord {
    /// `Some(whole)` when the token matches.
    fn at(&self, t: &Tok) -> Option<bool> {
        if t.rank >= self.lo && t.rank < self.hi {
            Some(self.exact && t.rank == self.lo)
        } else {
            None
        }
    }
}

struct Found {
    tier: Tier,
    prefixes: usize,
    toks: Vec<usize>,
}

/// The first whole-word occurrence, else the first prefix one.
fn pick<'a>(it: impl Iterator<Item = &'a (usize, bool)>) -> Option<(usize, bool)> {
    let mut first = None;
    for &(i, whole) in it {
        if whole {
            return Some((i, true));
        }
        first.get_or_insert((i, false));
    }
    first
}

fn find_in(
    toks: &[Tok],
    heading: bool,
    qs: &[QWord],
    occ: &mut [Vec<(usize, bool)>],
) -> Option<Found> {
    for o in occ.iter_mut() {
        o.clear();
    }
    for (i, t) in toks.iter().enumerate() {
        for (k, q) in qs.iter().enumerate() {
            if let Some(whole) = q.at(t) {
                occ[k].push((i, whole));
            }
        }
    }
    if occ.iter().any(Vec::is_empty) {
        return None;
    }
    let n = qs.len();
    // exact phrase: consecutive tokens, every word whole but the last may be a prefix
    let mut best: Option<Found> = None;
    for &(i, _) in &occ[0] {
        if i + n > toks.len() {
            continue;
        }
        let mut prefixes = 0;
        let ok = (0..n).all(|k| match qs[k].at(&toks[i + k]) {
            Some(true) => true,
            Some(false) if k == n - 1 => {
                prefixes += 1;
                true
            }
            _ => false,
        });
        if ok && best.as_ref().is_none_or(|b| prefixes < b.prefixes) {
            best = Some(Found {
                tier: if heading {
                    Tier::PhraseInHeading
                } else {
                    Tier::Phrase
                },
                prefixes,
                toks: (i..i + n).collect(),
            });
        }
    }
    if best.is_some() {
        return best;
    }
    // all words in one sentence
    let mut by_sentence: Option<Found> = None;
    let mut sentence_ids: Vec<u32> = occ[0].iter().map(|&(i, _)| toks[i].sent).collect();
    sentence_ids.dedup();
    for s in sentence_ids {
        let picks: Option<Vec<(usize, bool)>> = occ
            .iter()
            .map(|o| pick(o.iter().filter(|&&(i, _)| toks[i].sent == s)))
            .collect();
        if let Some(p) = picks {
            let prefixes = p.iter().filter(|x| !x.1).count();
            if by_sentence.as_ref().is_none_or(|b| prefixes < b.prefixes) {
                by_sentence = Some(Found {
                    tier: Tier::Sentence,
                    prefixes,
                    toks: p.iter().map(|x| x.0).collect(),
                });
            }
        }
    }
    if by_sentence.is_some() {
        return by_sentence;
    }
    let p: Vec<(usize, bool)> = occ.iter().filter_map(|o| pick(o.iter())).collect();
    Some(Found {
        tier: Tier::Paragraph,
        prefixes: p.iter().filter(|x| !x.1).count(),
        toks: p.iter().map(|x| x.0).collect(),
    })
}

struct Cand<'a> {
    rel: &'a Path,
    doc: &'a Doc,
    unit: Option<usize>,
    found: Found,
}

/// Hits sorted by (tier, prefixes, path, unit order), at most `limit`.
pub fn query(c: &Corpus, q: &str, limit: usize) -> Vec<Hit> {
    let qs: Vec<String> = tokenize(q, 0).into_iter().map(|t| t.folded).collect();
    if qs.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut cands: Vec<Cand> = Vec::new();
    let mut occ: Vec<Vec<(usize, bool)>> = vec![Vec::new(); qs.len()];
    let mut words: Vec<QWord> = Vec::with_capacity(qs.len());
    for (rel, doc) in &c.docs {
        words.clear();
        for q in &qs {
            let lo = doc.vocab.partition_point(|w| &**w < q.as_str());
            let hi = lo + doc.vocab[lo..].partition_point(|w| w.starts_with(q.as_str()));
            if lo == hi {
                break;
            }
            words.push(QWord {
                lo: lo as u32,
                hi: hi as u32,
                exact: &*doc.vocab[lo] == q.as_str(),
            });
        }
        if words.len() < qs.len() {
            continue;
        }
        for (u, unit) in doc.units.iter().enumerate() {
            let toks = &doc.toks[unit.toks.start as usize..unit.toks.end as usize];
            if let Some(found) = find_in(toks, unit.heading, &words, &mut occ) {
                cands.push(Cand {
                    rel,
                    doc,
                    unit: Some(u),
                    found,
                });
            }
        }
        if let Some(unit) = &doc.title_unit {
            let toks = &doc.toks[unit.toks.start as usize..unit.toks.end as usize];
            if let Some(found) = find_in(toks, true, &words, &mut occ) {
                cands.push(Cand {
                    rel,
                    doc,
                    unit: None,
                    found,
                });
            }
        }
    }
    // Stable: ties stay in path order, then unit order.
    cands.sort_by_key(|c| (c.found.tier, c.found.prefixes));
    cands.truncate(limit);
    cands.into_iter().map(build_hit).collect()
}

fn build_hit(c: Cand) -> Hit {
    let doc = c.doc;
    let (u, src): (&Unit, &str) = match c.unit {
        Some(i) => (&doc.units[i], &doc.text),
        None => (doc.title_unit.as_ref().expect("title unit"), &doc.title),
    };
    let utoks = &doc.toks[u.toks.start as usize..u.toks.end as usize];
    let mut words: Vec<Range<usize>> = c
        .found
        .toks
        .iter()
        .map(|&i| utoks[i].start as usize..utoks[i].end as usize)
        .collect();
    words.sort_by_key(|w| (w.start, w.end));
    words.dedup();
    let para = if c.unit.is_some() {
        u.range.clone()
    } else {
        0..src.len()
    };
    let (excerpt, excerpt_marks) = excerpt(src, para, &words);
    Hit {
        rel: c.rel.to_path_buf(),
        title: doc.title.clone(),
        heading: (u.heading_line != NO_HEADING).then_some(u.heading_line as usize),
        tier: c.found.tier,
        words: if c.unit.is_some() { words } else { Vec::new() },
        paragraph: u.range.clone(),
        excerpt,
        excerpt_marks,
    }
}

fn prev_is_word(s: &str, i: usize) -> bool {
    s[..i].chars().next_back().is_some_and(is_word_char)
}

fn next_is_word(s: &str, i: usize) -> bool {
    s[i..].chars().next().is_some_and(is_word_char)
}

/// One line around the first word, cut between words, with `…` where cut.
/// `words` are byte ranges in `src`, all inside `para`.
fn excerpt(src: &str, para: Range<usize>, words: &[Range<usize>]) -> (String, Vec<Range<usize>>) {
    let s = &src[para.clone()];
    let first = words.first().map_or(0, |w| w.start - para.start);
    let first_end = words.first().map_or(0, |w| w.end - para.start);
    let mut start = s[..first]
        .char_indices()
        .rev()
        .take(BEFORE_CHARS)
        .last()
        .map_or(first, |(i, _)| i);
    while start < first && prev_is_word(s, start) && next_is_word(s, start) {
        start += s[start..].chars().next().map_or(1, char::len_utf8);
    }
    while start < first && s[start..].chars().next().is_some_and(char::is_whitespace) {
        start += s[start..].chars().next().map_or(1, char::len_utf8);
    }
    let mut end = s[start..]
        .char_indices()
        .nth(WINDOW_CHARS)
        .map_or(s.len(), |(i, _)| start + i);
    end = end.max(first_end);
    while end < s.len() && end > first_end && prev_is_word(s, end) && next_is_word(s, end) {
        end -= s[..end].chars().next_back().map_or(1, char::len_utf8);
    }
    while end > first_end
        && s[..end]
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace)
    {
        end -= s[..end].chars().next_back().map_or(1, char::len_utf8);
    }
    let lead = if start > 0 && !s[..start].trim().is_empty() {
        "…"
    } else {
        ""
    };
    let tail = if end < s.len() && !s[end..].trim().is_empty() {
        "…"
    } else {
        ""
    };
    let mut out = String::from(lead);
    out.extend(s[start..end].chars().map(|c| {
        if c.is_whitespace() && c.len_utf8() == 1 {
            ' '
        } else {
            c
        }
    }));
    out.push_str(tail);
    let marks = words
        .iter()
        .filter_map(|w| {
            let (a, b) = (w.start - para.start, w.end - para.start);
            (a >= start && b <= end).then(|| lead.len() + (a - start)..lead.len() + (b - start))
        })
        .collect();
    (out, marks)
}
