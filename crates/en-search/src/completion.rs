//! Vertico-style completion state: pure, no GPUI, nothing written.

use crate::orderless::{Match, Pattern, filter};
use crate::sort::{History, SortMode, sort};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cand {
    pub text: String,
    pub group: u16,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub narrow: Option<char>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub generation: u64,
    pub pattern: String,
    pub narrowed: Option<u16>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accept {
    Cand(u32),
    Input(String),
    Nothing,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Visible {
    Header(String),
    Row { m: usize, selected: bool },
}

/// Up to this many candidates the view filters on the UI thread.
pub const SYNC_MAX: usize = 2_000;

struct Walk {
    pos: usize,
    saved: String,
}

pub struct Completion {
    groups: Vec<Group>,
    cands: Arc<Vec<Cand>>,
    history: History,
    mode: SortMode,
    rows: usize,
    require_match: bool,
    input: String,
    narrowed: Option<u16>,
    matches: Vec<Match>,
    selected: Option<usize>,
    generation: u64,
    pending_select: Option<u32>,
    walk: Option<Walk>,
}

impl Completion {
    pub fn new(
        groups: Vec<Group>,
        cands: Arc<Vec<Cand>>,
        mode: SortMode,
        history: History,
        rows: usize,
        require_match: bool,
    ) -> Completion {
        let mut c = Completion {
            groups,
            cands,
            history,
            mode,
            rows: rows.max(1),
            require_match,
            input: String::new(),
            narrowed: None,
            matches: Vec::new(),
            selected: None,
            generation: 0,
            pending_select: None,
            walk: None,
        };
        c.filter_now();
        c
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    fn query(&self) -> Query {
        Query {
            generation: self.generation,
            pattern: self.input.clone(),
            narrowed: self.narrowed,
        }
    }

    /// Parses narrowing (`<key> ` prefix), stores the input and bumps the generation.
    pub fn set_input(&mut self, s: &str) -> Query {
        let mut rest = s;
        let mut chars = s.chars();
        if let (Some(k), Some(' ')) = (chars.next(), chars.next())
            && let Some(g) = self.groups.iter().position(|g| g.narrow == Some(k))
        {
            self.narrowed = Some(g as u16);
            rest = &s[k.len_utf8() + 1..];
        }
        let walking_same = match &self.walk {
            Some(w) => self.history.recent.get(w.pos).map(String::as_str) == Some(rest),
            None => false,
        };
        if !walking_same {
            self.walk = None;
        }
        self.input = rest.to_string();
        self.pending_select = None;
        self.generation += 1;
        self.query()
    }

    /// Filter and sort, group order kept: sorted within each group, groups in index order.
    pub fn run(q: &Query, cands: &[Cand], history: &History, mode: SortMode) -> Vec<Match> {
        let pattern = Pattern::parse(&q.pattern);
        let mut by_group: BTreeMap<u16, Vec<u32>> = BTreeMap::new();
        for (i, c) in cands.iter().enumerate() {
            if q.narrowed.is_none_or(|g| g == c.group) {
                by_group.entry(c.group).or_default().push(i as u32);
            }
        }
        let mut out = Vec::new();
        for ids in by_group.values() {
            let texts: Vec<&str> = ids
                .iter()
                .map(|&i| cands[i as usize].text.as_str())
                .collect();
            let mut ms = filter(&pattern, &texts);
            sort(&mut ms, &texts, Some(history), mode);
            out.extend(ms.into_iter().map(|mut m| {
                m.index = ids[m.index as usize];
                m
            }));
        }
        out
    }

    /// False when `generation` is stale. The selection resets to 0 (or the `select_cand` target).
    pub fn apply(&mut self, generation: u64, matches: Vec<Match>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.matches = matches;
        self.selected = None;
        if !self.matches.is_empty() {
            self.selected = Some(0);
            if let Some(i) = self.pending_select {
                self.selected = self.matches.iter().position(|m| m.index == i).or(Some(0));
            }
        }
        true
    }

    pub fn filter_now(&mut self) {
        let q = self.query();
        let ms = Completion::run(&q, &self.cands, &self.history, self.mode);
        self.apply(q.generation, ms);
    }

    pub fn matches(&self) -> &[Match] {
        &self.matches
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn cands(&self) -> &Arc<Vec<Cand>> {
        &self.cands
    }

    pub fn select_cand(&mut self, index: u32) {
        self.pending_select = Some(index);
        if let Some(p) = self.matches.iter().position(|m| m.index == index) {
            self.selected = Some(p);
        }
    }

    pub fn select_match(&mut self, index: usize) {
        if index < self.matches.len() {
            self.selected = Some(index);
        }
    }

    fn move_to(&mut self, f: impl FnOnce(usize, usize, usize) -> usize) {
        let n = self.matches.len();
        if n > 0 {
            self.selected = Some(f(self.selected.unwrap_or(0), n, self.rows));
        }
    }

    pub fn next(&mut self) {
        self.move_to(|s, n, _| (s + 1) % n);
    }

    pub fn prev(&mut self) {
        self.move_to(|s, n, _| (s + n - 1) % n);
    }

    pub fn page_down(&mut self) {
        self.move_to(|s, n, r| (s + r).min(n - 1));
    }

    pub fn page_up(&mut self) {
        self.move_to(|s, _, r| s.saturating_sub(r));
    }

    pub fn first(&mut self) {
        self.move_to(|_, _, _| 0);
    }

    pub fn last(&mut self) {
        self.move_to(|_, n, _| n - 1);
    }

    fn selected_cand(&self) -> Option<u32> {
        self.selected.map(|s| self.matches[s].index)
    }

    pub fn insert_text(&self) -> Option<String> {
        self.selected_cand()
            .map(|i| self.cands[i as usize].text.clone())
    }

    pub fn common_prefix(&self) -> Option<String> {
        let mut it = self
            .matches
            .iter()
            .map(|m| self.cands[m.index as usize].text.as_str());
        let mut prefix = it.next()?;
        for t in it {
            let len: usize = prefix
                .chars()
                .zip(t.chars())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum();
            prefix = &prefix[..len];
        }
        (prefix.len() > self.input.len()).then(|| prefix.to_string())
    }

    pub fn accept(&self) -> Accept {
        match self.selected_cand() {
            Some(i) => Accept::Cand(i),
            None if self.require_match => Accept::Nothing,
            None => Accept::Input(self.input.clone()),
        }
    }

    pub fn accept_input(&self) -> Accept {
        Accept::Input(self.input.clone())
    }

    pub fn history_prev(&mut self) -> Option<String> {
        let n = self.history.recent.len();
        if n == 0 {
            return None;
        }
        let pos = match &self.walk {
            Some(w) => (w.pos + 1).min(n - 1),
            None => 0,
        };
        let saved = match self.walk.take() {
            Some(w) => w.saved,
            None => self.input.clone(),
        };
        self.walk = Some(Walk { pos, saved });
        let text = self.history.recent[pos].clone();
        self.input = text.clone();
        Some(text)
    }

    pub fn history_next(&mut self) -> Option<String> {
        let w = self.walk.take()?;
        let text = if w.pos == 0 {
            w.saved
        } else {
            let text = self.history.recent[w.pos - 1].clone();
            self.walk = Some(Walk {
                pos: w.pos - 1,
                saved: w.saved,
            });
            text
        };
        self.input = text.clone();
        Some(text)
    }

    pub fn count_label(&self) -> String {
        format!(
            "{}/{}",
            self.selected.map_or(0, |s| s + 1),
            self.matches.len()
        )
    }

    pub fn narrowed(&self) -> Option<u16> {
        self.narrowed
    }

    /// Clears the narrowing and refilters; false when nothing was narrowed.
    pub fn widen(&mut self) -> bool {
        if self.narrowed.take().is_none() {
            return false;
        }
        self.generation += 1;
        self.filter_now();
        true
    }

    pub fn narrow_keys(&self) -> Vec<(char, String)> {
        self.groups
            .iter()
            .filter_map(|g| g.narrow.map(|k| (k, g.name.clone())))
            .collect()
    }

    pub fn showing_narrow_help(&self) -> bool {
        self.input == "<"
    }

    /// At most `rows` candidate rows around the selection; unnamed groups get no header.
    pub fn visible(&self, reverse: bool) -> Vec<Visible> {
        let n = self.matches.len();
        let sel = self.selected.unwrap_or(0);
        let start = sel
            .saturating_sub(self.rows / 2)
            .min(n.saturating_sub(self.rows));
        let end = (start + self.rows).min(n);
        let mut blocks: Vec<(Option<Visible>, Vec<Visible>)> = Vec::new();
        let mut cur: Option<u16> = None;
        for m in start..end {
            let g = self.cands[self.matches[m].index as usize].group;
            if cur != Some(g) {
                cur = Some(g);
                let name = self.groups.get(g as usize).map_or("", |g| g.name.as_str());
                let header = (!name.is_empty()).then(|| Visible::Header(name.to_string()));
                blocks.push((header, Vec::new()));
            }
            blocks.last_mut().unwrap().1.push(Visible::Row {
                m,
                selected: self.selected == Some(m),
            });
        }
        if reverse {
            blocks.reverse();
        }
        let mut out = Vec::new();
        for (header, mut rows) in blocks {
            out.extend(header);
            if reverse {
                rows.reverse();
            }
            out.extend(rows);
        }
        out
    }
}
