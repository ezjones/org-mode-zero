//! Org export: a format-neutral tree built from a document, and (later) its renderers.
//! Pure: it takes text in and gives bytes out.

pub mod html;
pub mod ir;
mod markdown;
pub mod pdf;
pub mod template;
mod docx;
mod dump;
mod epub;
mod from_org;
mod inline;
mod zip;

pub use crate::template::{
    builtin, builtins, guess_kind, sample_assets, user_template, DocKind, PageSize, Template, Tokens, TypstSrc, API_VERSION,
};

use crate::ir::Export;
use typst::foundations::Bytes;
use typst::visualize::{ExchangeFormat, RasterImage, SvgImage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Markdown,
    Html,
    Pdf,
    Docx,
    Epub,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatSpec {
    pub id: Format,
    pub label: &'static str,
    pub blurb: &'static str,
    /// Also the format's name in a user template's manifest.
    pub extension: &'static str,
}

/// Every format, in the order they are offered.
pub const FORMATS: &[FormatSpec] = &[
    FormatSpec { id: Format::Markdown, label: "Markdown", blurb: "Plain text with CommonMark marks, as one .md file.", extension: "md" },
    FormatSpec { id: Format::Html, label: "HTML", blurb: "A self-contained page. Open it in any browser.", extension: "html" },
    FormatSpec { id: Format::Pdf, label: "PDF", blurb: "Typeset pages, set in the chosen template.", extension: "pdf" },
    FormatSpec { id: Format::Docx, label: "Word", blurb: "A .docx for Word and other word processors.", extension: "docx" },
    FormatSpec { id: Format::Epub, label: "EPUB", blurb: "An e-book: one chapter per top-level heading.", extension: "epub" },
];

/// The images a document links to, by the source as written.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Assets {
    pub images: std::collections::BTreeMap<String, Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    /// Typst refused the document, or the PDF could not be written.
    Pdf(String),
}

/// The bytes of `e` in `format`, set in `t`.
pub fn build(e: &Export, format: Format, t: &Template, a: &Assets) -> Result<Vec<u8>, ExportError> {
    match format {
        // Every format but PDF writes what a template's Typst would read from properties and keywords.
        Format::Html => Ok(html::html_document(&template::materialise(e, t), t, a).into_bytes()),
        Format::Markdown => Ok(markdown::document(&template::materialise(e, t)).into_bytes()),
        Format::Docx => {
            let e = template::materialise(e, t);
            Ok(docx::build(&e.root, &t.tokens, a))
        }
        Format::Epub => {
            let e = template::materialise(e, t);
            Ok(epub::build(&e, &t.tokens, a))
        }
        Format::Pdf => pdf::document(e, t, a).and_then(|d| d.to_pdf()).map_err(ExportError::Pdf),
    }
}

/// An image of `Assets` that decodes: what DOCX and EPUB embed.
pub(crate) struct Picture<'a> {
    pub(crate) data: &'a [u8],
    /// `image<n>.<ext>`, `n` by first appearance.
    pub(crate) name: String,
    pub(crate) extension: &'static str,
    pub(crate) mime: &'static str,
    /// In pixels.
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// A vector image, which has no pixels of its own.
    pub(crate) svg: bool,
}

/// The images an export embeds, in the order they are first written.
pub(crate) struct Media<'a> {
    assets: &'a Assets,
    pub(crate) pictures: Vec<Picture<'a>>,
}

impl<'a> Media<'a> {
    pub(crate) fn new(assets: &'a Assets) -> Self {
        Media { assets, pictures: Vec::new() }
    }

    /// The place of `src` in `pictures`; `None` when `Assets` has no image of it, or its bytes
    /// are none Typst reads (the type is told by the bytes, not the name, but for SVG).
    pub(crate) fn add(&mut self, src: &str) -> Option<usize> {
        let data = self.assets.images.get(src)?.as_slice();
        if let Some(at) = self.pictures.iter().position(|p| std::ptr::eq(p.data, data)) {
            return Some(at);
        }
        let bytes = Bytes::new(data.to_vec());
        let (extension, mime, width, height, svg) = match ExchangeFormat::detect(data) {
            Some(format) => {
                let image = RasterImage::plain(bytes, format).ok()?;
                let (extension, mime) = match format {
                    ExchangeFormat::Png => ("png", "image/png"),
                    ExchangeFormat::Jpg => ("jpg", "image/jpeg"),
                    ExchangeFormat::Gif => ("gif", "image/gif"),
                    ExchangeFormat::Webp => ("webp", "image/webp"),
                };
                (extension, mime, f64::from(image.width()), f64::from(image.height()), false)
            }
            None => {
                src.rsplit_once('.').filter(|(_, e)| e.eq_ignore_ascii_case("svg"))?;
                // Reads no file: Typst refuses an SVG's links to other files here.
                let image = SvgImage::new(bytes).ok()?;
                ("svg", "image/svg+xml", image.width(), image.height(), true)
            }
        };
        let name = format!("image{}.{extension}", self.pictures.len() + 1);
        self.pictures.push(Picture { data, name, extension, mime, width, height, svg });
        Some(self.pictures.len() - 1)
    }
}

/// What stands for an image that is not embedded: its file name.
pub(crate) fn alt_text(src: &str) -> &str {
    src.rsplit('/').next().unwrap_or(src)
}

/// A file name for an export of `title`: characters no file system takes are removed.
/// Callers pass the title, or the file's stem when the title is empty.
pub fn suggested_name(title: &str, format: Format) -> String {
    let extension = FORMATS.iter().find(|f| f.id == format).map_or("md", |f| f.extension);
    let safe: String = title.chars().filter(|&c| !c.is_control() && !"\\/:*?\"<>|".contains(c)).collect();
    let safe = safe.trim();
    format!("{}.{extension}", if safe.is_empty() { "export" } else { safe })
}
