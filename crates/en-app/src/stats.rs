//! Writing stats: word and character counts of an Org document's prose, and word goals. Pure: no
//! GPUI, no IO, and the document is never changed.
//!
//! Counted: heading titles (without stars, TODO keyword, priority, tags) and the body's prose,
//! lists, tables and quote, center, verse and example blocks. Skipped: `#+KEYWORD:` lines, closed
//! drawers, the planning line, comments, the bodies of closed `src`, `export` and `comment` blocks,
//! list bullets, counters and checkboxes, table pipes and rule lines. As in the viewer, a block or
//! drawer is closed only before the next headline; an unclosed one is plain text and counts.
//!
//! A link counts what Org displays: its label, or the target when there is none (`[[target]]`).
//! Example blocks are literal, so nothing in them is markup; verse blocks keep only links. Emphasis
//! markers are counted as characters.
//!
//! `chars` are the Unicode scalars of the counted text: spaces inside a line (or table cell) count;
//! line endings and each line's or cell's leading and trailing blanks do not, so LF and CRLF files
//! count the same. A word is a whitespace run with at least one alphanumeric character.
//!
//! Offsets are bytes into the document's text. Work is section by section (a heading's own entry,
//! up to the next headline of any level), so counting a range reads only the sections it touches.
use org_core::{context_at, heading_index_at, Defaults, Document, LineContext, Reparse};
use std::ops::Range;

const WORDS_PER_MINUTE: usize = 230;
const GOAL_KEYWORD: &str = "#+WORD_GOAL:";
const GOAL_PROPERTY: &str = "WORD_GOAL";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub words: usize,
    pub chars: usize,
    pub chars_no_space: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Goal {
    None,
    Words(usize),
    /// A goal is written but is not a positive whole number; the raw text.
    Invalid(String),
}

/// A selection longer than this is counted on a background thread.
pub const INLINE_SELECTION_BYTES: usize = 200 * 1024;

/// The selection's counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SelectionStats {
    #[default]
    None,
    /// Still being counted.
    Pending,
    Done(Counts),
}

impl SelectionStats {
    /// The word count as shown; nothing without a selection.
    pub fn words_text(&self) -> Option<String> {
        match self {
            SelectionStats::None => None,
            SelectionStats::Pending => Some("\u{2026}".into()),
            SelectionStats::Done(c) => Some(grouped(c.words)),
        }
    }
}

/// One section's share of the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Section {
    counts: Counts,
    /// Its last `#+WORD_GOAL:` value.
    goal: Option<String>,
}

impl Section {
    fn of(doc: &Document, section: usize) -> Section {
        Section { counts: counts_of(doc, section), goal: section_goal(doc, section).map(str::to_string) }
    }
}

/// The per-section counts of one document, kept current from the editor's `Reparse`s: `note` each one in
/// order, then `sync` with the document of the last. Totals and the file goal are read from the sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatsCache {
    version: u64,
    /// The preamble, then one per headline; `None` until `sync` counts it. Empty: count everything.
    sections: Vec<Option<Section>>,
    recounted: usize,
}

impl StatsCache {
    /// A full count of `doc`, which is text `version`.
    pub fn new(doc: &Document, version: u64) -> StatsCache {
        let mut cache = StatsCache { version, sections: Vec::new(), recounted: 0 };
        cache.sync(doc, version);
        cache
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// The edit that made text `version`: moves the sections and marks the re-scanned ones. A missed
    /// version or a full re-parse marks everything.
    pub fn note(&mut self, version: u64, r: &Reparse) {
        if version <= self.version {
            return;
        }
        let old = r.heads.start + 1..r.heads.end + 1;
        if r.full || version != self.version + 1 || old.end > self.sections.len() {
            self.sections.clear();
        } else {
            self.sections.splice(old, std::iter::repeat_n(None, r.new_heads));
            if r.old.start == 0 {
                self.sections[0] = None;
            }
        }
        self.version = version;
    }

    /// Counts what is marked, from `doc`, which is text `version`; everything when the noted edits do not
    /// lead to that version.
    pub fn sync(&mut self, doc: &Document, version: u64) {
        let len = doc.outline.headlines.len() + 1;
        if self.version != version || self.sections.len() != len {
            self.sections = vec![None; len];
            self.version = version;
        }
        let mut counted = 0;
        for (i, slot) in self.sections.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(Section::of(doc, i));
                counted += 1;
            }
        }
        if counted > 0 {
            self.recounted = counted;
        }
    }

    /// The preamble's counts, then one per headline.
    pub fn sections(&self) -> Vec<Counts> {
        self.sections.iter().flatten().map(|s| s.counts).collect()
    }

    pub fn total(&self) -> Counts {
        self.sum(0..self.sections.len())
    }

    /// The counts of the sections in `range` (0 is the preamble), without allocating.
    pub fn sum(&self, range: Range<usize>) -> Counts {
        let end = range.end.min(self.sections.len());
        self.sections[range.start.min(end)..end].iter().flatten().fold(Counts::default(), |t, s| Counts {
            words: t.words + s.counts.words,
            chars: t.chars + s.counts.chars,
            chars_no_space: t.chars_no_space + s.counts.chars_no_space,
        })
    }

    /// The file's goal.
    pub fn goal(&self) -> Goal {
        to_goal(self.sections.iter().rev().flatten().find_map(|s| s.goal.as_deref()))
    }

    /// How many sections the last count read.
    pub fn recounted(&self) -> usize {
        self.recounted
    }
}

/// Counts of the text in `from..to`. A word cut by an end of the range counts if the part inside
/// has an alphanumeric character.
pub fn count_range(doc: &Document, from: usize, to: usize) -> Counts {
    let to = to.min(doc.text.len());
    let mut counter = Counter::new(from..to);
    if from < to {
        let mut section = heading_index_at(&doc.outline, from).map_or(0, |i| i + 1);
        while section <= doc.outline.headlines.len() && section_range(doc, section).start < to {
            count_section(doc, section, &mut counter);
            section += 1;
        }
    }
    counter.counts
}

/// The preamble's counts, then one entry per headline for its own entry (not its subtree), so the
/// entries add up to the whole file's counts.
pub fn section_counts(doc: &Document) -> Vec<Counts> {
    (0..=doc.outline.headlines.len()).map(|section| counts_of(doc, section)).collect()
}

fn counts_of(doc: &Document, section: usize) -> Counts {
    let mut counter = Counter::new(0..doc.text.len());
    count_section(doc, section, &mut counter);
    counter.counts
}

/// Reading time in minutes, rounded up.
pub fn reading_time(words: usize) -> usize {
    words.div_ceil(WORDS_PER_MINUTE)
}

/// The goal of headline `heading` (its own `:WORD_GOAL:` property, never inherited), or with `None`
/// the file's (`#+WORD_GOAL:`, the last one outside blocks).
pub fn goal(doc: &Document, heading: Option<usize>) -> Goal {
    let raw = match heading {
        Some(i) => doc.property(Some(i), GOAL_PROPERTY),
        None => file_goal(doc),
    };
    to_goal(raw)
}

fn to_goal(raw: Option<&str>) -> Goal {
    match raw {
        None => Goal::None,
        Some(raw) => parse_goal(raw).map_or_else(|| Goal::Invalid(raw.to_string()), Goal::Words),
    }
}

/// The goal ring's text.
pub fn ring_text(words: usize, goal: usize) -> String {
    if words >= goal {
        format!("{} words, goal {} reached", grouped(words), grouped(goal))
    } else {
        format!("{} words of at least {}", grouped(words), grouped(goal))
    }
}

/// `n` with `,` between groups of three digits.
pub(crate) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A positive number: plain digits, or groups of three after the first, split by `,` or `_`.
fn parse_goal(raw: &str) -> Option<usize> {
    let separator = if raw.contains(',') { ',' } else { '_' };
    let groups: Vec<&str> = raw.split(separator).collect();
    let digits = |g: &&str| !g.is_empty() && g.bytes().all(|b| b.is_ascii_digit());
    let grouping = groups.len() == 1 || (groups[0].len() <= 3 && groups[1..].iter().all(|g| g.len() == 3));
    if !grouping || !groups.iter().all(digits) {
        return None;
    }
    groups.concat().parse().ok().filter(|&n| n > 0)
}

fn file_goal(doc: &Document) -> Option<&str> {
    (0..=doc.outline.headlines.len()).rev().find_map(|section| section_goal(doc, section))
}

/// The last `#+WORD_GOAL:` value of one section, outside blocks.
fn section_goal(doc: &Document, section: usize) -> Option<&str> {
    let lines = lines_of(&doc.text, section_range(doc, section));
    let mut found = None;
    let mut i = 0;
    while i < lines.len() {
        let line = doc.text[lines[i].clone()].trim();
        if let Some(end) = block_name(line).and_then(|name| block_end(&doc.text, &lines, i, name)) {
            i = end;
        } else if starts_ci(line, GOAL_KEYWORD) {
            found = Some(line[GOAL_KEYWORD.len()..].trim());
        }
        i += 1;
    }
    found
}

/// Section 0 is the preamble, section `i + 1` is headline `i` with its entry.
fn section_range(doc: &Document, section: usize) -> Range<usize> {
    let headlines = &doc.outline.headlines;
    let start = match section.checked_sub(1) {
        Some(i) => headlines[i].line_start,
        None if doc.outline.bom => '\u{FEFF}'.len_utf8(),
        None => 0,
    };
    start..headlines.get(section).map_or(doc.text.len(), |h| h.line_start)
}

/// The lines of `range` (which starts at a line start), without their `\n`.
fn lines_of(text: &str, range: Range<usize>) -> Vec<Range<usize>> {
    let mut start = range.start;
    text[range]
        .split_inclusive('\n')
        .map(|l| {
            let line = start..start + l.trim_end_matches(['\n', '\r']).len();
            start += l.len();
            line
        })
        .collect()
}

/// `line` without its leading and trailing blanks.
fn trimmed(text: &str, line: &Range<usize>) -> Range<usize> {
    let s = &text[line.clone()];
    let start = line.start + s.len() - s.trim_start().len();
    start..start + s.trim().len()
}

fn starts_ci(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

/// `NAME` of a `#+begin_NAME` line.
fn block_name(line: &str) -> Option<&str> {
    starts_ci(line, "#+begin_").then(|| line[8..].split([' ', '\t']).next().unwrap_or(""))
}

fn is_drawer_start(line: &str) -> bool {
    line.len() > 2
        && line.starts_with(':')
        && line.ends_with(':')
        && !line.eq_ignore_ascii_case(":END:")
        && line[1..line.len() - 1].bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// Index of the first line after `at` that is `closer` (blanks and case ignored).
fn closing_line(text: &str, lines: &[Range<usize>], at: usize, closer: &str) -> Option<usize> {
    (at + 1..lines.len()).find(|&j| text[lines[j].clone()].trim().eq_ignore_ascii_case(closer))
}

fn block_end(text: &str, lines: &[Range<usize>], at: usize, name: &str) -> Option<usize> {
    closing_line(text, lines, at, &format!("#+end_{name}"))
}

/// `#+KEY: value`.
fn is_keyword_line(line: &str) -> bool {
    line.strip_prefix("#+").is_some_and(|rest| rest.split([' ', '\t']).next().is_some_and(|key| key.contains(':')))
}

/// Whether the trimmed-at-the-end `line` is a list item or a table row, as `context_at` decides it.
/// The line is parsed alone: `context_at` on the document would re-scan the whole entry each time.
fn line_context(line: &str, defaults: &Defaults) -> LineContext {
    let first = line.trim_start().bytes().next();
    if !first.is_some_and(|b| matches!(b, b'|' | b'-' | b'+' | b'*' | b'0'..=b'9')) {
        return LineContext::Text;
    }
    context_at(&Document::parse(line.to_string(), defaults), 0)
}

/// Bytes of a list item's bullet, `[@n]` counter and checkbox at the start of `item` (trimmed).
fn marker_len(item: &str) -> usize {
    let blank = |c: char| c == ' ' || c == '\t';
    let after_bullet = item.find(blank).map_or("", |i| &item[i..]);
    let mut rest = after_bullet.trim_start_matches(blank);
    if rest.starts_with("[@") {
        if let Some(close) = rest.find(']') {
            rest = rest[close + 1..].trim_start_matches(blank);
        }
    }
    if let Some(after) = ["[ ]", "[X]", "[-]"].iter().find_map(|b| rest.strip_prefix(b)) {
        if after.is_empty() || after.starts_with(blank) {
            rest = after.trim_start_matches(blank);
        }
    }
    item.len() - rest.len()
}

fn count_section(doc: &Document, section: usize, counter: &mut Counter) {
    let text = doc.text.as_str();
    let heading = section.checked_sub(1).map(|i| &doc.outline.headlines[i]);
    let mut range = section_range(doc, section);
    let mut in_label = false;
    if let Some(h) = heading {
        counter.inline(text, h.title.clone(), &mut in_label, false);
        range.start = h.next_line;
    }
    let drawer = match heading {
        Some(h) => h.properties.as_ref(),
        None => doc.outline.file_properties.as_ref(),
    };
    let lines = lines_of(text, range);
    let defaults = Defaults::default();
    // `#+end_` lines of the quote-like blocks we are inside.
    let mut ends: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let at = i;
        i += 1;
        let line = lines[at].clone();
        let span = trimmed(text, &line);
        let t = &text[span.clone()];
        let planning = heading.and_then(|h| h.planning.as_ref()).is_some_and(|p| line.contains(&p.start));
        let in_drawer = drawer.is_some_and(|d| d.range.contains(&line.start));
        if t.is_empty() || planning || in_drawer || ends.contains(&at) {
            in_label = false;
        } else if in_label {
            counter.inline(text, span, &mut in_label, false);
        } else if let Some((name, end)) = block_name(t).and_then(|n| Some((n, block_end(text, &lines, at, n)?))) {
            let is = |names: &[&str]| names.iter().any(|n| name.eq_ignore_ascii_case(n));
            if is(&["src", "export", "comment"]) {
                i = end + 1;
            } else if is(&["example", "verse"]) {
                for body in &lines[at + 1..end] {
                    let span = trimmed(text, body);
                    if is(&["verse"]) {
                        counter.inline(text, span, &mut in_label, false);
                    } else {
                        counter.text(text, span);
                        counter.end_word();
                    }
                }
                in_label = false;
                i = end + 1;
            } else {
                ends.push(end);
            }
        } else if t == "#" || t.starts_with("# ") || is_keyword_line(t) {
            // Comment or keyword.
        } else if let Some(end) = is_drawer_start(t).then(|| closing_line(text, &lines, at, ":END:")).flatten() {
            i = end + 1;
        } else {
            // A label may run on only up to a blank line.
            // Looked ahead only on a line that opens a link, to keep long paragraphs linear.
            let may_open = t.contains("[[")
                && lines[i..].iter().map(|l| text[l.clone()].trim()).take_while(|l| !l.is_empty()).any(|l| l.contains("]]"));
            match line_context(&text[line.start..span.end], &defaults) {
                LineContext::TableRow => {
                    if !t.starts_with("|-") {
                        let mut from = span.start;
                        for cell in t.split('|') {
                            let lead = cell.len() - cell.trim_start().len();
                            let cell_span = from + lead..from + lead + cell.trim().len();
                            counter.inline(text, cell_span, &mut in_label, false);
                            from += cell.len() + 1;
                        }
                    }
                }
                LineContext::ListItem(_) => {
                    counter.inline(text, span.start + marker_len(t)..span.end, &mut in_label, may_open);
                }
                _ => counter.inline(text, span, &mut in_label, may_open),
            }
        }
    }
}

/// Counts the characters fed to it that lie inside `range`.
struct Counter {
    range: Range<usize>,
    counts: Counts,
    word: bool,
}

impl Counter {
    fn new(range: Range<usize>) -> Counter {
        Counter { range, counts: Counts::default(), word: false }
    }

    fn end_word(&mut self) {
        self.counts.words += usize::from(self.word);
        self.word = false;
    }

    fn text(&mut self, text: &str, span: Range<usize>) {
        for (offset, c) in text[span.clone()].char_indices() {
            if !self.range.contains(&(span.start + offset)) {
                continue;
            }
            self.counts.chars += 1;
            if c.is_whitespace() {
                self.end_word();
            } else {
                self.counts.chars_no_space += 1;
                self.word |= c.is_alphanumeric();
            }
        }
    }

    /// One line's (or cell's, or title's) text with links reduced to what they show; ends the last
    /// word. `in_label` carries a link label broken over lines; `may_open` says a later line can
    /// close one that starts here.
    fn inline(&mut self, text: &str, span: Range<usize>, in_label: &mut bool, may_open: bool) {
        let mut at = span.start;
        while at < span.end {
            let rest = &text[at..span.end];
            if *in_label {
                let close = rest.find("]]");
                self.text(text, at..at + close.unwrap_or(rest.len()));
                *in_label = close.is_none();
                at += close.map_or(rest.len(), |c| c + 2);
                continue;
            }
            let Some(open) = rest.find("[[") else {
                self.text(text, at..span.end);
                break;
            };
            self.text(text, at..at + open);
            at += open;
            let link = &text[at..span.end];
            let target_end = link[2..].find(['[', ']']).map(|i| i + 2).filter(|&i| i > 2);
            match target_end.map(|e| (e, &link[e..])) {
                Some((e, tail)) if tail.starts_with("]]") => {
                    self.text(text, at + 2..at + e);
                    at += e + 2;
                }
                Some((e, tail)) if tail.starts_with("][") && (may_open || tail[2..].contains("]]")) => {
                    *in_label = true;
                    at += e + 2;
                }
                // Not a link: the first bracket is text.
                _ => {
                    self.text(text, at..at + 1);
                    at += 1;
                }
            }
        }
        self.end_word();
    }
}
