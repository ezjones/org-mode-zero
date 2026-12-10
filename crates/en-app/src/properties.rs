//! The properties panel's content (pure; no GPUI).
use crate::stats::{self, Counts, Goal, SelectionStats, StatsCache};
use org_core::{heading_index_at, outline_path, properties_with_file_level, Document};

const BEFORE_FIRST_HEADING: &str = "Before the first heading";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelInfo {
    /// Titles from the top heading down to the one owning the point; empty in the preamble.
    pub path: Vec<String>,
    /// `(key, value, from the file level)`.
    pub props: Vec<(String, String, bool)>,
}

impl PanelInfo {
    /// Display lines: the path, then `key value` (`key value (file)` for file-level ones), or "No properties".
    pub fn lines(&self) -> Vec<String> {
        let head = if self.path.is_empty() { BEFORE_FIRST_HEADING.to_string() } else { self.path.join(" / ") };
        let mut out = vec![head];
        if self.props.is_empty() {
            out.push("No properties".into());
        }
        for (k, v, file) in &self.props {
            out.push(if *file { format!("{k} {v} (file)") } else { format!("{k} {v}") });
        }
        out
    }
}

pub fn panel_info(doc: &Document, point: usize) -> PanelInfo {
    let owner = heading_index_at(&doc.outline, point);
    let path = owner
        .map(|i| outline_path(&doc.outline, &doc.text, i).into_iter().map(str::to_string).collect())
        .unwrap_or_default();
    // In the preamble there is no heading index; an index past the last heading reads
    // exactly the file-level sources (`doc.settings.properties` and `doc.outline.file_properties`).
    let idx = owner.unwrap_or(doc.outline.headlines.len());
    let props =
        properties_with_file_level(doc, idx).into_iter().map(|(k, v, f)| (k.to_string(), v.to_string(), f)).collect();
    PanelInfo { path, props }
}

/// A goal's ring: `words / goal` clamped to `0..=1`.
#[derive(Debug, Clone, PartialEq)]
pub struct StatsRing {
    pub fraction: f32,
    pub complete: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatsRow {
    pub text: String,
    pub ring: Option<StatsRing>,
}

/// The "Writing Stats" section.
#[derive(Debug, Clone, PartialEq)]
pub struct StatsSection {
    pub file: StatsRow,
    pub heading: StatsRow,
    pub selection: Option<String>,
}

/// The section for the point: the whole file, the heading's subtree and the selection. All counts are the
/// cache's, so narrowing and folding change nothing.
pub fn stats_section(doc: &Document, point: usize, cache: &StatsCache, selection: SelectionStats) -> StatsSection {
    let file = stats_row("File", cache.total(), cache.goal());
    let headlines = &doc.outline.headlines;
    let heading = match heading_index_at(&doc.outline, point) {
        Some(i) => {
            let level = headlines[i].level;
            let end = i + 1 + headlines[i + 1..].iter().take_while(|h| h.level > level).count();
            // Section 0 is the preamble, so heading `i` is section `i + 1`.
            stats_row("Heading", cache.sum(i + 1..end + 1), stats::goal(doc, Some(i)))
        }
        None => StatsRow { text: BEFORE_FIRST_HEADING.into(), ring: None },
    };
    StatsSection { file, heading, selection: selection_row(selection) }
}

/// The selection's row: nothing without a selection, "\u{2026}" while it is being counted.
pub fn selection_row(selection: SelectionStats) -> Option<String> {
    match selection {
        SelectionStats::None => None,
        SelectionStats::Pending => selection.words_text().map(|t| format!("Selection: {t}")),
        SelectionStats::Done(c) => Some(format!("Selection: {}", counts_text(c))),
    }
}

fn stats_row(label: &str, counts: Counts, goal: Goal) -> StatsRow {
    let ring = match goal {
        Goal::Words(goal) => Some(StatsRing {
            fraction: (counts.words as f32 / goal as f32).clamp(0.0, 1.0),
            complete: counts.words >= goal,
            text: stats::ring_text(counts.words, goal),
        }),
        Goal::None | Goal::Invalid(_) => None,
    };
    StatsRow { text: format!("{label}: {}", counts_text(counts)), ring }
}

fn counts_text(c: Counts) -> String {
    let plural = |n: usize, one: &str| format!("{} {one}{}", stats::grouped(n), if n == 1 { "" } else { "s" });
    format!("{}, {}, {} min", plural(c.words, "word"), plural(c.chars, "character"), stats::grouped(stats::reading_time(c.words)))
}
