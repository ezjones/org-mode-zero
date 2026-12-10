//! The reader's pure half: which compile a result belongs to, the page cache, the part of a
//! long file the preview compiles, zoom, visible pages and places in the document. No GPUI
//! here; images are generic so the reader owns their release.

use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;

use org_core::{subtree_range, Document};
use org_export::pdf::Mark;
use org_export::ir::Scope;

/// The most source bytes one preview compiles.
pub const PREVIEW_MAX_BYTES: usize = 1_000_000;
pub const CACHE_PAGES: usize = 24;
pub const PREVIEW_DEBOUNCE_MS: u64 = 2_000;
pub const THUMB_PX_PER_PT: f32 = 0.3;
pub const ZOOM_STEPS: [f32; 8] = [0.5, 0.67, 0.8, 1.0, 1.25, 1.5, 2.0, 3.0];

/// Which compile a result belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Gen(pub u64);

/// Page images by page; at most `cap`, the oldest out first.
#[derive(Debug, Clone, PartialEq)]
pub struct PageCache<T> {
    cap: usize,
    entries: VecDeque<(usize, T)>,
}

impl<T> PageCache<T> {
    pub fn get(&self, page: usize) -> Option<&T> {
        self.entries.iter().find(|(p, _)| *p == page).map(|(_, v)| v)
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Store a page; returns what left (a replaced image, and the oldest past `cap`).
    fn put(&mut self, page: usize, value: T) -> Vec<T> {
        let mut out = Vec::new();
        if let Some(i) = self.entries.iter().position(|(p, _)| *p == page) {
            out.extend(self.entries.remove(i).map(|(_, v)| v));
        }
        self.entries.push_back((page, value));
        while self.entries.len() > self.cap {
            out.extend(self.entries.pop_front().map(|(_, v)| v));
        }
        out
    }
}

/// What one reader holds. Every image that leaves it is returned, to be released with
/// `drop_image`; a stale or late image was never held and is simply dropped.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewModel<T> {
    pub r#gen: Gen,
    pub template: String,
    pub cache: PageCache<T>,
    pub sizes: Result<Vec<(f32, f32)>, String>,
    pub thumbs: BTreeMap<String, T>,
    closed: bool,
}

impl<T> PreviewModel<T> {
    pub fn new(template: impl Into<String>) -> Self {
        PreviewModel {
            r#gen: Gen::default(),
            template: template.into(),
            cache: PageCache { cap: CACHE_PAGES, entries: VecDeque::new() },
            sizes: Ok(Vec::new()),
            thumbs: BTreeMap::new(),
            closed: false,
        }
    }

    /// A new compile: results of earlier ones can no longer land. The pages already shown stay.
    pub fn bump(&mut self) -> Gen {
        self.r#gen = Gen(self.r#gen.0 + 1);
        self.r#gen
    }

    fn accepts(&self, g: Gen) -> bool {
        !self.closed && g == self.r#gen
    }

    /// The compile for `g` finished. False if it was dropped.
    pub fn land_doc(&mut self, g: Gen, sizes: Result<Vec<(f32, f32)>, String>) -> bool {
        let ok = self.accepts(g);
        if ok {
            self.sizes = sizes;
        }
        ok
    }

    /// A page rendered for `g`. None if it was dropped; otherwise what the cache let go of.
    pub fn land_page(&mut self, g: Gen, page: usize, img: T) -> Option<Vec<T>> {
        self.accepts(g).then(|| self.cache.put(page, img))
    }

    /// A template's thumbnail rendered for `g`: returns the one it replaces.
    pub fn land_thumb(&mut self, g: Gen, id: &str, img: T) -> Option<T> {
        if !self.accepts(g) {
            return None;
        }
        self.thumbs.insert(id.to_string(), img)
    }

    /// The reader closed: hands back every image; nothing lands afterwards.
    pub fn close(&mut self) -> Vec<T> {
        self.closed = true;
        let pages = std::mem::take(&mut self.cache.entries).into_iter().map(|(_, v)| v);
        pages.chain(std::mem::take(&mut self.thumbs).into_values()).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zoom {
    FitWidth,
    FitPage,
    Scale(f32),
}

impl Zoom {
    /// The next step above; a fit mode steps from 100%.
    pub fn step_in(self) -> Zoom {
        let now = self.step_from();
        Zoom::Scale(ZOOM_STEPS.into_iter().find(|&s| s > now).unwrap_or(ZOOM_STEPS[ZOOM_STEPS.len() - 1]))
    }

    /// The next step below; a fit mode steps from 100%.
    pub fn step_out(self) -> Zoom {
        let now = self.step_from();
        Zoom::Scale(ZOOM_STEPS.into_iter().rev().find(|&s| s < now).unwrap_or(ZOOM_STEPS[0]))
    }

    fn step_from(self) -> f32 {
        match self {
            Zoom::Scale(s) => s,
            Zoom::FitWidth | Zoom::FitPage => 1.0,
        }
    }

    /// Pixels per point. A fit with no page or pane size yet is 1.
    pub fn scale(self, page_w_pt: f32, page_h_pt: f32, pane_w: f32, pane_h: f32) -> f32 {
        let fit = |page: f32, pane: f32| if page > 0.0 && pane > 0.0 { pane / page } else { 1.0 };
        match self {
            Zoom::FitWidth => fit(page_w_pt, pane_w),
            Zoom::FitPage => fit(page_w_pt, pane_w).min(fit(page_h_pt, pane_h)),
            Zoom::Scale(s) => s,
        }
    }
}

/// The source range of `scope` the preview compiles, at most `max` bytes, and, when that cuts
/// it, how many of its sections (the direct children: top-level headings for a file) are shown
/// out of all. The cut falls after the last whole section that fits; if not even the first
/// does, before the last deeper heading that fits, else after the last line that does.
pub fn cap_scope(doc: &Document, scope: Scope, max: usize) -> (Range<usize>, Option<(usize, usize)>) {
    let (parent, whole) = match scope {
        Scope::File => (None, 0..doc.text.len()),
        Scope::Subtree(i) => (Some(i), subtree_range(&doc.outline, i)),
    };
    if whole.len() <= max {
        return (whole, None);
    }
    let limit = whole.start + max;
    let headlines = &doc.outline.headlines;
    let sections: Vec<_> = headlines.iter().filter(|h| h.parent == parent).collect();
    let after_section = sections.iter().map(|h| h.subtree_end).take_while(|&end| end <= limit).last();
    let end = after_section
        .or_else(|| {
            let first = sections.first()?.line_start;
            headlines.iter().map(|h| h.line_start).take_while(|&at| at <= limit).filter(|&at| at > first).last()
        })
        .unwrap_or_else(|| {
            let fits = &doc.text.as_bytes()[whole.start..limit];
            match fits.iter().rposition(|&b| b == b'\n') {
                Some(i) => whole.start + i + 1,
                None => (whole.start..=limit).rev().find(|&i| doc.text.is_char_boundary(i)).unwrap_or(whole.start),
            }
        });
    let shown = sections.iter().filter(|h| h.line_start < end).count();
    (whole.start..end, Some((shown, sections.len())))
}

/// The pages crossing the viewport, plus one either side. Pages are stacked from 0, `gap` apart.
pub fn visible_pages(scroll_top: f32, pane_h: f32, page_h_px: &[f32], gap: f32) -> Range<usize> {
    let n = page_h_px.len();
    if n == 0 {
        return 0..0;
    }
    let (mut top, mut first, mut end) = (0.0, n - 1, 0);
    for (i, h) in page_h_px.iter().enumerate() {
        if top >= scroll_top + pane_h {
            break;
        }
        if top + h > scroll_top {
            first = first.min(i);
        }
        end = i + 1;
        top += h + gap;
    }
    let first = first.min(end.saturating_sub(1));
    first.saturating_sub(1)..(end + 1).min(n)
}

/// Where the heading `anchor` starts: page and y in points.
pub fn place_of(marks: &[Mark], anchor: &str) -> Option<(usize, f32)> {
    // Marks rise by source offset, so the first one under an anchor is its heading's.
    marks.iter().find(|m| m.heading.as_ref().is_some_and(|h| h.2 == anchor)).map(|m| (m.page, m.y_pt))
}

/// The last mark at or before a point, by page then height (a footnote's mark sits away from
/// its source order).
fn last_before<'a>(marks: impl Iterator<Item = &'a Mark>, page: usize, y_pt: f32) -> Option<&'a Mark> {
    marks
        .filter(|m| m.page < page || (m.page == page && m.y_pt <= y_pt))
        .max_by(|a, b| a.page.cmp(&b.page).then(a.y_pt.total_cmp(&b.y_pt)))
}

/// The anchor of the heading a point is under.
pub fn anchor_at(marks: &[Mark], page: usize, y_pt: f32) -> Option<String> {
    let headed = marks.iter().filter(|m| m.heading.as_ref().is_some_and(|h| !h.2.is_empty()));
    last_before(headed, page, y_pt)?.heading.as_ref().map(|h| h.2.clone())
}

/// The source offset of the block at a point.
pub fn source_at(marks: &[Mark], page: usize, y_pt: f32) -> Option<usize> {
    last_before(marks.iter(), page, y_pt).map(|m| m.src)
}

#[cfg(test)]
mod tests {
    use super::*;
    use org_core::Defaults;

    fn doc(text: String) -> Document {
        Document::parse(text, &Defaults::default())
    }

    #[test]
    fn stale_generation_dropped() {
        let mut m: PreviewModel<u8> = PreviewModel::new("article");
        let old = m.bump();
        let now = m.bump();
        assert!(old < now);
        assert!(!m.land_doc(old, Ok(vec![(612.0, 792.0)])));
        assert_eq!(m.land_page(old, 0, 1), None);
        assert_eq!(m.land_thumb(old, "article", 2), None);
        assert_eq!(m.sizes, Ok(vec![]));
        assert!(m.cache.is_empty());
        assert!(m.thumbs.is_empty());

        assert!(m.land_doc(now, Ok(vec![(595.0, 842.0)])));
        assert_eq!(m.land_page(now, 0, 3), Some(vec![]));
        assert_eq!(m.land_thumb(now, "article", 4), None);
        assert_eq!(m.sizes, Ok(vec![(595.0, 842.0)]));
        assert_eq!(m.cache.get(0), Some(&3));
        assert_eq!(m.thumbs.get("article"), Some(&4));
    }

    #[test]
    fn cache_evicts_oldest_and_close_releases() {
        let mut m: PreviewModel<usize> = PreviewModel::new("article");
        let g = m.bump();
        for page in 0..CACHE_PAGES {
            assert_eq!(m.land_page(g, page, page), Some(vec![]));
        }
        assert_eq!(m.land_page(g, 24, 24), Some(vec![0]));
        assert_eq!(m.cache.len(), 24);
        assert_eq!(m.cache.get(0), None);
        // A page landed again hands back the image it replaces.
        assert_eq!(m.land_page(g, 5, 500), Some(vec![5]));
        assert_eq!(m.land_thumb(g, "book", 100), None);
        assert_eq!(m.land_thumb(g, "book", 101), Some(100));

        let mut released = m.close();
        released.sort_unstable();
        let mut held: Vec<usize> = (1..25).filter(|p| *p != 5).chain([101, 500]).collect();
        held.sort_unstable();
        assert_eq!(released, held);
        assert!(m.cache.is_empty() && m.thumbs.is_empty());

        // Nothing lands once closed, not even under a newer generation.
        for g in [g, m.r#gen, m.bump()] {
            assert!(!m.land_doc(g, Ok(vec![(1.0, 1.0)])));
            assert_eq!(m.land_page(g, 0, 1), None);
            assert_eq!(m.land_thumb(g, "book", 1), None);
        }
        assert!(m.cache.is_empty() && m.thumbs.is_empty());
    }

    #[test]
    fn scope_capped_at_heading_boundary() {
        let journal = doc(org_fixtures::journal(3_500_000, 7));
        let tops: Vec<usize> = journal.outline.headlines.iter().filter(|h| h.parent.is_none()).map(|h| h.line_start).collect();
        let (range, cut) = cap_scope(&journal, Scope::File, PREVIEW_MAX_BYTES);
        assert_eq!(range.start, 0);
        assert!(range.end <= PREVIEW_MAX_BYTES);
        let shown = tops.iter().position(|&at| at == range.end).expect("ends at a top-level heading's line start");
        assert!(tops[shown + 1] > PREVIEW_MAX_BYTES, "the next whole section would not fit");
        assert_eq!(cut, Some((shown, tops.len())));

        let novel = org_fixtures::novel(150_000, 1);
        assert!(novel.len() < PREVIEW_MAX_BYTES, "{}", novel.len());
        let len = novel.len();
        assert_eq!(cap_scope(&doc(novel), Scope::File, PREVIEW_MAX_BYTES), (0..len, None));
        let small = doc("intro\n* A\n** B\ntext\n* C\n".into());
        assert_eq!(cap_scope(&small, Scope::File, PREVIEW_MAX_BYTES), (0..small.text.len(), None));

        // A subtree is cut between its children (same parent), from its own heading.
        let tree = doc("* P\n*** deep\n1234567890\n** mid\n1234567890\n** last\n1234567890\n* Q\n".into());
        let last = tree.text.find("** last").unwrap();
        assert_eq!(cap_scope(&tree, Scope::Subtree(0), last + 5), (0..last, Some((2, 3))));
        // A first section too big on its own is cut inside, never past the limit.
        let deep = doc("* Huge\naaaa\n** one\nbbbb\n** two\ncccc\n".into());
        let two = deep.text.find("** two").unwrap();
        assert_eq!(cap_scope(&deep, Scope::File, two + 3), (0..two, Some((1, 1))));
        let flat = doc("año\nañada\n".into());
        assert_eq!(cap_scope(&flat, Scope::File, 8), (0..5, Some((0, 0))));
        assert_eq!(cap_scope(&doc("añañ".into()), Scope::File, 2), (0..1, Some((0, 0))));
    }

    #[test]
    fn place_and_source_from_marks() {
        let mark = |src, page, y_pt, n: usize| Mark { src, page, y_pt, heading: Some((1, format!("H{n}"), format!("h-{n}"))) };
        let marks = [
            Mark { src: 0, page: 0, y_pt: 40.0, heading: None },
            mark(10, 0, 80.0, 1),
            mark(20, 0, 120.0, 1),
            mark(30, 2, 60.0, 2),
            mark(40, 2, 200.0, 2),
            mark(50, 3, 90.0, 2),
            mark(60, 5, 50.0, 3),
        ];
        assert_eq!(place_of(&marks, "h-2"), Some((2, 60.0)));
        assert_eq!(place_of(&marks, "h-9"), None);
        assert_eq!(anchor_at(&marks, 4, 100.0).as_deref(), Some("h-2"));
        assert_eq!(anchor_at(&marks, 2, 59.0).as_deref(), Some("h-1"));
        assert_eq!(anchor_at(&marks, 2, 60.0).as_deref(), Some("h-2"));
        assert_eq!(anchor_at(&marks, 0, 50.0), None);
        assert_eq!(source_at(&marks, 4, 100.0), Some(50));
        assert_eq!(source_at(&marks, 2, 100.0), Some(30));
        assert_eq!(source_at(&marks, 0, 10.0), None);
    }

    #[test]
    fn visible_pages_bounded_and_zoom_steps() {
        let pages = vec![800.0; 500];
        assert_eq!(visible_pages(40_000.0, 900.0, &pages, 0.0), 49..53);
        assert_eq!(visible_pages(0.0, 900.0, &pages, 0.0), 0..3);
        assert_eq!(visible_pages(1e9, 900.0, &pages, 0.0), 498..500);
        assert_eq!(visible_pages(0.0, 900.0, &[], 0.0), 0..0);
        // The gap counts: with 10 px between pages, 815 is already inside the second.
        assert_eq!(visible_pages(815.0, 100.0, &pages, 10.0), 0..3);

        assert_eq!(Zoom::Scale(1.0).step_in(), Zoom::Scale(1.25));
        assert_eq!(Zoom::Scale(1.0).step_out(), Zoom::Scale(0.8));
        assert_eq!(Zoom::Scale(0.9).step_in(), Zoom::Scale(1.0));
        assert_eq!(Zoom::Scale(3.0).step_in(), Zoom::Scale(3.0));
        assert_eq!(Zoom::Scale(0.5).step_out(), Zoom::Scale(0.5));
        assert_eq!(Zoom::FitWidth.step_in(), Zoom::Scale(1.25));
        assert_eq!(Zoom::FitPage.step_out(), Zoom::Scale(0.8));

        assert!((Zoom::FitWidth.scale(612.0, 792.0, 600.0, 400.0) - 0.98).abs() < 0.005);
        assert!((Zoom::FitPage.scale(612.0, 792.0, 600.0, 396.0) - 0.5).abs() < 0.001);
        assert_eq!(Zoom::Scale(1.5).scale(612.0, 792.0, 600.0, 400.0), 1.5);
        assert_eq!(Zoom::FitWidth.scale(612.0, 792.0, 0.0, 0.0), 1.0);
    }
}
