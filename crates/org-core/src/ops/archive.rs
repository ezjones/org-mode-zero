//! Lossless Org subtree archiving (`org-archive-subtree`), returning byte `Splice`s for both
//! source and target documents.

use super::property::update_properties;
use super::splice::{OpError, Splice, apply_splices};
use crate::document::Document;
use crate::outline::{outline_path, subtree_range};
use crate::scan::parse_outline;
use crate::settings::{Defaults, FileSettings};

/// Context metadata written into the archived subtree's `:PROPERTIES:` drawer (`:ARCHIVE_*:` keys).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveMeta {
    /// Org inactive timestamp text without brackets, e.g. `"2026-12-21 Mon 10:15"`.
    pub time: String,
    /// Source filename or relative path, e.g. `"projects/work.org"`.
    pub file: String,
    /// Slash-joined ancestor outline path (empty when archiving a top-level heading).
    pub olpath: String,
    /// File category or filename stem.
    pub category: String,
    /// Heading TODO state, if any (empty when none).
    pub todo: String,
}

impl ArchiveMeta {
    /// Build [`ArchiveMeta`] from `source` and heading index `idx`, with caller-supplied `file`
    /// path and formatted `time` string (e.g. `"2026-12-21 Mon 10:15"`).
    ///
    /// Category is taken from the heading's `CATEGORY` property, the file-level `CATEGORY`
    /// property, `#+PROPERTY: CATEGORY`, or the filename stem of `file`.
    pub fn from_heading(
        source: &Document,
        idx: usize,
        file: impl Into<String>,
        time: impl Into<String>,
    ) -> Result<ArchiveMeta, OpError> {
        let h = source.outline.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
        let file = file.into();
        let path = outline_path(&source.outline, &source.text, idx);
        let olpath = if path.len() > 1 {
            path[..path.len() - 1].join("/")
        } else {
            String::new()
        };
        let category = source
            .property(Some(idx), "CATEGORY")
            .or_else(|| source.property(None, "CATEGORY"))
            .or_else(|| {
                source
                    .settings
                    .properties
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("CATEGORY"))
                    .map(|(_, v)| v.as_str())
            })
            .map(str::to_string)
            .unwrap_or_else(|| file_stem(&file).to_string());
        let todo = h
            .keyword
            .as_ref()
            .map(|r| source.text[r.clone()].to_string())
            .unwrap_or_default();
        Ok(ArchiveMeta {
            time: time.into(),
            file,
            olpath,
            category,
            todo,
        })
    }
}

/// The edits needed to archive a subtree from a source document into an archive target document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivePlan {
    /// Splices removing the archived subtree cleanly from the source document.
    pub remove_from_source: Vec<Splice>,
    /// Splices appending the prepared archived subtree to the target document (or at `0..0` when
    /// `target` is `None`).
    pub append_to_target: Vec<Splice>,
    /// The prepared archived subtree text (releveled to `*`, with `:ARCHIVE_*:` properties and
    /// target line endings), ready to write when creating a new archive file.
    pub archived_text: String,
}

/// Org's default `org-archive-location` (`%s_archive::`) target path relative to the root.
pub fn archive_rel_path(source_rel: &str) -> String {
    format!("{source_rel}_archive")
}

fn file_stem(path: &str) -> &str {
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    }
}

/// Re-level headlines in `subtree` so its root (`level`) becomes level 1, converting line endings
/// to CRLF or LF.
fn relevel_and_convert(subtree: &str, settings: &FileSettings, level: usize, crlf: bool) -> String {
    let o = parse_outline(subtree, settings);
    let mut out = String::with_capacity(subtree.len() + 16);
    let mut pos = 0;
    for h in &o.headlines {
        out.push_str(&subtree[pos..h.line_start]);
        let lv = (h.level + 1).saturating_sub(level).max(1);
        out.push_str(&"*".repeat(lv));
        pos = h.line_start + h.level;
    }
    out.push_str(&subtree[pos..]);
    let unix = out.replace("\r\n", "\n");
    if crlf { unix.replace('\n', "\r\n") } else { unix }
}

/// Plan archiving heading `idx` (and its entire subtree) out of `source` into `target`.
///
/// When `target` is `Some(doc)`, the prepared subtree uses `doc`'s line endings and
/// `append_to_target` appends at the end of `doc` (adding a separating newline only if `doc` has
/// content after any BOM that does not end with a newline). When `target` is `None`, the prepared
/// subtree uses `source`'s line endings and `append_to_target` is a single insert at `0..0`.
pub fn archive_subtree(
    source: &Document,
    idx: usize,
    target: Option<&Document>,
    meta: &ArchiveMeta,
) -> Result<ArchivePlan, OpError> {
    let root = source.outline.headlines.get(idx).ok_or(OpError::NotOnHeading)?;
    let range = subtree_range(&source.outline, idx);
    let remove_from_source = vec![Splice {
        from: range.start,
        to: range.end,
        insert: String::new(),
    }];

    let target_crlf = target.map_or(source.outline.crlf, |t| t.outline.crlf);
    let target_nl = if target_crlf { "\r\n" } else { "\n" };

    let releveled = relevel_and_convert(
        &source.text[range.start..range.end],
        &source.settings,
        root.level,
        target_crlf,
    );

    let mut sub_doc = Document::parse(releveled, &Defaults::default());
    // Ensure a single-line subtree with no newline yet still uses the target's line ending.
    sub_doc.outline.crlf = target_crlf;

    let mut changes: Vec<(&str, Option<&str>)> = Vec::with_capacity(5);
    if !meta.time.is_empty() {
        changes.push(("ARCHIVE_TIME", Some(meta.time.as_str())));
    }
    if !meta.file.is_empty() {
        changes.push(("ARCHIVE_FILE", Some(meta.file.as_str())));
    }
    if !meta.olpath.is_empty() {
        changes.push(("ARCHIVE_OLPATH", Some(meta.olpath.as_str())));
    }
    if !meta.category.is_empty() {
        changes.push(("ARCHIVE_CATEGORY", Some(meta.category.as_str())));
    }
    if !meta.todo.is_empty() {
        changes.push(("ARCHIVE_TODO", Some(meta.todo.as_str())));
    }

    let prop_res = update_properties(&sub_doc, 0, &changes)?;
    let mut archived_text = apply_splices(&sub_doc.text, &prop_res.splices);
    if !archived_text.ends_with('\n') {
        archived_text.push_str(target_nl);
    }

    let append_to_target = match target {
        Some(t) => {
            let at = t.text.len();
            let start = if t.outline.bom { 3 } else { 0 };
            let lead = at > start && !t.text.ends_with('\n');
            let insert = if lead {
                format!("{target_nl}{archived_text}")
            } else {
                archived_text.clone()
            };
            vec![Splice { from: at, to: at, insert }]
        }
        None => vec![Splice {
            from: 0,
            to: 0,
            insert: archived_text.clone(),
        }],
    };

    Ok(ArchivePlan {
        remove_from_source,
        append_to_target,
        archived_text,
    })
}
