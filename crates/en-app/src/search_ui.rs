//! The Telescope overlay's pure parts: sources, selection stepping, scroll offset, footer text.
use en_ext::Preset;
use en_search::orderless::Mark;
use std::ops::Range;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSource {
    Text,
    Headings,
    Files,
    Tabs,
}

impl SearchSource {
    pub const ALL: [SearchSource; 4] = [
        SearchSource::Text,
        SearchSource::Headings,
        SearchSource::Files,
        SearchSource::Tabs,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SearchSource::Text => "Text",
            SearchSource::Headings => "Headings",
            SearchSource::Files => "Files",
            SearchSource::Tabs => "Tabs",
        }
    }
    fn at(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
    pub fn next(self) -> SearchSource {
        Self::ALL[(self.at() + 1) % Self::ALL.len()]
    }
    pub fn prev(self) -> SearchSource {
        Self::ALL[(self.at() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
    pub fn empty_message(self) -> &'static str {
        match self {
            SearchSource::Text => "No matches",
            SearchSource::Headings => "No headings",
            SearchSource::Files => "No files",
            SearchSource::Tabs => "No open tabs",
        }
    }
}

pub const ROW_H: f32 = 56.;
pub const DEBOUNCE_MS: u64 = 16;
pub const FADE_MS: u64 = crate::motion::tokens::MID;

/// The selection moved by `by` over `n` rows, wrapping; 0 when `n == 0`.
pub fn step(selected: usize, n: usize, by: isize) -> usize {
    if n == 0 {
        return 0;
    }
    (selected as isize + by).rem_euclid(n as isize) as usize
}

/// How far to scroll (positive, down) so the item sits a third of the way down the viewport, clamped.
pub fn upper_third_offset(
    item_top: f32,
    container_top: f32,
    viewport_h: f32,
    content_h: f32,
) -> f32 {
    let max = (content_h - viewport_h).max(0.);
    (item_top - container_top - viewport_h / 3.).clamp(0., max)
}

/// The overlay's footer in the preset's notation.
pub fn footer(p: Preset) -> String {
    let label = |id: &str| en_ext::key_label(p, id).unwrap_or_default();
    let choose = if p == Preset::Emacs {
        // The second and later rows of next/prev are the Emacs-only extras (C-n / C-p).
        let extra = |id: &str| {
            en_ext::bindings(p)
                .into_iter()
                .filter(|b| b.command == id)
                .nth(1)
                .map(|b| en_ext::format_keys(p, b.keys))
        };
        match (extra("search::next"), extra("search::prev")) {
            (Some(n), Some(pr)) => format!("\u{2191}\u{2193} or {n} / {pr} choose"),
            _ => "\u{2191}\u{2193} choose".to_string(),
        }
    } else {
        "\u{2191}\u{2193} choose".to_string()
    };
    format!(
        "{choose} \u{b7} {} open \u{b7} {} source \u{b7} {} close",
        label("search::open"),
        label("search::next_source"),
        label("search::close")
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Point {
        path: PathBuf,
        offset: usize,
        marks: Vec<Range<usize>>,
    },
    Heading {
        path: PathBuf,
        offset: usize,
    },
    File(PathBuf),
    Tab(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultRow {
    pub line1: String,
    pub line1_marks: Vec<Mark>,
    pub line2: String,
    pub line2_marks: Vec<Mark>,
    pub target: Target,
}
