use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub key: String,
    pub value: String,
    pub line: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyDrawer {
    pub range: Range<usize>,
    pub entries: Vec<Property>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Headline {
    pub level: usize,
    pub line_start: usize,
    pub line_end: usize,
    pub next_line: usize,
    pub keyword: Option<Range<usize>>,
    pub priority: Option<Range<usize>>,
    pub commented: bool,
    pub title: Range<usize>,
    pub tags: Option<Range<usize>>,
    pub planning: Option<Range<usize>>,
    pub properties: Option<PropertyDrawer>,
    pub subtree_end: usize,
    pub subtree_end_idx: usize,
    pub parent: Option<usize>,
    pub first_child: Option<usize>,
    pub next_sibling: Option<usize>,
    pub prev_sibling: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    pub headlines: Vec<Headline>,
    pub preamble_end: usize,
    pub file_properties: Option<PropertyDrawer>,
    pub bom: bool,
    pub crlf: bool,
}

impl Headline {
    pub fn tag_list<'a>(&self, text: &'a str) -> Vec<&'a str> {
        match &self.tags {
            Some(r) => text[r.clone()].split(':').filter(|t| !t.is_empty()).collect(),
            None => Vec::new(),
        }
    }
}

/// Index of the headline whose line starts at or before `offset` (the last such one).
pub fn heading_index_at(o: &Outline, offset: usize) -> Option<usize> {
    o.headlines.partition_point(|h| h.line_start <= offset).checked_sub(1)
}

pub fn subtree_range(o: &Outline, idx: usize) -> Range<usize> {
    let h = &o.headlines[idx];
    h.line_start..h.subtree_end
}

pub fn is_descendant(o: &Outline, ancestor: usize, candidate: usize) -> bool {
    candidate > ancestor && candidate < o.headlines[ancestor].subtree_end_idx
}

/// Titles from the root ancestor down to `idx`.
pub fn outline_path<'a>(o: &Outline, text: &'a str, idx: usize) -> Vec<&'a str> {
    let mut path = Vec::new();
    let mut cur = Some(idx);
    while let Some(i) = cur {
        let h = &o.headlines[i];
        path.push(&text[h.title.clone()]);
        cur = h.parent;
    }
    path.reverse();
    path
}

/// `Some(i)` when `offset` is on headline `i`'s own line.
pub fn headline_on_line(o: &Outline, offset: usize) -> Option<usize> {
    let i = heading_index_at(o, offset)?;
    let h = &o.headlines[i];
    (offset < h.next_line || offset <= h.line_end).then_some(i)
}

/// The headline starting exactly at `offset`, if its outline path equals `olpath`.
pub fn heading_matching(o: &Outline, text: &str, offset: usize, olpath: &[String]) -> Option<usize> {
    let i = o.headlines.binary_search_by_key(&offset, |h| h.line_start).ok()?;
    let path = outline_path(o, text, i);
    (path.len() == olpath.len() && path.iter().zip(olpath).all(|(a, b)| *a == b.as_str())).then_some(i)
}
