//! The sidebar's rows: folders, files and the headings nested under each file (pure; no GPUI).
use crate::filter::Filter;
use crate::folder_styles::FolderStyles;
use crate::item_style::{style_of, ItemStyle};
use org_index::{FileEntry, HeadingEntry, Index};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What the sidebar counts next to a file or folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Counts {
    #[default]
    Off,
    Headings,
    Words,
}

/// Keys of the open rows; everything else is closed.
pub type Open = BTreeSet<String>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowKind {
    Folder { rel: PathBuf, top: bool },
    File { rel: PathBuf },
    Heading { rel: PathBuf, offset: usize, level: usize, todo: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub key: String,
    pub kind: RowKind,
    pub depth: usize,
    pub label: String,
    pub has_children: bool,
    pub open: bool,
    pub count: Option<usize>,
    /// The icon and colour of a row; a heading's is its own drawer's, never inherited.
    pub style: Option<ItemStyle>,
}

/// A sidebar label for display: U+00A0, U+202F, U+2009 and U+2007 become U+0020 (the bundled faces lack the last
/// three, and a fallback glyph can misdraw). One char for one char; the file's bytes and offsets are never touched.
pub fn display_label(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '\u{00A0}' | '\u{202F}' | '\u{2009}' | '\u{2007}') { ' ' } else { c }).collect()
}

/// `rel` with `/` separators, whatever the platform.
pub fn rel_str(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

pub fn dir_key(rel: &Path) -> String {
    format!("dir:{}", rel_str(rel))
}

pub fn file_key(rel: &Path) -> String {
    format!("file:{}", rel_str(rel))
}

pub fn heading_key(rel: &Path, offset: usize) -> String {
    format!("h:{}:{offset}", rel_str(rel))
}

/// After a file's entry is replaced by one from other text: each open heading key of that file follows its
/// heading, found by outline path and place among headings of that path; one with no counterpart is dropped.
pub fn rekey_open(open: &mut Open, rel: &Path, old: &[HeadingEntry], new: &[HeadingEntry]) {
    let prefix = format!("h:{}:", rel_str(rel));
    let moved: Vec<(String, Option<usize>)> = open
        .iter()
        .filter_map(|k| {
            let off: usize = k.strip_prefix(&prefix)?.parse().ok()?;
            let h = old.iter().find(|h| h.offset == off)?;
            let nth = old.iter().filter(|x| x.olpath == h.olpath && x.offset < off).count();
            Some((k.clone(), new.iter().filter(|x| x.olpath == h.olpath).nth(nth).map(|x| x.offset)))
        })
        .collect();
    for (k, _) in &moved {
        open.remove(k);
    }
    for (_, off) in moved {
        if let Some(off) = off {
            open.insert(heading_key(rel, off));
        }
    }
}

/// A file moved: its open `file:` and `h:` keys follow it to the new relative path.
pub fn retarget_open(open: &mut Open, old: &Path, new: &Path) {
    let file = file_key(old);
    let prefix = format!("h:{}:", rel_str(old));
    let moved: Vec<String> = open.iter().filter(|k| **k == file || k.starts_with(&prefix)).cloned().collect();
    for k in moved {
        open.remove(&k);
        let nk = match k.strip_prefix(&prefix) {
            Some(off) => format!("h:{}:{off}", rel_str(new)),
            None => file_key(new),
        };
        open.insert(nk);
    }
}

/// For each heading, the index of the heading it nests under. A skipped level counts as one step, so in
/// `* A`, `*** deep`, `** mid` both `deep` and `mid` have parent `A`.
fn parents(headings: &[HeadingEntry]) -> Vec<Option<usize>> {
    let mut stack: Vec<usize> = Vec::new();
    let mut out = Vec::with_capacity(headings.len());
    for (i, h) in headings.iter().enumerate() {
        while stack.last().is_some_and(|&t| headings[t].level >= h.level) {
            stack.pop();
        }
        out.push(stack.last().copied());
        stack.push(i);
    }
    out
}

#[derive(Default)]
struct Node<'a> {
    dirs: BTreeMap<OsString, Node<'a>>,
    files: Vec<&'a FileEntry>,
}

fn tree(index: &Index) -> Node<'_> {
    let mut root = Node::default();
    for f in index.files.values() {
        let comps: Vec<_> = f.rel_path.components().collect();
        let Some((_, dirs)) = comps.split_last() else { continue };
        let mut n = &mut root;
        for c in dirs {
            n = n.dirs.entry(c.as_os_str().to_os_string()).or_default();
        }
        n.files.push(f);
    }
    root
}

/// What the filter lets through, worked out once per `rows` call.
struct Needle<'a> {
    text: String,
    chips: &'a BTreeSet<String>,
    active: bool,
}

impl Needle<'_> {
    fn has(&self, s: &str) -> bool {
        if self.text.is_empty() {
            return true;
        }
        // This runs for every heading of every file on each filter keystroke. `text` is already lowercase, so
        // plain ASCII (nearly every title) is compared in place; only other text pays for a lowercase copy.
        if s.is_ascii() && self.text.is_ascii() {
            let (hay, needle) = (s.as_bytes(), self.text.as_bytes());
            return hay.len() >= needle.len() && hay.windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle));
        }
        s.to_lowercase().contains(&self.text)
    }

    /// A heading matches: its keyword is on (when any chip is), and the text is in its title.
    fn heading(&self, h: &HeadingEntry) -> bool {
        (self.chips.is_empty() || h.todo.as_ref().is_some_and(|k| self.chips.contains(k))) && self.has(&h.title)
    }

    /// A file's own names match (never with a chip on: then only headings count).
    fn file_name(&self, f: &FileEntry, label: &str) -> bool {
        self.chips.is_empty()
            && !self.text.is_empty()
            && (self.has(label) || self.has(&f.rel_path.to_string_lossy()) || f.rel_path.parent().is_some_and(|d| self.has(&d.to_string_lossy())))
    }
}

pub fn rows(index: &Index, open: &Open, filter: &Filter, counts: Counts) -> Vec<Row> {
    rows_styled(index, open, filter, counts, &FolderStyles::default(), Path::new(""))
}

/// `rows` with the folder styles stored for `root`.
pub fn rows_styled(index: &Index, open: &Open, filter: &Filter, counts: Counts, folders: &FolderStyles, root: &Path) -> Vec<Row> {
    let needle = Needle { text: filter.text.to_lowercase(), chips: &filter.chips, active: filter.is_active() };
    let mut out = Vec::new();
    walk(&tree(index), Path::new(""), 0, open, &needle, counts, (folders, root), &mut out);
    out
}

fn file_label(f: &FileEntry) -> String {
    f.title.clone().unwrap_or_else(|| f.rel_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

fn file_count(f: &FileEntry, counts: Counts) -> Option<usize> {
    match counts {
        Counts::Off => None,
        Counts::Headings => Some(f.headings.len()),
        Counts::Words => Some(f.words),
    }
}

/// The sum of the file counts of everything under `node`.
fn subtree_count(node: &Node, counts: Counts) -> usize {
    node.files.iter().filter_map(|f| file_count(f, counts)).sum::<usize>()
        + node.dirs.values().map(|d| subtree_count(d, counts)).sum::<usize>()
}

fn walk(node: &Node, dir: &Path, depth: usize, open: &Open, needle: &Needle, counts: Counts, fs: (&FolderStyles, &Path), out: &mut Vec<Row>) {
    for (name, child) in &node.dirs {
        let rel = dir.join(name);
        let key = dir_key(&rel);
        let is_open = needle.active || open.contains(&key);
        let at = out.len();
        out.push(Row {
            key,
            kind: RowKind::Folder { rel: rel.clone(), top: depth == 0 },
            depth,
            label: name.to_string_lossy().into_owned(),
            has_children: true,
            open: is_open,
            count: (counts != Counts::Off).then(|| subtree_count(child, counts)),
            style: fs.0.get(fs.1, &rel).and_then(|s| style_of(s.icon.as_deref(), s.color.as_deref())),
        });
        if is_open {
            walk(child, &rel, depth + 1, open, needle, counts, fs, out);
        }
        if needle.active && out.len() == at + 1 {
            out.pop(); // nothing under it matches
        }
    }
    let mut files = node.files.clone();
    files.sort_by(|a, b| a.rel_path.file_name().cmp(&b.rel_path.file_name()));
    for f in files {
        let key = file_key(&f.rel_path);
        let label = file_label(f);
        let (mut is_open, mut hits) = (open.contains(&key), None);
        if needle.active {
            let hit: Vec<bool> = f.headings.iter().map(|h| needle.heading(h)).collect();
            if hit.iter().any(|&b| b) {
                hits = Some(hit);
                is_open = true;
            } else if needle.file_name(f, &label) {
                is_open = false;
            } else {
                continue;
            }
        }
        out.push(Row {
            key,
            kind: RowKind::File { rel: f.rel_path.clone() },
            depth,
            label,
            has_children: !f.headings.is_empty(),
            open: is_open,
            count: file_count(f, counts),
            style: style_of(f.icon.as_deref(), f.color.as_deref()),
        });
        if is_open {
            heading_rows(f, depth + 1, open, hits.as_deref(), out);
        }
    }
}

/// Heading rows of `f`. With `hits` (a filter is on) only the hits and their ancestors show, all unfolded.
fn heading_rows(f: &FileEntry, base: usize, open: &Open, hits: Option<&[bool]>, out: &mut Vec<Row>) {
    let parent = parents(&f.headings);
    let mut keep = vec![hits.is_none(); f.headings.len()];
    let mut kept_child = vec![false; f.headings.len()];
    if let Some(hits) = hits {
        for i in (0..hits.len()).filter(|&i| hits[i]) {
            let mut at = Some(i);
            while let Some(a) = at.filter(|&a| !keep[a]) {
                keep[a] = true;
                at = parent[a];
                if let Some(p) = at {
                    kept_child[p] = true;
                }
            }
        }
    }
    // `shown[i]`: heading `i` has a row; `unfolded[i]`: its children may have one.
    let mut nesting = vec![0usize; f.headings.len()];
    let mut unfolded = vec![false; f.headings.len()];
    let mut shown = vec![false; f.headings.len()];
    for (i, h) in f.headings.iter().enumerate() {
        let (visible, depth) = match parent[i] {
            Some(p) => {
                nesting[i] = nesting[p] + 1;
                (shown[p] && unfolded[p], base + nesting[i])
            }
            None => (true, base),
        };
        shown[i] = visible && keep[i];
        let key = heading_key(&f.rel_path, h.offset);
        let has_children = f.headings.get(i + 1).is_some_and(|n| n.level > h.level);
        let is_open = if hits.is_some() { kept_child[i] } else { open.contains(&key) };
        unfolded[i] = is_open;
        if !shown[i] {
            continue;
        }
        out.push(Row {
            key,
            kind: RowKind::Heading { rel: f.rel_path.clone(), offset: h.offset, level: h.level, todo: h.todo.clone() },
            depth,
            label: h.title.clone(),
            has_children: if hits.is_some() { kept_child[i] } else { has_children },
            open: is_open,
            count: None,
            style: style_of(h.icon.as_deref(), h.color.as_deref()),
        });
    }
}

/// Where a filed capture flies to, best first (plan 8, Task 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlyTarget {
    Heading,
    File,
    /// The sidebar shows but not the row: its edge.
    Edge,
    /// Nowhere to fly: a plain fade out.
    Fade,
}

/// `held`: the path is inside the root and the filter lets it through.
pub fn fly_target(held: bool, sidebar_shown: bool, file_drawn: bool, heading_drawn: bool) -> FlyTarget {
    match () {
        _ if !held || !sidebar_shown => FlyTarget::Fade,
        _ if heading_drawn => FlyTarget::Heading,
        _ if file_drawn => FlyTarget::File,
        _ => FlyTarget::Edge,
    }
}

pub fn toggle(open: &mut Open, key: &str) {
    if !open.remove(key) {
        open.insert(key.to_string());
    }
}

/// Every row with children open.
pub fn expand_all(index: &Index) -> Open {
    let mut open = Open::new();
    for f in index.files.values() {
        let mut dir = f.rel_path.parent();
        while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
            open.insert(dir_key(d));
            dir = d.parent();
        }
        if f.headings.is_empty() {
            continue;
        }
        open.insert(file_key(&f.rel_path));
        for (i, h) in f.headings.iter().enumerate() {
            if f.headings.get(i + 1).is_some_and(|n| n.level > h.level) {
                open.insert(heading_key(&f.rel_path, h.offset));
            }
        }
    }
    open
}

pub fn collapse_all() -> Open {
    Open::new()
}

/// The heading of `f` whose line starts at or before `offset` (the last such one).
fn heading_at(f: &FileEntry, offset: usize) -> Option<usize> {
    f.headings.partition_point(|h| h.offset <= offset).checked_sub(1)
}

/// The index's offset of the heading holding `offset` in file `rel`; `None` before the first heading or for a
/// file the index does not have. A binary search: cheap enough for every caret move.
pub fn heading_offset_at(index: &Index, rel: &Path, offset: usize) -> Option<usize> {
    let f = index.files.get(rel)?;
    heading_at(f, offset).map(|i| f.headings[i].offset)
}

/// Opens every ancestor of the row for `rel` (or, with `offset`, of the heading there); the row itself keeps its
/// state.
pub fn reveal(open: &mut Open, index: &Index, rel: &Path, offset: Option<usize>) {
    let mut dir = rel.parent();
    while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
        open.insert(dir_key(d));
        dir = d.parent();
    }
    let (Some(offset), Some(f)) = (offset, index.files.get(rel)) else { return };
    let Some(mut at) = heading_at(f, offset) else { return };
    open.insert(file_key(rel));
    let parent = parents(&f.headings);
    while let Some(p) = parent[at] {
        open.insert(heading_key(rel, f.headings[p].offset));
        at = p;
    }
}

/// Index into `rows` of the row that stands for the caret at `offset` in file `rel`: the heading holding it, else
/// its nearest visible ancestor (heading, file, folder).
pub fn selected(rows: &[Row], index: &Index, rel: &Path, offset: usize) -> Option<usize> {
    let find = |key: &str| rows.iter().position(|r| r.key == key);
    if let Some((f, mut at)) = index.files.get(rel).and_then(|f| Some((f, heading_at(f, offset)?))) {
        let parent = parents(&f.headings);
        loop {
            if let Some(ix) = find(&heading_key(rel, f.headings[at].offset)) {
                return Some(ix);
            }
            match parent[at] {
                Some(p) => at = p,
                None => break,
            }
        }
    }
    if let Some(ix) = find(&file_key(rel)) {
        return Some(ix);
    }
    let mut dir = rel.parent();
    while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
        if let Some(ix) = find(&dir_key(d)) {
            return Some(ix);
        }
        dir = d.parent();
    }
    None
}

/// Keeps only the keys that name a row of `index` (heading keys go stale when a file changes).
pub fn prune(open: &Open, index: &Index) -> Open {
    let mut valid = Open::new();
    for f in index.files.values() {
        let mut dir = f.rel_path.parent();
        while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
            valid.insert(dir_key(d));
            dir = d.parent();
        }
        valid.insert(file_key(&f.rel_path));
        for h in &f.headings {
            valid.insert(heading_key(&f.rel_path, h.offset));
        }
    }
    open.intersection(&valid).cloned().collect()
}

/// The differing middle of two row lists, by whole-row equality, as `ListState::splice` wants it: replace
/// `old[range]` with `new_len` rows. The common prefix and suffix stay.
pub fn diff(old: &[Row], new: &[Row]) -> (std::ops::Range<usize>, usize) {
    let pre = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suf = old[pre..].iter().rev().zip(new[pre..].iter().rev()).take_while(|(a, b)| a == b).count();
    (pre..old.len() - suf, new.len() - pre - suf)
}
