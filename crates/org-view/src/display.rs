//! Display lines: what a row shows, with spans and raw/display offset maps.
use crate::inline::{InlineObject, config_for, inline_objects_with};
use crate::lines::{LineKind, Lines};
use crate::rows::{Row, RowKind};
use org_core::Document;
use orgize::ParseConfig;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Stars,
    Heading(usize),
    Todo,
    Done,
    Priority,
    Tag,
    Planning,
    Timestamp,
    KeywordKey,
    KeywordValue,
    Title,
    DrawerName,
    PropertyKey,
    PropertyValue,
    BlockDelim,
    Block,
    Table,
    Comment,
    Link,
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Verbatim,
    Ellipsis,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    /// Display bytes.
    pub range: Range<usize>,
    pub face: Face,
    pub chip: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayLine {
    pub text: String,
    pub spans: Vec<Span>,
    /// `(display start, raw start, len)` of each shown run.
    pub segs: Vec<(usize, usize, usize)>,
    /// Raw start of the row's line; synthetic display bytes map here.
    pub line_start: usize,
}

impl DisplayLine {
    /// Display byte to raw byte. Synthetic bytes map to the line start; the end maps to the end
    /// of the last shown run.
    pub fn raw_of(&self, display: usize) -> usize {
        let i = self.segs.partition_point(|s| s.0 + s.2 <= display);
        if let Some(&(ds, rs, _)) = self.segs.get(i) {
            if ds <= display {
                return rs + (display - ds);
            }
        }
        if display >= self.text.len() {
            return self.segs.last().map_or(self.line_start, |s| s.1 + s.2);
        }
        // A synthetic byte: a chip's pad goes to the raw byte next to it (the next run's start, else
        // the previous run's end); other synthetic text keeps mapping to the line start.
        if self.is_pad(display) {
            if let Some(&(_, rs, _)) = self.segs.get(i) {
                return rs;
            }
            if let Some(&(_, rs, n)) = self.segs.last() {
                return rs + n;
            }
        }
        self.line_start
    }

    /// Whether display byte `d` is a pad (a synthetic space at the end of a padded chip face).
    fn is_pad(&self, d: usize) -> bool {
        self.spans.iter().any(|s| {
            s.chip
                && matches!(s.face, Face::Todo | Face::Done | Face::Priority | Face::Tag)
                && (d == s.range.start || d + 1 == s.range.end)
        })
    }

    /// Raw byte to display byte (hidden raw bytes go to the next shown byte).
    pub fn display_of(&self, raw: usize) -> usize {
        match self.segs.iter().find(|s| raw < s.1 + s.2) {
            None => self.text.len(),
            Some(&(ds, rs, _)) => ds + raw.saturating_sub(rs),
        }
    }
}

/// What a point move changes in one row's hidden inline text (raw byte ranges).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevealChange {
    /// Objects were entered: `ranges` are the markers now shown. Else they were left and `ranges`
    /// are the objects, whose markers are now concealed.
    pub entered: bool,
    pub ranges: Vec<Range<usize>>,
}

/// Maximum chunk size for inline parsing.
const CHUNK: usize = 16 * 1024;

struct Entry {
    kind: RowKind,
    ranges: Vec<Range<usize>>,
    mask: Vec<bool>,
    line: Rc<DisplayLine>,
}

/// What the display hides. `Styler::new()` uses the default: nothing extra hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DisplayOptions {
    pub hide_stars: bool,
    pub show_markup: bool,
}

#[derive(Debug, Default)]
pub struct Styler {
    opts: DisplayOptions,
    cfg: Option<ParseConfig>,
    lines: HashMap<usize, Entry>,
    /// First line of a chunk -> (last line, objects).
    chunks: BTreeMap<usize, (usize, Rc<Vec<InlineObject>>)>,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Entry({:?})", self.kind)
    }
}

/// The most styled lines the cache keeps: many times a viewport, small enough that an edit's sweep is nothing.
const CACHE_CAP: usize = 4096;

fn in_run(lines: &Lines, k: usize) -> bool {
    matches!(lines.lines[k].kind, LineKind::Text | LineKind::Table)
}

fn is_long(lines: &Lines, k: usize) -> bool {
    lines.lines[k].end - lines.lines[k].start > CHUNK
}

/// First and last line of the chunk holding Text/Table line `idx`.
fn chunk_lines(lines: &Lines, idx: usize) -> (usize, usize) {
    let mut r0 = idx;
    while r0 > 0 && in_run(lines, r0 - 1) {
        r0 -= 1;
    }
    let run_start = lines.lines[r0].start;
    let k = (lines.lines[idx].start - run_start) / CHUNK;
    let t = run_start + k * CHUNK;
    let a = r0 + lines.lines[r0..=idx].partition_point(|l| l.start < t);
    let mut s = a;
    for j in (a..=idx).rev() {
        if is_long(lines, j) {
            s = if j == idx { idx } else { j + 1 };
            break;
        }
    }
    if is_long(lines, idx) {
        return (idx, idx);
    }
    let t_next = run_start + (k + 1) * CHUNK;
    let mut e = idx + 1;
    while e < lines.lines.len()
        && in_run(lines, e)
        && lines.lines[e].start < t_next
        && !is_long(lines, e)
    {
        e += 1;
    }
    (s, e - 1)
}

#[derive(Default)]
struct B {
    text: String,
    spans: Vec<Span>,
    segs: Vec<(usize, usize, usize)>,
}

impl B {
    fn push(&mut self, s: &str, raw: Option<usize>, face: Face, chip: bool) {
        if s.is_empty() {
            return;
        }
        let ds = self.text.len();
        self.text.push_str(s);
        if let Some(rs) = raw {
            match self.segs.last_mut() {
                Some(l) if l.0 + l.2 == ds && l.1 + l.2 == rs => l.2 += s.len(),
                _ => self.segs.push((ds, rs, s.len())),
            }
        }
        match self.spans.last_mut() {
            Some(l) if l.range.end == ds && l.face == face && l.chip == chip => {
                l.range.end += s.len()
            }
            _ => self.spans.push(Span {
                range: ds..ds + s.len(),
                face,
                chip,
            }),
        }
    }
    fn raw(&mut self, t: &str, r: Range<usize>, face: Face, chip: bool) {
        if r.start < r.end {
            if let Some(s) = t.get(r.clone()) {
                self.push(s, Some(r.start), face, chip);
            }
        }
    }
    fn synth(&mut self, s: &str, face: Face, chip: bool) {
        self.push(s, None, face, chip);
    }
    /// A chip: the raw range padded with one synthetic space at each end, inside the chip span (the
    /// pads are display only; the raw bytes around the chip stay outside it).
    fn chip(&mut self, t: &str, r: Range<usize>, face: Face) {
        if r.start < r.end && t.get(r.clone()).is_some() {
            self.synth(" ", face, true);
            self.raw(t, r, face, true);
            self.synth(" ", face, true);
        }
    }
    /// Raw range shown with the inline objects applied.
    fn objs(
        &mut self,
        t: &str,
        r: Range<usize>,
        base: Face,
        objs: &[&InlineObject],
        revealed: &[bool],
    ) {
        let mut pts = vec![r.start, r.end];
        for o in objs {
            for p in [o.raw.start, o.raw.end]
                .into_iter()
                .chain(o.hidden.iter().flat_map(|h| [h.start, h.end]))
            {
                if p > r.start && p < r.end {
                    pts.push(p);
                }
            }
        }
        pts.sort_unstable();
        pts.dedup();
        // Sweep the windows in order with the set of objects covering them: linear in objects.
        let mut order: Vec<usize> = (0..objs.len()).collect();
        order.sort_by_key(|&i| objs[i].raw.start);
        let mut next = 0;
        let mut active: Vec<usize> = Vec::new();
        for w in pts.windows(2) {
            let (a, b) = (w[0], w[1]);
            while next < order.len() && objs[order[next]].raw.start <= a {
                active.push(order[next]);
                next += 1;
            }
            active.retain(|&i| objs[i].raw.end > a);
            let hidden = active
                .iter()
                .any(|&i| !revealed[i] && objs[i].hidden.iter().any(|h| h.start <= a && b <= h.end));
            if hidden {
                continue;
            }
            let mut face = base;
            if let Some(&i) = active.iter().max() {
                if b <= objs[i].raw.end {
                    face = objs[i].kind;
                }
            }
            self.raw(t, a..b, face, false);
        }
    }
}

/// The chunk's objects that show on line `idx` (a heading: in its title).
fn on_line<'a>(doc: &Document, lines: &Lines, idx: usize, all: &'a Option<Rc<Vec<InlineObject>>>) -> Vec<&'a InlineObject> {
    let li = &lines.lines[idx];
    let span = match li.kind {
        LineKind::Heading(hi) => doc.outline.headlines[hi].title.clone(),
        _ => li.start..li.end,
    };
    all.iter().flat_map(|v| v.iter()).filter(|o| o.raw.start < span.end && o.raw.end > span.start).collect()
}

fn trim_start(t: &str, from: usize, to: usize) -> usize {
    let s = &t[from..to];
    from + (s.len() - s.trim_start_matches([' ', '\t']).len())
}

fn heading(
    doc: &Document,
    b: &mut B,
    hi: usize,
    ls: usize,
    le: usize,
    objs: &[&InlineObject],
    revealed: &[bool],
    hide_stars: bool,
    markup: bool,
) {
    let t = doc.text.as_str();
    let h = &doc.outline.headlines[hi];
    let stars_end = (ls + h.level).min(le);
    let mut pos = stars_end;
    if hide_stars {
        // Stars and the one space after them are a hidden raw range, clamped to the line end.
        if t.as_bytes().get(stars_end) == Some(&b' ') && stars_end < le {
            pos = stars_end + 1;
        }
    } else {
        b.raw(t, ls..stars_end, Face::Stars, false);
    }
    let comps: [(Option<&Range<usize>>, u8); 4] = [
        (h.keyword.as_ref(), 0),
        (h.priority.as_ref(), 1),
        (Some(&h.title), 2),
        (h.tags.as_ref(), 3),
    ];
    for (r, which) in comps {
        let Some(r) = r else { continue };
        if r.start < pos || r.end > le || r.start > r.end {
            continue;
        }
        b.raw(t, pos..r.start, Face::Plain, false);
        match which {
            0 => {
                let done = doc.settings.is_done(&t[r.clone()]);
                b.chip(t, r.clone(), if done { Face::Done } else { Face::Todo });
            }
            1 => b.chip(t, r.clone(), Face::Priority),
            2 => b.objs(t, r.clone(), Face::Heading(h.level), objs, revealed),
            _ if markup => b.chip(t, r.clone(), Face::Tag),
            _ => {
                let s = &t[r.clone()];
                let mut at = 0;
                for part in s.split(':') {
                    let ps = r.start + at;
                    if !part.is_empty() {
                        b.chip(t, ps..ps + part.len(), Face::Tag);
                    }
                    at += part.len();
                    if at < s.len() {
                        if at > 0 && at + 1 < s.len() {
                            b.push(" ", Some(r.start + at), Face::Plain, false);
                        }
                        at += 1;
                    }
                }
            }
        }
        pos = r.end;
    }
    b.raw(t, pos..le, Face::Plain, false);
}

fn planning(b: &mut B, t: &str, ls: usize, le: usize) {
    let mut pos = ls;
    while pos < le {
        let rest = &t[pos..le];
        let kw = ["SCHEDULED:", "DEADLINE:", "CLOSED:"]
            .iter()
            .find(|k| rest.starts_with(**k));
        if let Some(k) = kw {
            b.raw(t, pos..pos + k.len(), Face::Planning, false);
            pos += k.len();
            continue;
        }
        let first = rest.chars().next().unwrap();
        let close = match first {
            '<' => Some('>'),
            '[' => Some(']'),
            _ => None,
        };
        if let Some(c) = close {
            if let Some(n) = rest.find(c) {
                b.raw(t, pos..pos + n + 1, Face::Timestamp, true);
                pos += n + 1;
                continue;
            }
        }
        let n = if first.is_whitespace() {
            rest.find(|c: char| !c.is_whitespace())
        } else {
            rest.char_indices()
                .skip(1)
                .find(|(_, c)| c.is_whitespace() || *c == '<' || *c == '[')
                .map(|x| x.0)
        }
        .unwrap_or(rest.len());
        b.raw(t, pos..pos + n, Face::Plain, false);
        pos += n;
    }
}

/// `:NAME:`-style line: the key including colons, then the rest.
fn colon_key(b: &mut B, t: &str, ls: usize, le: usize, key: Face, val: Face) {
    let s = trim_start(t, ls, le);
    b.raw(t, ls..s, Face::Plain, false);
    let rest = &t[s..le];
    let end = rest
        .strip_prefix(':')
        .and_then(|r| r.find(':'))
        .map_or(0, |n| n + 2);
    b.raw(t, s..s + end, key, false);
    let vs = trim_start(t, s + end, le);
    b.raw(t, s + end..vs, Face::Plain, false);
    b.raw(t, vs..le, val, false);
}

fn build(
    doc: &Document,
    lines: &Lines,
    row: &Row,
    objs: &[&InlineObject],
    revealed: &[bool],
    hide_stars: bool,
    markup: bool,
) -> DisplayLine {
    let t = doc.text.as_str();
    let li = &lines.lines[row.line];
    let (ls, le) = (li.start, li.end);
    let mut b = B::default();
    match li.kind {
        LineKind::Heading(hi) => {
            heading(doc, &mut b, hi, ls, le, objs, revealed, hide_stars, markup);
            if row.kind == RowKind::FoldedHeading {
                b.synth(" …", Face::Ellipsis, false);
            }
        }
        LineKind::Planning(_) => planning(&mut b, t, ls, le),
        LineKind::PropertiesBegin(_) | LineKind::DrawerBegin => {
            let s = trim_start(t, ls, le);
            if let RowKind::FoldedDrawer { entries } = row.kind {
                let rest = &t[s..le];
                let name = rest
                    .strip_prefix(':')
                    .and_then(|r| r.find(':'))
                    .unwrap_or(0);
                b.raw(t, s + 1..s + 1 + name, Face::DrawerName, true);
                b.synth(&format!(" ({entries})"), Face::DrawerName, true);
            } else {
                b.raw(t, ls..s, Face::Plain, false);
                b.raw(t, s..le, Face::DrawerName, false);
            }
        }
        LineKind::DrawerEnd => b.raw(t, ls..le, Face::DrawerName, false),
        LineKind::Property => colon_key(&mut b, t, ls, le, Face::PropertyKey, Face::PropertyValue),
        LineKind::DrawerBody | LineKind::Blank => b.raw(t, ls..le, Face::Plain, false),
        LineKind::Keyword => {
            let s = trim_start(t, ls, le);
            b.raw(t, ls..s, Face::Plain, false);
            let rest = &t[s..le];
            match rest.find(':') {
                Some(c) => {
                    let key = &rest[2..c];
                    b.raw(t, s..s + c + 1, Face::KeywordKey, false);
                    let vs = trim_start(t, s + c + 1, le);
                    b.raw(t, s + c + 1..vs, Face::Plain, false);
                    let f = if key.eq_ignore_ascii_case("TITLE") {
                        Face::Title
                    } else {
                        Face::KeywordValue
                    };
                    b.raw(t, vs..le, f, false);
                }
                None => b.raw(t, s..le, Face::KeywordKey, false),
            }
        }
        LineKind::BlockBegin(_) | LineKind::BlockEnd(_) => {
            b.raw(t, ls..le, Face::BlockDelim, false)
        }
        LineKind::BlockBody(_) | LineKind::FixedWidth => b.raw(t, ls..le, Face::Block, false),
        LineKind::Comment => b.raw(t, ls..le, Face::Comment, false),
        LineKind::Table => b.objs(t, ls..le, Face::Table, objs, revealed),
        LineKind::Text => b.objs(t, ls..le, Face::Plain, objs, revealed),
    }
    DisplayLine {
        text: b.text,
        spans: b.spans,
        segs: b.segs,
        line_start: ls,
    }
}

impl Styler {
    pub fn new() -> Styler {
        Styler::default()
    }

    pub fn with_options(o: DisplayOptions) -> Styler {
        Styler { opts: o, ..Styler::default() }
    }

    pub fn set_options(&mut self, o: DisplayOptions) {
        self.opts = o;
        self.lines.clear();
    }

    fn chunk_objects(
        &mut self,
        doc: &Document,
        lines: &Lines,
        idx: usize,
    ) -> Option<Rc<Vec<InlineObject>>> {
        let (first, last, range) = match lines.lines[idx].kind {
            LineKind::Heading(hi) => (idx, idx, doc.outline.headlines[hi].title.clone()),
            LineKind::Text | LineKind::Table => {
                if let Some((_, (l, o))) = self.chunks.range(..=idx).next_back() {
                    if *l >= idx {
                        return Some(o.clone());
                    }
                }
                let (f, l) = chunk_lines(lines, idx);
                (f, l, lines.lines[f].start..lines.lines[l].end)
            }
            _ => return None,
        };
        if let Some((l, o)) = self.chunks.get(&first) {
            if *l == last {
                return Some(o.clone());
            }
        }
        let cfg = self.cfg.get_or_insert_with(|| config_for(doc));
        let objs = Rc::new(inline_objects_with(cfg, doc, range));
        self.chunks.insert(first, (last, objs.clone()));
        Some(objs)
    }

    pub fn line(
        &mut self,
        doc: &Document,
        lines: &Lines,
        row: &Row,
        point: Option<usize>,
    ) -> Rc<DisplayLine> {
        let rev = |r: &Range<usize>| point.is_some_and(|p| r.start <= p && p < r.end);
        let hide = self.opts.hide_stars && !self.opts.show_markup;
        let markup = self.opts.show_markup;
        if let Some(e) = self.lines.get(&row.line) {
            if e.kind == row.kind && e.ranges.iter().map(rev).eq(e.mask.iter().copied()) {
                return e.line.clone();
            }
        }
        // Only drawn rows are ever asked for, but a long scroll would leave every line it passed in here, and
        // each edit walks the cache. Past the cap, start over: the few drawn rows are restyled once.
        if self.lines.len() >= CACHE_CAP {
            self.lines.clear();
            self.chunks.clear();
        }
        let all = self.chunk_objects(doc, lines, row.line);
        let sel = on_line(doc, lines, row.line, &all);
        let ranges: Vec<Range<usize>> = sel.iter().map(|o| o.raw.clone()).collect();
        let mask: Vec<bool> = ranges.iter().map(rev).collect();
        let revealed: Vec<bool> = if markup { vec![true; sel.len()] } else { mask.clone() };
        let d = Rc::new(build(doc, lines, row, &sel, &revealed, hide, markup));
        self.lines.insert(
            row.line,
            Entry {
                kind: row.kind,
                ranges,
                mask,
                line: d.clone(),
            },
        );
        d
    }

    /// What moving the point from `from` to `to` reveals or conceals on `row`; `None` when its
    /// shown text stays the same. A row that both gains and loses markers reports the gain. Looks
    /// only at the row's chunk, and leaves the cached line alone.
    pub fn reveal_change(&mut self, doc: &Document, lines: &Lines, row: &Row, from: usize, to: usize) -> Option<RevealChange> {
        if self.opts.show_markup {
            return None;
        }
        let all = self.chunk_objects(doc, lines, row.line);
        let (mut entered, mut left) = (Vec::new(), Vec::new());
        for o in on_line(doc, lines, row.line, &all).into_iter().filter(|o| !o.hidden.is_empty()) {
            match (o.raw.contains(&from), o.raw.contains(&to)) {
                (false, true) => entered.extend(o.hidden.iter().cloned()),
                (true, false) => left.push(o.raw.clone()),
                _ => {}
            }
        }
        if !entered.is_empty() {
            Some(RevealChange { entered: true, ranges: entered })
        } else {
            (!left.is_empty()).then_some(RevealChange { entered: false, ranges: left })
        }
    }

    /// The link (or bare URL) object covering raw `offset`, from the cached chunk objects (headings included).
    pub fn link_at(&mut self, doc: &Document, lines: &Lines, offset: usize) -> Option<InlineObject> {
        if lines.lines.is_empty() {
            return None;
        }
        let objs = self.chunk_objects(doc, lines, lines.line_at(offset))?;
        objs.iter().find(|o| o.kind == Face::Link && o.raw.start <= offset && offset < o.raw.end).cloned()
    }

    /// Drop what an edit may have changed: cached lines from the region's first line on, and the
    /// chunks reaching it. `full` (whole document re-parsed) clears everything, config included.
    pub fn apply_edit(&mut self, lc: &crate::LinesChange, full: bool) {
        if full {
            self.lines.clear();
            self.chunks.clear();
            self.cfg = None;
            return;
        }
        let from = lc.old.start;
        self.lines.retain(|k, _| *k < from);
        self.chunks.retain(|_, (l, _)| *l < from);
    }

    pub fn invalidate_lines(&mut self, lines: Range<usize>) {
        self.lines.retain(|k, _| !lines.contains(k));
        self.chunks
            .retain(|f, (l, _)| *l < lines.start || *f >= lines.end);
    }
}
