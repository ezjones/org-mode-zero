use crate::drawer::drawer_lookup;
use crate::outline::Outline;
use crate::drawer::parse_file_drawer;
use crate::ops::Splice;
use crate::outline::Headline;
use crate::scan::{bom_len, first_line_crlf, link_outline, parse_outline, scan_headlines};
use crate::settings::{file_settings, Defaults, FileSettings};
use std::ops::Range;

/// What `Document::edit` re-scanned, so callers can patch their own tables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reparse {
    /// The re-scanned byte region in the old text.
    pub old: Range<usize>,
    /// Its length in the new text.
    pub new_len: usize,
    /// Headline indices replaced.
    pub heads: Range<usize>,
    /// How many headlines replaced them.
    pub new_heads: usize,
    /// The whole document was re-parsed: callers rebuild everything.
    pub full: bool,
}

fn shift(v: usize, delta: isize) -> usize {
    (v as isize + delta) as usize
}

fn shift_range(r: &mut Range<usize>, delta: isize) {
    r.start = shift(r.start, delta);
    r.end = shift(r.end, delta);
}

fn shift_headline(h: &mut Headline, delta: isize) {
    h.line_start = shift(h.line_start, delta);
    h.line_end = shift(h.line_end, delta);
    h.next_line = shift(h.next_line, delta);
    for r in [&mut h.keyword, &mut h.priority, &mut h.tags, &mut h.planning].into_iter().flatten() {
        shift_range(r, delta);
    }
    shift_range(&mut h.title, delta);
    if let Some(p) = &mut h.properties {
        shift_range(&mut p.range, delta);
        for e in &mut p.entries {
            shift_range(&mut e.line, delta);
        }
    }
}

fn line_start_of(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

fn line_end_of(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |i| at + i + 1)
}

/// Whether any line in `from..to` (widened to whole lines) starts with `#+` after blanks.
fn touches_keyword_line(text: &str, from: usize, to: usize) -> bool {
    let (from, to) = (line_start_of(text, from), line_end_of(text, to));
    let from = if from == 0 { bom_len(text) } else { from };
    text[from..to].split('\n').any(|l| l.trim_start_matches([' ', '\t']).starts_with("#+"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub text: String,
    pub settings: FileSettings,
    pub outline: Outline,
}

impl Document {
    pub fn parse(text: String, defaults: &Defaults) -> Document {
        let settings = file_settings(&text, defaults);
        let outline = parse_outline(&text, &settings);
        Document { text, settings, outline }
    }

    /// Node property of headline `idx`; `None` index means the file-level drawer.
    pub fn property(&self, idx: Option<usize>, key: &str) -> Option<&str> {
        let d = match idx {
            Some(i) => self.outline.headlines.get(i)?.properties.as_ref()?,
            None => self.outline.file_properties.as_ref()?,
        };
        drawer_lookup(d, key)
    }

    pub fn id(&self, idx: Option<usize>) -> Option<&str> {
        self.property(idx, "ID")
    }

    pub fn newline(&self) -> &'static str {
        if self.outline.crlf { "\r\n" } else { "\n" }
    }

    /// Apply `splices` (same sort and overlap rules as `apply_splices`) and re-scan only the
    /// sections they touch. The result equals `Document::parse` of the new text.
    pub fn edit(&mut self, splices: &[Splice], defaults: &Defaults) -> Reparse {
        let mut sorted: Vec<&Splice> = splices.iter().collect();
        sorted.sort_by_key(|s| (s.from, s.to));
        let old_len = self.text.len();
        let mut pos = 0;
        for s in &sorted {
            assert!(s.from <= s.to && s.to <= old_len, "splice out of range");
            assert!(s.from >= pos, "overlapping splices");
            pos = s.to;
        }
        let (Some(first), Some(last)) = (sorted.first(), sorted.last()) else {
            return Reparse { old: 0..0, new_len: 0, heads: 0..0, new_heads: 0, full: false };
        };
        let (lo, hi) = (first.from, sorted.iter().map(|s| s.to).max().unwrap_or(last.to));
        let delta: isize = sorted.iter().map(|s| s.insert.len() as isize - (s.to - s.from) as isize).sum();

        let heads = &self.outline.headlines;
        // A headline whose stars or first blank change may stop being one: start one earlier.
        let mut start_idx = heads.partition_point(|h| h.line_start <= lo).checked_sub(1);
        if let Some(i) = start_idx {
            if lo <= heads[i].line_start + heads[i].level {
                start_idx = i.checked_sub(1);
            }
        }
        let region_start = start_idx.map_or(0, |i| heads[i].line_start);
        let region_end_old = line_end_of(&self.text, hi.min(old_len));
        let end_idx = heads.partition_point(|h| h.line_start < region_end_old);
        let region_end = heads.get(end_idx).map_or(old_len, |h| h.line_start);
        let head_start = start_idx.unwrap_or(0);

        let first_next = line_end_of(&self.text, bom_len(&self.text));
        let touches_first_line = lo <= first_next;
        let hi_new = shift(hi, delta);
        let old_touch = touches_keyword_line(&self.text, lo, hi);

        for s in sorted.iter().rev() {
            self.text.replace_range(s.from..s.to, &s.insert);
        }

        let full_result = |doc: &mut Document, defaults: &Defaults| {
            let n_old = doc.outline.headlines.len();
            let text = std::mem::take(&mut doc.text);
            *doc = Document::parse(text, defaults);
            Reparse {
                old: 0..old_len,
                new_len: doc.text.len(),
                heads: 0..n_old,
                new_heads: doc.outline.headlines.len(),
                full: true,
            }
        };

        if old_touch || touches_keyword_line(&self.text, lo, hi_new) {
            let new = file_settings(&self.text, defaults);
            if new.todo != self.settings.todo {
                return full_result(self, defaults);
            }
            self.settings = new;
        }
        if touches_first_line
            && (self.text.starts_with('\u{FEFF}') != self.outline.bom || first_line_crlf(&self.text) != self.outline.crlf)
        {
            return full_result(self, defaults);
        }

        let new_end = shift(region_end, delta);
        let mut fresh = scan_headlines(&self.text, &self.settings, region_start..new_end);
        let new_heads = fresh.len();
        let old_heads = head_start..end_idx;
        // The links are a function of the sequence of levels alone. When the edited region has the same
        // headlines at the same levels (typing in a body or a title), every link index stands and only the
        // byte ends move, so the walk over all the document's headlines is skipped.
        let same_shape = new_heads == old_heads.len()
            && fresh.iter().zip(&self.outline.headlines[old_heads.clone()]).all(|(a, b)| a.level == b.level);
        if same_shape {
            for (f, o) in fresh.iter_mut().zip(&self.outline.headlines[old_heads.clone()]) {
                f.parent = o.parent;
                f.first_child = o.first_child;
                f.next_sibling = o.next_sibling;
                f.prev_sibling = o.prev_sibling;
                f.subtree_end_idx = o.subtree_end_idx;
            }
        }
        for h in &mut self.outline.headlines[end_idx..] {
            shift_headline(h, delta);
            h.subtree_end = shift(h.subtree_end, delta);
        }
        self.outline.headlines.splice(old_heads.clone(), fresh.drain(..));
        if same_shape {
            // A subtree ends where the headline at `subtree_end_idx` starts (or at the end of the text). That
            // moved only for the region's own headlines and for the ancestors reaching past the region.
            let (heads, text_len) = (&mut self.outline.headlines, self.text.len());
            let end_of = |heads: &[Headline], i: usize| heads.get(heads[i].subtree_end_idx).map_or(text_len, |h| h.line_start);
            for i in old_heads.clone() {
                heads[i].subtree_end = end_of(heads, i);
            }
            let mut up = heads.get(head_start).and_then(|h| h.parent);
            while let Some(i) = up {
                heads[i].subtree_end = end_of(heads, i);
                up = heads[i].parent;
            }
        } else {
            link_outline(&mut self.outline.headlines, self.text.len());
        }
        self.outline.preamble_end = self.outline.headlines.first().map_or(self.text.len(), |h| h.line_start);
        if region_start == 0 {
            self.outline.file_properties =
                parse_file_drawer(&self.text, bom_len(&self.text), self.outline.preamble_end);
        }
        Reparse { old: region_start..region_end, new_len: new_end - region_start, heads: old_heads, new_heads, full: false }
    }
}
