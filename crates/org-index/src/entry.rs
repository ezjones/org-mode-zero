use crate::excerpt::excerpt;
use org_core::{
    outline_path, parse_timestamp, planning_of, timestamps_in, Date, Defaults, Document, Interval, RepeatKind, Repeater, Timestamp, Unit, Warning,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadingEntry {
    pub level: usize,
    pub title: String,
    pub olpath: Vec<String>,
    pub todo: Option<String>,
    pub tags: Vec<String>,
    pub offset: usize,
    pub id: Option<String>,
    /// `:ICON:` from this heading's own drawer, trimmed; never inherited.
    pub icon: Option<String>,
    /// `:COLOR:` from this heading's own drawer, trimmed; never inherited.
    pub color: Option<String>,
    pub priority: Option<char>,
    pub scheduled: Option<IxStamp>,
    pub deadline: Option<IxStamp>,
    pub closed: Option<IxStamp>,
    pub plain_stamps: Vec<IxStamp>,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IxStamp {
    pub active: bool,
    pub date: (i32, u8, u8),
    pub time: Option<(u8, u8)>,
    pub end_time: Option<(u8, u8)>,
    pub end_date: Option<(i32, u8, u8)>,
    pub repeater: Option<(u8, u32, u8)>,
    pub warning: Option<(bool, u32, u8)>,
    pub offset: usize,
}

fn unit_code(u: Unit) -> u8 {
    match u {
        Unit::Hour => 0,
        Unit::Day => 1,
        Unit::Week => 2,
        Unit::Month => 3,
        Unit::Year => 4,
    }
}

fn unit_of(c: u8) -> Unit {
    match c {
        0 => Unit::Hour,
        1 => Unit::Day,
        2 => Unit::Week,
        3 => Unit::Month,
        _ => Unit::Year,
    }
}

fn unit_char(u: Unit) -> char {
    match u {
        Unit::Hour => 'h',
        Unit::Day => 'd',
        Unit::Week => 'w',
        Unit::Month => 'm',
        Unit::Year => 'y',
    }
}

fn ymd(d: &Date) -> (i32, u8, u8) {
    (d.year, d.month, d.day)
}

fn date_of((year, month, day): (i32, u8, u8)) -> Date {
    Date { year, month, day }
}

impl From<&Timestamp> for IxStamp {
    fn from(t: &Timestamp) -> IxStamp {
        IxStamp {
            active: t.active,
            date: t.date,
            time: t.time,
            end_time: t.end_time,
            end_date: t.end_date.as_ref().map(ymd),
            repeater: t.repeat.map(|r| {
                let kind = match r.kind {
                    RepeatKind::Cumulate => 0,
                    RepeatKind::CatchUp => 1,
                    RepeatKind::Restart => 2,
                };
                (kind, r.every.n, unit_code(r.every.unit))
            }),
            warning: t.warn.map(|w| (w.first_only, w.by.n, unit_code(w.by.unit))),
            offset: t.range.start,
        }
    }
}

impl IxStamp {
    /// The stamp as org-core's. The range is empty at `offset` (the end is not stored), `fields` is empty,
    /// and a repeater's `/upto` limit is not kept.
    pub fn to_timestamp(&self) -> Timestamp {
        let at = self.offset..self.offset;
        let repeat = self.repeater.map(|(k, n, u)| Repeater {
            kind: match k {
                0 => RepeatKind::Cumulate,
                1 => RepeatKind::CatchUp,
                _ => RepeatKind::Restart,
            },
            every: Interval { n, unit: unit_of(u) },
            upto: None,
        });
        let warn = self.warning.map(|(first_only, n, u)| Warning { first_only, by: Interval { n, unit: unit_of(u) } });
        Timestamp {
            range: at.clone(),
            active: self.active,
            date: self.date,
            time: self.time,
            end_time: self.end_time,
            repeater: repeat.map(|r| {
                let c = match r.kind {
                    RepeatKind::Cumulate => '+',
                    RepeatKind::CatchUp => 'c',
                    RepeatKind::Restart => 'r',
                };
                (at.clone(), c, r.every.n, unit_char(r.every.unit))
            }),
            warning: warn.map(|w| (at.clone(), w.by.n, unit_char(w.by.unit))),
            fields: Vec::new(),
            end_date: self.end_date.map(date_of),
            repeat,
            warn,
        }
    }
}

/// `#+CATEGORY:` (the last one in the preamble wins, as in Org), else a file-level `:CATEGORY:`, else the
/// file name without `.org`.
fn category_of(doc: &Document, rel: &Path) -> String {
    let pre = &doc.text[..doc.outline.preamble_end.min(doc.text.len())];
    let mut cat = None;
    for line in pre.lines() {
        let l = line.trim_start();
        if l.len() > 11 && l.is_char_boundary(11) && l[..11].eq_ignore_ascii_case("#+CATEGORY:") {
            let v = l[11..].trim();
            if !v.is_empty() {
                cat = Some(v.to_string());
            }
        }
    }
    cat.or_else(|| doc.property(None, "CATEGORY").map(|v| v.trim().to_string()).filter(|v| !v.is_empty()))
        .unwrap_or_else(|| {
            let name = rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            name.strip_suffix(".org").map(String::from).unwrap_or(name)
        })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub rel_path: PathBuf,
    pub size: u64,
    pub mtime: (u64, u32),
    pub title: Option<String>,
    pub filetags: Vec<String>,
    pub file_id: Option<String>,
    /// `:ICON:` from the file-level drawer, trimmed.
    pub icon: Option<String>,
    /// `:COLOR:` from the file-level drawer, trimmed.
    pub color: Option<String>,
    pub headings: Vec<HeadingEntry>,
    /// Whitespace-separated words of the whole file.
    pub words: usize,
    /// `#+CATEGORY:`, else the file name without `.org`.
    pub category: String,
    pub done_words: Vec<String>,
    pub todo_words: Vec<String>,
    /// The first 240 chars of the file's text without Org markup, whitespace collapsed.
    pub excerpt: String,
}

fn file_prop(doc: &Document, key: &str) -> Option<String> {
    prop(doc, None, key)
}

fn prop(doc: &Document, at: Option<usize>, key: &str) -> Option<String> {
    doc.property(at, key).map(str::trim).filter(|v| !v.is_empty()).map(String::from)
}

/// Active stamps of one section. Most sections have none and none have a `#+` line, so the common case is
/// a byte scan; only a section with a `#+` line pays for `timestamps_in`'s block handling.
fn plain_in(sec: &str, from: usize) -> Vec<Timestamp> {
    if !sec.contains('<') {
        return Vec::new();
    }
    if sec.contains("#+") {
        return timestamps_in(sec, from);
    }
    let b = sec.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'<' {
            if let Some(t) = parse_timestamp(&sec[i..], from + i) {
                i = t.range.end - from;
                out.push(t);
                continue;
            }
        }
        i += 1;
    }
    out
}

pub fn file_entry(rel: &Path, text: &str, size: u64, mtime: (u64, u32), defaults: &Defaults, plain_stamps: bool) -> FileEntry {
    let doc = Document::parse(text.to_string(), defaults);
    let o = &doc.outline;
    let headings = o
        .headlines
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let keyword = h.keyword.clone().map(|r| text[r].to_string());
            let plan = planning_of(&doc, i);
            let plain = if plain_stamps {
                // The heading's own section, its line to the next headline (child or sibling), without the
                // planning line.
                let end = o.headlines.get(i + 1).map_or(text.len(), |n| n.line_start);
                let skip = h.planning.clone().unwrap_or(h.line_end..h.line_end);
                let (a, b) = (skip.start.max(h.line_start), skip.end.min(end).max(skip.start.max(h.line_start)));
                let mut v = plain_in(&text[h.line_start..a], h.line_start);
                v.extend(plain_in(&text[b..end], b));
                v.iter().map(IxStamp::from).collect()
            } else {
                Vec::new()
            };
            HeadingEntry {
                level: h.level,
                title: text[h.title.clone()].to_string(),
                olpath: outline_path(o, text, i).into_iter().map(String::from).collect(),
                done: keyword.as_deref().is_some_and(|k| doc.settings.is_done(k)),
                todo: keyword,
                tags: h.tag_list(text).into_iter().map(String::from).collect(),
                offset: h.line_start,
                id: doc.id(Some(i)).map(String::from),
                priority: h.priority.clone().and_then(|r| text[r].chars().nth(2)),
                scheduled: plan.scheduled.as_ref().map(IxStamp::from),
                deadline: plan.deadline.as_ref().map(IxStamp::from),
                closed: plan.closed.as_ref().map(IxStamp::from),
                plain_stamps: plain,
                icon: prop(&doc, Some(i), "ICON"),
                color: prop(&doc, Some(i), "COLOR"),
            }
        })
        .collect();
    FileEntry {
        rel_path: rel.to_path_buf(),
        size,
        mtime,
        title: doc.settings.title.clone(),
        filetags: doc.settings.filetags.clone(),
        file_id: doc.id(None).map(String::from),
        icon: file_prop(&doc, "ICON"),
        color: file_prop(&doc, "COLOR"),
        headings,
        words: text.split_whitespace().count(),
        category: category_of(&doc, rel),
        done_words: doc.settings.todo.iter().flat_map(|s| s.done.iter().cloned()).collect(),
        todo_words: doc.settings.todo.iter().flat_map(|s| s.active.iter().cloned()).collect(),
        excerpt: excerpt(&doc.text, o),
    }
}

/// Index ignore rules, applied to a path relative to the index root.
pub fn is_indexed_path(rel: &Path) -> bool {
    if rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
        return false;
    }
    let Some(name) = rel.file_name().map(|n| n.to_string_lossy()) else { return false };
    if name.starts_with(".#")
        || (name.len() >= 2 && name.starts_with('#') && name.ends_with('#'))
        || name.ends_with('~')
        || name.ends_with(".emacsnext-tmp")
    {
        return false;
    }
    name.ends_with(".org")
}
