//! Orderless matcher: space-separated components, each with an optional dispatcher.

use crate::fold::{fold, fold_with_map};
use nucleo_matcher::pattern::{Atom, AtomKind, CaseMatching, Normalization};
use nucleo_matcher::{Config, Matcher as Nucleo, Utf32Str};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Any,
    Literal,
    Start,
    End,
    Flex,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub needle: String,
    pub kind: Kind,
    pub exclude: bool,
    pub fold: bool,
    pub case_sensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pattern {
    pub components: Vec<Component>,
}

impl Pattern {
    pub fn parse(input: &str) -> Pattern {
        let mut components = Vec::new();
        for word in input.split(' ').filter(|w| !w.is_empty()) {
            let mut rest = word;
            let (mut exclude, mut literal, mut start, mut flex, mut fold) =
                (false, false, false, false, false);
            while let Some(c) = rest.chars().next() {
                let flag = match c {
                    '!' => &mut exclude,
                    '=' => &mut literal,
                    '^' => &mut start,
                    '~' => &mut flex,
                    '%' => &mut fold,
                    _ => break,
                };
                if *flag {
                    break;
                }
                *flag = true;
                rest = &rest[1..];
            }
            let (needle, end) = match rest.strip_suffix('$') {
                Some(n) => (n, true),
                None => (rest, false),
            };
            if needle.is_empty() {
                continue;
            }
            let kind = if end {
                Kind::End
            } else if start {
                Kind::Start
            } else if literal {
                Kind::Literal
            } else if flex {
                Kind::Flex
            } else {
                Kind::Any
            };
            components.push(Component {
                needle: needle.to_string(),
                kind,
                exclude,
                fold,
                case_sensitive: needle.chars().any(char::is_uppercase),
            });
        }
        Pattern { components }
    }

    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub range: Range<usize>,
    pub component: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub index: u32,
    pub score: u32,
    pub marks: Vec<Mark>,
}

/// literal, prefixes, initialism, flex
pub const STYLE_SCORE: [u32; 4] = [400_000, 300_000, 200_000, 100_000];

/// One component prepared once per pattern: nucleo atoms and our own needle forms.
struct Prepared {
    comp: Component,
    /// Case-sensitive for our own styles (never when folding: folding lower-cases).
    cs: bool,
    lit: Atom,
    flex: Atom,
    anchor: Option<Atom>,
    parts: Vec<Vec<char>>,
    chars: Vec<char>,
}

fn prepare(p: &Pattern) -> Vec<Prepared> {
    p.components
        .iter()
        .map(|c| {
            let needle = if c.fold {
                fold(&c.needle)
            } else {
                c.needle.clone()
            };
            let cs = c.case_sensitive && !c.fold;
            let case = if cs {
                CaseMatching::Respect
            } else {
                CaseMatching::Ignore
            };
            let norm = if c.fold {
                Normalization::Smart
            } else {
                Normalization::Never
            };
            let atom = |k| Atom::new(&needle, case, norm, k, false);
            let lc = |s: &str| -> Vec<char> { s.chars().map(|x| lower(x, cs)).collect() };
            let parts: Vec<Vec<char>> = needle
                .split('-')
                .filter(|x| !x.is_empty())
                .map(lc)
                .collect();
            Prepared {
                comp: c.clone(),
                cs,
                lit: atom(AtomKind::Substring),
                flex: atom(AtomKind::Fuzzy),
                anchor: match c.kind {
                    Kind::Start => Some(atom(AtomKind::Prefix)),
                    Kind::End => Some(atom(AtomKind::Postfix)),
                    _ => None,
                },
                parts: if parts.len() >= 2 { parts } else { Vec::new() },
                chars: lc(&needle),
            }
        })
        .collect()
}

fn lower(c: char, cs: bool) -> char {
    if cs {
        c
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

type Found = (u32, Vec<Range<usize>>);

pub struct Matcher {
    nuc: Nucleo,
    buf: Vec<char>,
    idx: Vec<u32>,
    words: Vec<usize>,
}

impl Default for Matcher {
    fn default() -> Self {
        Self::new()
    }
}

fn push_range(out: &mut Vec<Range<usize>>, r: Range<usize>) {
    match out.last_mut() {
        Some(last) if last.end >= r.start => last.end = last.end.max(r.end),
        _ => out.push(r),
    }
}

impl Matcher {
    pub fn new() -> Matcher {
        Matcher {
            nuc: Nucleo::new(Config::DEFAULT),
            buf: Vec::new(),
            idx: Vec::new(),
            words: Vec::new(),
        }
    }

    pub fn matches(&mut self, p: &Pattern, text: &str) -> Option<(u32, Vec<Mark>)> {
        self.matches_prepared(&prepare(p), text)
    }

    fn matches_prepared(&mut self, ps: &[Prepared], text: &str) -> Option<(u32, Vec<Mark>)> {
        let mut folded: Option<(String, Vec<usize>)> = None;
        let mut score = 0u32;
        let mut marks = Vec::new();
        for (i, pc) in ps.iter().enumerate() {
            let found = if pc.comp.fold {
                let (f, map) = folded.get_or_insert_with(|| fold_with_map(text));
                self.component(pc, f).map(|(s, rs)| {
                    let mut out: Vec<Range<usize>> = Vec::new();
                    for r in rs {
                        let last = map[r.end - 1];
                        let len = text[last..].chars().next().map_or(1, char::len_utf8);
                        push_range(&mut out, map[r.start]..last + len);
                    }
                    (s, out)
                })
            } else {
                self.component(pc, text)
            }?;
            score += found.0;
            for range in found.1 {
                marks.push(Mark {
                    range,
                    component: (i % 4) as u8,
                });
            }
        }
        marks.sort_by_key(|m| (m.range.start, m.range.end));
        Some((score, marks))
    }

    fn atom(&mut self, atom: &Atom, h: &str, style: usize) -> Option<Found> {
        let hay = Utf32Str::new(h, &mut self.buf);
        self.idx.clear();
        let s = atom.indices(hay, &mut self.nuc, &mut self.idx)? as u32;
        self.idx.sort_unstable();
        self.idx.dedup();
        let mut out = Vec::new();
        if h.is_ascii() {
            for &i in &self.idx {
                push_range(&mut out, i as usize..i as usize + 1);
            }
        } else {
            let mut it = self.idx.iter().copied().peekable();
            for (n, (b, c)) in h.char_indices().enumerate() {
                match it.peek() {
                    Some(&i) if i as usize == n => {
                        push_range(&mut out, b..b + c.len_utf8());
                        it.next();
                    }
                    Some(_) => {}
                    None => break,
                }
            }
        }
        Some((STYLE_SCORE[style] + s, out))
    }

    fn component(&mut self, pc: &Prepared, h: &str) -> Option<Found> {
        if pc.comp.exclude {
            let hay = Utf32Str::new(h, &mut self.buf);
            return match pc.lit.score(hay, &mut self.nuc) {
                Some(_) => None,
                None => Some((0, Vec::new())),
            };
        }
        match pc.comp.kind {
            Kind::Literal => self.atom(&pc.lit, h, 0),
            Kind::Flex => self.atom(&pc.flex, h, 3),
            Kind::Start | Kind::End => self.atom(pc.anchor.as_ref()?, h, 0),
            Kind::Any => self
                .atom(&pc.lit, h, 0)
                .or_else(|| self.prefixes(pc, h))
                .or_else(|| self.initialism(pc, h))
                .or_else(|| self.atom(&pc.flex, h, 3)),
        }
    }

    fn word_starts(&mut self, h: &str) {
        self.words.clear();
        let mut prev_alnum = false;
        for (b, c) in h.char_indices() {
            let a = c.is_alphanumeric();
            if a && !prev_alnum {
                self.words.push(b);
            }
            prev_alnum = a;
        }
    }

    fn prefixes(&mut self, pc: &Prepared, h: &str) -> Option<Found> {
        if pc.parts.is_empty() {
            return None;
        }
        self.word_starts(h);
        let mut out = Vec::new();
        let mut w = 0;
        for part in &pc.parts {
            loop {
                let &start = self.words.get(w)?;
                w += 1;
                let mut end = start;
                let mut it = h[start..].chars();
                let ok = part.iter().all(|&pch| match it.next() {
                    Some(c) if lower(c, pc.cs) == pch => {
                        end += c.len_utf8();
                        true
                    }
                    _ => false,
                });
                if ok {
                    push_range(&mut out, start..end);
                    break;
                }
            }
        }
        Some((STYLE_SCORE[1], out))
    }

    fn initialism(&mut self, pc: &Prepared, h: &str) -> Option<Found> {
        if pc.chars.len() < 2 {
            return None;
        }
        self.word_starts(h);
        let mut out = Vec::new();
        let mut need = pc.chars.iter();
        let mut want = need.next();
        for &start in &self.words {
            let Some(&n) = want else { break };
            let c = h[start..].chars().next()?;
            if lower(c, pc.cs) == n {
                push_range(&mut out, start..start + c.len_utf8());
                want = need.next();
            }
        }
        want.is_none().then_some((STYLE_SCORE[2], out))
    }
}

pub fn filter(p: &Pattern, texts: &[&str]) -> Vec<Match> {
    if p.is_empty() {
        return (0..texts.len() as u32)
            .map(|index| Match {
                index,
                score: 0,
                marks: Vec::new(),
            })
            .collect();
    }
    let ps = prepare(p);
    let mut m = Matcher::new();
    texts
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            m.matches_prepared(&ps, t).map(|(score, marks)| Match {
                index: i as u32,
                score,
                marks,
            })
        })
        .collect()
}
