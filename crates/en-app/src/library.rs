//! The cards view's library: its places, its folder rows and each place's files (pure; no GPUI).
use crate::folder_styles::FolderStyles;
use crate::item_style::{style_of, ItemStyle};
use crate::sidebar_rows::{dir_key, Open};
use org_index::FileEntry;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// "Last 7 days" in seconds.
pub const WEEK_SECS: u64 = 7 * 24 * 60 * 60;

/// What the library has selected.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Place {
    #[default]
    All,
    /// Files modified in the last seven days.
    Recent,
    /// A folder's own files, not its subfolders'.
    Folder(PathBuf),
}

impl Place {
    pub fn label(&self) -> String {
        match self {
            Place::All => "All".into(),
            Place::Recent => "Last 7 days".into(),
            Place::Folder(rel) => rel.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        }
    }
}

/// What one card shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub rel: PathBuf,
    pub title: String,
    pub excerpt: String,
    pub tags: Vec<String>,
}

fn title_of(f: &FileEntry) -> String {
    f.title.clone().unwrap_or_else(|| f.rel_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
}

pub fn card(f: &FileEntry) -> Card {
    Card { rel: f.rel_path.clone(), title: title_of(f), excerpt: f.excerpt.clone(), tags: f.filetags.clone() }
}

/// Whether the filter text is in the card's title, excerpt or one of its tags. `needle` is lowercase.
pub fn card_matches(f: &FileEntry, needle: &str) -> bool {
    let has = |s: &str| s.to_lowercase().contains(needle);
    needle.is_empty() || has(&title_of(f)) || has(&f.excerpt) || f.filetags.iter().any(|t| has(t))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibRow {
    pub place: Place,
    pub depth: usize,
    pub label: String,
    /// The folder has subfolders.
    pub has_children: bool,
    pub open: bool,
    pub style: Option<ItemStyle>,
}

/// "All", "Last 7 days", then the folders holding Org files, as a tree: a folder's subfolders show while its
/// `dir:` key is in `open` (the sidebar tree's own keys).
pub fn library_rows<'a>(files: impl IntoIterator<Item = &'a FileEntry>, open: &Open, styles: &FolderStyles, root: &Path) -> Vec<LibRow> {
    // `Path` orders by component, so a folder's subtree follows it directly.
    let mut dirs: BTreeSet<&Path> = BTreeSet::new();
    for f in files {
        dirs.extend(f.rel_path.ancestors().skip(1).filter(|d| !d.as_os_str().is_empty()));
    }
    let top = |place: Place| LibRow { label: place.label(), place, depth: 0, has_children: false, open: false, style: None };
    let mut out = vec![top(Place::All), top(Place::Recent)];
    let mut parents = BTreeSet::new();
    parents.extend(dirs.iter().filter_map(|d| d.parent()));
    for &dir in &dirs {
        let hidden = dir.ancestors().skip(1).any(|a| !a.as_os_str().is_empty() && !open.contains(&dir_key(a)));
        if hidden {
            continue;
        }
        let place = Place::Folder(dir.to_path_buf());
        let has_children = parents.contains(dir);
        out.push(LibRow {
            label: place.label(),
            place,
            depth: dir.components().count() - 1,
            has_children,
            open: has_children && open.contains(&dir_key(dir)),
            style: styles.get(root, dir).and_then(|s| style_of(s.icon.as_deref(), s.color.as_deref())),
        });
    }
    out
}

/// The files of `place`, newest first (ties by path). `now` is in seconds since the Unix epoch.
pub fn place_files<'a>(files: impl IntoIterator<Item = &'a FileEntry>, place: &Place, now: u64) -> Vec<&'a FileEntry> {
    let mut out: Vec<&FileEntry> = files
        .into_iter()
        .filter(|f| match place {
            Place::All => true,
            Place::Recent => f.mtime.0.saturating_add(WEEK_SECS) >= now,
            Place::Folder(dir) => f.rel_path.parent() == Some(dir.as_path()),
        })
        .collect();
    out.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| a.rel_path.cmp(&b.rel_path)));
    out
}
