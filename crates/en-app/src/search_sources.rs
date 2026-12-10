//! The Telescope overlay's Headings, Files and Tabs sources: candidate items and their filtering.
//! Items are built when the index loads or changes (tabs when the overlay opens); filtering is pure and
//! runs on a background thread.
use crate::search_ui::{ResultRow, SearchSource, Target};
use crate::workspace::Workspace;
use en_search::orderless::{Pattern, filter};
use en_search::sort::{History, SortMode, sort};
use en_search::text::Corpus;
use gpui_kit::App;
use org_index::{FileEntry, Index};
use std::sync::Arc;

/// Most rows one answer carries.
pub const ROWS_MAX: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The text the query is matched against (and shown as the first line).
    pub text: String,
    pub line2: String,
    pub target: Target,
}

/// One open tab as the Tabs source sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabInfo {
    pub title: String,
    pub path: Option<std::path::PathBuf>,
    pub narrowed: bool,
    /// The editor's point (0 for a tab that is not a file).
    pub point: usize,
}

/// What a source needs to answer a query; a snapshot, so answering never reads the Workspace.
#[derive(Clone)]
pub struct Feed {
    pub corpus: Option<Arc<Corpus>>,
    pub items: Arc<Vec<Item>>,
    /// The `"file"` history, for ordering the Files source.
    pub history: Option<History>,
}

/// Every heading of every file: the outline path, then file, keyword and tags.
pub fn heading_items(index: &Index) -> Vec<Item> {
    let mut out = Vec::new();
    for f in index.files.values() {
        let path = index.root.join(&f.rel_path);
        let file = f.rel_path.to_string_lossy().into_owned();
        for h in &f.headings {
            let mut parts = vec![file.clone()];
            if let Some(t) = &h.todo {
                parts.push(t.clone());
            }
            if !h.tags.is_empty() {
                parts.push(format!(":{}:", h.tags.join(":")));
            }
            out.push(Item {
                text: h.olpath.join(" / "),
                line2: parts.join(" \u{b7} "),
                target: Target::Heading {
                    path: path.clone(),
                    offset: h.offset,
                },
            });
        }
    }
    out
}

fn file_title(f: &FileEntry) -> String {
    f.title.clone().unwrap_or_else(|| {
        f.rel_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

pub(crate) fn human_size(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1_048_576 => format!("{:.1} KB", n as f64 / 1024.),
        _ => format!("{:.1} MB", n as f64 / 1_048_576.),
    }
}

/// `YYYY-MM-DD` (UTC) of a Unix time in seconds.
pub(crate) fn ymd(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Every file: "<title or stem>  <rel path>", over the folder, size and modification date.
pub fn file_items(index: &Index) -> Vec<Item> {
    index
        .files
        .values()
        .map(|f| {
            let folder = f
                .rel_path
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| ".".to_string());
            Item {
                text: format!("{}  {}", file_title(f), f.rel_path.to_string_lossy()),
                line2: format!(
                    "{folder} \u{b7} {} \u{b7} {}",
                    human_size(f.size),
                    ymd(f.mtime.0)
                ),
                target: Target::File(index.root.join(&f.rel_path)),
            }
        })
        .collect()
}

/// The open tabs, in tab order.
pub fn tab_items(ws: &Workspace, cx: &App) -> Vec<Item> {
    ws.tab_infos(cx)
        .into_iter()
        .enumerate()
        .map(|(ix, t)| {
            let mut line2 = t
                .path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            if t.narrowed {
                line2.push_str(" \u{b7} narrowed");
            }
            Item {
                text: t.title,
                line2,
                target: Target::Tab(ix),
            }
        })
        .collect()
}

/// What the history of the `"file"` prompt records for an item.
fn history_key(i: &Item) -> String {
    match &i.target {
        Target::File(p) => p.to_string_lossy().into_owned(),
        _ => i.text.clone(),
    }
}

/// Filters and orders `items` for `query`. Empty query: headings and tabs in their order, files by history.
/// Otherwise orderless matching, best score first.
pub fn answer(
    source: SearchSource,
    items: &[Item],
    query: &str,
    history: Option<&History>,
) -> Vec<ResultRow> {
    let pattern = Pattern::parse(query);
    let texts: Vec<&str> = items.iter().map(|i| i.text.as_str()).collect();
    let mut ms = filter(&pattern, &texts);
    if pattern.is_empty() && source == SearchSource::Files {
        let keys: Vec<String> = items.iter().map(history_key).collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        sort(&mut ms, &keys, history, SortMode::History);
    } else if pattern.is_empty() {
        sort(&mut ms, &texts, None, SortMode::Keep);
    } else {
        sort(&mut ms, &texts, None, SortMode::Score);
    }
    ms.into_iter()
        .take(ROWS_MAX)
        .map(|m| {
            let i = &items[m.index as usize];
            ResultRow {
                line1: i.text.clone(),
                line1_marks: m.marks,
                line2: i.line2.clone(),
                line2_marks: Vec::new(),
                target: i.target.clone(),
            }
        })
        .collect()
}
