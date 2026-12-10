//! A compiled document held as pages: what the reader shows. The same document is turned into the
//! PDF's bytes, so the preview cannot disagree with the file.

use typst::foundations::{Content, Label, Selector};
use typst::introspection::{Introspector, MetadataElem};
use typst::layout::{Frame, FrameItem};
use typst::utils::PicoStr;
use typst_layout::PagedDocument;

use super::markup::{label_of, Head};
use super::{compile, guarded, messages};
use crate::ir::Export;
use crate::{Assets, Template};

/// A compiled document, held as pages.
#[derive(Debug)]
pub struct Document {
    inner: PagedDocument,
    headings: Vec<Head>,
}

/// Where a source offset lands, and the heading it is under.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub src: usize,
    /// From 0.
    pub page: usize,
    pub y_pt: f32,
    /// Level, title, anchor.
    pub heading: Option<(usize, String, String)>,
}

/// One page as pixels: RGBA, row by row. Pages are opaque, so premultiplied and straight alpha
/// are the same bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// `e` set in `t`; the error is Typst's own message.
pub fn document(e: &Export, t: &Template, a: &Assets) -> Result<Document, String> {
    compile(e, t, a).map(|(inner, headings)| Document { inner, headings })
}

impl Document {
    pub fn page_count(&self) -> usize {
        self.inner.pages().len()
    }

    /// The page's size in points, or none past the last page.
    pub fn page_size_pt(&self, i: usize) -> Option<(f32, f32)> {
        let size = self.inner.pages().get(i)?.frame.size();
        Some((size.x.to_pt() as f32, size.y.to_pt() as f32))
    }

    /// Page `i` rasterised at `px_per_pt` pixels per point.
    pub fn render_page(&self, i: usize, px_per_pt: f32) -> Result<Rendered, String> {
        let page = self.inner.pages().get(i).ok_or_else(|| format!("no page {} (the document has {})", i + 1, self.page_count()))?;
        if !(px_per_pt.is_finite() && px_per_pt > 0.0) {
            return Err(format!("cannot render at {px_per_pt} px/pt"));
        }
        guarded(|| {
            let options = typst_render::RenderOptions {
                pixel_per_pt: typst::utils::Scalar::new(f64::from(px_per_pt)),
                render_bleed: false,
            };
            let pixmap = typst_render::render(page, &options);
            Ok(Rendered { width: pixmap.width(), height: pixmap.height(), rgba: pixmap.take() })
        })
    }

    pub fn to_pdf(&self) -> Result<Vec<u8>, String> {
        guarded(|| typst_pdf::pdf(&self.inner, &typst_pdf::PdfOptions::default()).map_err(messages))
    }

    /// The text of each page in reading order (top to bottom, left to right), footer included.
    pub fn page_texts(&self) -> Vec<String> {
        let text = |page: &typst_layout::Page| {
            let mut runs = Vec::new();
            frame_text(&page.frame, 0.0, 0.0, &mut runs);
            runs.sort_by(|a, b| a.0.round().total_cmp(&b.0.round()).then(a.1.total_cmp(&b.1)));
            runs.into_iter().map(|r| r.2).collect::<Vec<_>>().join(" ")
        };
        self.inner.pages().iter().map(text).collect()
    }

    /// Where the blocks and headings of the source are, by rising source offset.
    pub fn marks(&self) -> Vec<Mark> {
        let introspector = self.inner.introspector();
        let labelled = |name: &str| {
            let label = Label::new(PicoStr::intern(name));
            label.map(|l| introspector.query(&Selector::Label(l))).unwrap_or_default()
        };
        let place = |content: &Content| {
            let at = introspector.position(content.location()?)?;
            Some((at.page.get() - 1, at.point.y.to_pt() as f32))
        };
        let under = |src: usize| {
            let before = self.headings.partition_point(|h| h.src <= src);
            let head = self.headings[..before].last()?;
            Some((head.level, head.title.clone(), head.anchor.clone()))
        };
        let mark = |src: usize, content: &Content| {
            let (page, y_pt) = place(content)?;
            Some(Mark { src, page, y_pt, heading: under(src) })
        };
        // Headings first: the sort is stable, so theirs is the mark kept for their offset.
        let mut out: Vec<Mark> = self
            .headings
            .iter()
            .filter(|h| !h.anchor.is_empty())
            .filter_map(|h| {
                let found = labelled(&label_of(&h.anchor));
                let heading = found.iter().find(|c| c.to_packed::<MetadataElem>().is_none())?;
                mark(h.src, heading)
            })
            .collect();
        out.extend(labelled("en-src").iter().filter_map(|c| {
            let src = c.to_packed::<MetadataElem>()?.value.clone().cast::<i64>().ok()?;
            mark(usize::try_from(src).ok()?, c)
        }));
        out.sort_by_key(|m| m.src);
        out.dedup_by_key(|m| m.src);
        out
    }
}

fn frame_text(frame: &Frame, dx: f64, dy: f64, out: &mut Vec<(f64, f64, String)>) {
    for (pos, item) in frame.items() {
        match item {
            FrameItem::Text(t) => out.push((dy + pos.y.to_pt(), dx + pos.x.to_pt(), t.text.to_string())),
            FrameItem::Group(g) => {
                let (x, y) = (dx + pos.x.to_pt() + g.transform.tx.to_pt(), dy + pos.y.to_pt() + g.transform.ty.to_pt());
                frame_text(&g.frame, x, y, out);
            }
            _ => {}
        }
    }
}

/// [`Document::page_texts`] of `e` set in `t`.
pub fn page_texts(e: &Export, t: &Template, a: &Assets) -> Result<Vec<String>, String> {
    Ok(document(e, t, a)?.page_texts())
}
