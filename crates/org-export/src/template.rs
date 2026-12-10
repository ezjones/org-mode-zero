//! The template registry. Export font families are named here and in the built-in `.typ`
//! files, nowhere else.

use crate::ir::{Export, Kind, Node};
use crate::{Assets, Format, FORMATS};

/// What sort of document a template is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocKind {
    Novel,
    Manuscript,
    Story,
    Article,
    Report,
    Document,
    Resume,
    Letter,
    Ebook,
}

impl DocKind {
    pub const ALL: [DocKind; 9] = [
        DocKind::Novel,
        DocKind::Manuscript,
        DocKind::Story,
        DocKind::Article,
        DocKind::Report,
        DocKind::Document,
        DocKind::Resume,
        DocKind::Letter,
        DocKind::Ebook,
    ];

    /// The kind's name, as a user template's manifest writes it.
    pub fn id(self) -> &'static str {
        match self {
            DocKind::Novel => "novel",
            DocKind::Manuscript => "manuscript",
            DocKind::Story => "story",
            DocKind::Article => "article",
            DocKind::Report => "report",
            DocKind::Document => "document",
            DocKind::Resume => "resume",
            DocKind::Letter => "letter",
            DocKind::Ebook => "ebook",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub w_pt: f32,
    pub h_pt: f32,
}

/// A template's look, as every renderer but a template's own Typst reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct Tokens {
    pub page: PageSize,
    pub margin_pt: f32,
    /// The text family.
    pub font: &'static str,
    /// The CSS stack for text, and for code.
    pub css_font: &'static str,
    pub css_mono: &'static str,
    pub size_pt: f32,
    /// CSS-style line height: the pitch of lines, in ems.
    pub line_height: f32,
    pub justify: bool,
    /// First-line indent in ems, or none.
    pub indent_em: Option<f32>,
    /// A chapter opens on a raised initial.
    pub initial: bool,
    /// A book's chapter opening: the sink above a centred title, in ems, or none.
    pub opening_em: Option<f32>,
    /// Extra space between paragraphs, in ems.
    pub para_gap_em: Option<f32>,
    /// Headings are numbered.
    pub numbered: bool,
    /// The heading colour, `#rrggbb`.
    pub accent: &'static str,
    pub page_numbers: bool,
    /// The measure of a screen page.
    pub max_width_em: f32,
    /// The contents depth when the document does not say, or no contents.
    pub toc_default: Option<usize>,
}

/// Where a template's Typst source comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypstSrc {
    Builtin(&'static str),
    /// `template.typ`, then the folder's other files by relative `/` path.
    User { main: String, files: Vec<(String, Vec<u8>)> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub id: String,
    pub label: String,
    pub kind: DocKind,
    pub formats: Vec<Format>,
    pub default_format: Format,
    pub tokens: Tokens,
    pub typst: TypstSrc,
    /// Org text.
    pub sample: Option<String>,
    pub user: bool,
}

/// The version of the Typst interface user templates are written against.
pub const API_VERSION: u32 = 1;

const LETTER: PageSize = PageSize { w_pt: 612.0, h_pt: 792.0 };
const A4: PageSize = PageSize { w_pt: 595.28, h_pt: 841.89 };
/// 6 x 9 in, a trade paperback.
const TRADE: PageSize = PageSize { w_pt: 432.0, h_pt: 648.0 };
/// 7 x 10 in.
const ARTICLE: PageSize = PageSize { w_pt: 504.0, h_pt: 720.0 };
/// 4.5 x 6.5 in, a screen's page.
const SCREEN: PageSize = PageSize { w_pt: 324.0, h_pt: 468.0 };
/// The typewriter draft: a manuscript by kind, with none of the submission format's marks.
const PLAIN_MANUSCRIPT: &str = "manuscript-mono";
/// The largest page PDF allows.
const MAX_PAGE_PT: f32 = 14_400.0;

const SERIF: (&str, &str) = ("EB Garamond", "\"EB Garamond\", Georgia, serif");
const SANS: (&str, &str) = ("Atkinson Hyperlegible", "\"Atkinson Hyperlegible\", Verdana, sans-serif");
const MONO: (&str, &str) = ("IBM Plex Mono", "\"IBM Plex Mono\", \"Courier New\", monospace");

/// The fonts PDF is set in, the families above: no other font is ever read.
pub(crate) const FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/EBGaramond-Regular.ttf"),
    include_bytes!("../fonts/EBGaramond-Italic.ttf"),
    include_bytes!("../fonts/EBGaramond-Bold.ttf"),
    include_bytes!("../fonts/EBGaramond-BoldItalic.ttf"),
    include_bytes!("../fonts/AtkinsonHyperlegible-Regular.ttf"),
    include_bytes!("../fonts/AtkinsonHyperlegible-Italic.ttf"),
    include_bytes!("../fonts/AtkinsonHyperlegible-Bold.ttf"),
    include_bytes!("../fonts/AtkinsonHyperlegible-BoldItalic.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Italic.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Bold.ttf"),
    include_bytes!("../fonts/IBMPlexMono-BoldItalic.ttf"),
];

pub(crate) const DOCUMENT_TYP: &str = include_str!("../typst/document.typ");
const ARTICLE_TYP: &str = include_str!("../typst/article.typ");
const STORY_TYP: &str = include_str!("../typst/story.typ");
const REPORT_TYP: &str = include_str!("../typst/report.typ");
const NOVEL_TYP: &str = include_str!("../typst/novel.typ");
const MANUSCRIPT_TYP: &str = include_str!("../typst/manuscript.typ");
const RESUME_CLASSIC_TYP: &str = include_str!("../typst/resume-classic.typ");
const RESUME_MODERN_TYP: &str = include_str!("../typst/resume-modern.typ");
const LETTER_TYP: &str = include_str!("../typst/letter.typ");
const COVER_LETTER_TYP: &str = include_str!("../typst/cover-letter.typ");
const EBOOK_TYP: &str = include_str!("../typst/ebook.typ");
const MANUSCRIPT_MONO_TYP: &str = include_str!("../typst/manuscript-mono.typ");

/// The plain look the others differ from.
const PLAIN: Tokens = Tokens {
    page: A4,
    margin_pt: 70.87,
    font: SERIF.0,
    css_font: SERIF.1,
    css_mono: MONO.1,
    size_pt: 11.0,
    line_height: 1.45,
    justify: false,
    indent_em: None,
    initial: false,
    opening_em: None,
    para_gap_em: Some(0.6),
    numbered: false,
    accent: "#1a1a1a",
    page_numbers: true,
    max_width_em: 34.0,
    toc_default: None,
};

fn entry(id: &str, label: &str, kind: DocKind, tokens: Tokens) -> Template {
    Template {
        id: id.to_string(),
        label: label.to_string(),
        kind,
        formats: FORMATS.iter().map(|f| f.id).collect(),
        default_format: Format::Pdf,
        tokens,
        typst: TypstSrc::Builtin(""),
        sample: None,
        user: false,
    }
}

/// The built-in templates.
pub fn builtins() -> Vec<Template> {
    let article = Tokens {
        page: ARTICLE,
        margin_pt: 43.2,
        font: SANS.0,
        css_font: SANS.1,
        size_pt: 12.5,
        line_height: 1.6,
        para_gap_em: Some(0.9),
        accent: "#2f5d8a",
        page_numbers: false,
        ..PLAIN
    };
    let novel = Tokens {
        page: TRADE,
        margin_pt: 54.0,
        justify: true,
        line_height: 1.35,
        indent_em: Some(1.4),
        initial: true,
        para_gap_em: None,
        max_width_em: 32.0,
        ..PLAIN
    };
    let manuscript = Tokens {
        page: LETTER,
        margin_pt: 72.0,
        font: MONO.0,
        css_font: MONO.1,
        size_pt: 12.0,
        line_height: 2.0,
        indent_em: Some(2.0),
        para_gap_em: None,
        max_width_em: 40.0,
        ..PLAIN
    };
    let manuscript_mono = manuscript.clone();
    let ebook = Tokens {
        page: SCREEN,
        margin_pt: 30.0,
        size_pt: 13.5,
        justify: true,
        indent_em: Some(1.2),
        opening_em: Some(3.0),
        para_gap_em: None,
        max_width_em: 30.0,
        ..PLAIN
    };
    let resume = Tokens {
        page: LETTER,
        margin_pt: 54.0,
        size_pt: 10.5,
        line_height: 1.3,
        para_gap_em: Some(0.4),
        page_numbers: false,
        max_width_em: 44.0,
        ..PLAIN
    };
    let resume_modern = Tokens {
        font: SANS.0,
        css_font: SANS.1,
        size_pt: 10.0,
        line_height: 1.35,
        accent: "#0f6b66",
        ..resume.clone()
    };
    let letter = Tokens {
        page: LETTER,
        margin_pt: 72.0,
        size_pt: 12.0,
        line_height: 1.35,
        para_gap_em: Some(1.0),
        page_numbers: false,
        ..PLAIN
    };
    let cover_letter = Tokens {
        font: SANS.0,
        css_font: SANS.1,
        size_pt: 11.0,
        line_height: 1.45,
        accent: "#2f4b7c",
        ..letter.clone()
    };
    let story = Tokens {
        page: LETTER,
        margin_pt: 108.0,
        size_pt: 12.0,
        justify: true,
        indent_em: Some(1.4),
        para_gap_em: None,
        max_width_em: 32.0,
        ..PLAIN
    };
    let report = Tokens { line_height: 1.4, numbered: true, accent: "#1f3a52", max_width_em: 36.0, toc_default: Some(2), ..PLAIN };
    let document = Template {
        typst: TypstSrc::Builtin(DOCUMENT_TYP),
        sample: Some(include_str!("../samples/document.org").to_string()),
        ..entry("document", "Document", DocKind::Document, Tokens { margin_pt: 85.04, size_pt: 11.5, ..PLAIN })
    };
    vec![
        document,
        Template {
            typst: TypstSrc::Builtin(ARTICLE_TYP),
            sample: Some(include_str!("../samples/article.org").to_string()),
            ..entry("article", "Article", DocKind::Article, article)
        },
        Template {
            typst: TypstSrc::Builtin(NOVEL_TYP),
            sample: Some(include_str!("../samples/novel.org").to_string()),
            ..entry("novel", "Novel", DocKind::Novel, novel)
        },
        Template {
            typst: TypstSrc::Builtin(STORY_TYP),
            sample: Some(include_str!("../samples/story.org").to_string()),
            ..entry("story", "Short story", DocKind::Story, story)
        },
        Template {
            typst: TypstSrc::Builtin(REPORT_TYP),
            sample: Some(include_str!("../samples/report.org").to_string()),
            ..entry("report", "Report", DocKind::Report, report)
        },
        Template {
            typst: TypstSrc::Builtin(MANUSCRIPT_TYP),
            sample: Some(include_str!("../samples/manuscript.org").to_string()),
            ..entry("manuscript", "Standard manuscript", DocKind::Manuscript, manuscript)
        },
        // After `manuscript`, which is the first of its kind.
        Template {
            typst: TypstSrc::Builtin(MANUSCRIPT_MONO_TYP),
            sample: Some(include_str!("../samples/manuscript-mono.org").to_string()),
            ..entry(PLAIN_MANUSCRIPT, "Plain manuscript (mono)", DocKind::Manuscript, manuscript_mono)
        },
        Template {
            typst: TypstSrc::Builtin(RESUME_CLASSIC_TYP),
            sample: Some(include_str!("../samples/resume-classic.org").to_string()),
            ..entry("resume-classic", "Resume, classic", DocKind::Resume, resume)
        },
        Template {
            typst: TypstSrc::Builtin(RESUME_MODERN_TYP),
            sample: Some(include_str!("../samples/resume-modern.org").to_string()),
            ..entry("resume-modern", "Resume, modern", DocKind::Resume, resume_modern)
        },
        // A guessed letter takes the first of its kind.
        Template {
            typst: TypstSrc::Builtin(LETTER_TYP),
            sample: Some(include_str!("../samples/letter.org").to_string()),
            ..entry("letter", "Letter", DocKind::Letter, letter)
        },
        Template {
            typst: TypstSrc::Builtin(COVER_LETTER_TYP),
            sample: Some(include_str!("../samples/cover-letter.org").to_string()),
            ..entry("cover-letter", "Cover letter", DocKind::Letter, cover_letter)
        },
        Template {
            typst: TypstSrc::Builtin(EBOOK_TYP),
            sample: Some(include_str!("../samples/ebook.org").to_string()),
            default_format: Format::Epub,
            ..entry("ebook", "Ebook", DocKind::Ebook, ebook)
        },
    ]
}

pub fn builtin(id: &str) -> Option<Template> {
    builtins().into_iter().find(|t| t.id == id)
}

/// The made-up images a built-in sample links.
pub fn sample_assets(template_id: &str) -> Assets {
    // Keyed as the sample's links write them.
    let images: &[(&str, &[u8])] = match template_id {
        "document" => &[("images/garden-plan.png", include_bytes!("../samples/images/garden-plan.png"))],
        "article" => &[("images/tide-mill.png", include_bytes!("../samples/images/tide-mill.png"))],
        "report" => &[("images/night-riders.png", include_bytes!("../samples/images/night-riders.png"))],
        _ => &[],
    };
    Assets { images: images.iter().map(|&(src, data)| (src.to_string(), data.to_vec())).collect() }
}

/// The template in a user's `templates/<id>/` folder, or why it cannot be used. The manifest
/// has `label`, `kind`, `page`, `api` and optionally `formats` (file extensions); the look
/// outside Typst is that of the built-in of the same kind.
pub fn user_template(
    id: &str,
    toml: &str,
    main: String,
    files: Vec<(String, Vec<u8>)>,
    sample: Option<String>,
) -> Result<Template, String> {
    let manifest: toml::Table = toml.parse().map_err(|e: toml::de::Error| format!("template.toml: {}", e.message()))?;
    let value = |key: &str| manifest.get(key).ok_or_else(|| format!("template.toml: `{key}` is missing"));
    let text = |key: &str| value(key)?.as_str().ok_or_else(|| format!("template.toml: `{key}` is not a string"));
    // The version first: a newer manifest may mean anything by the other keys.
    let api = value("api")?;
    if api.as_integer() != Some(i64::from(API_VERSION)) {
        return Err(format!("template.toml: api {api}: written for a newer Org Mode Zero (this one reads api {API_VERSION})"));
    }
    let label = text("label")?.trim();
    if label.is_empty() {
        return Err("template.toml: `label` is empty".to_string());
    }
    let kind = text("kind")?;
    let kind = DocKind::ALL
        .into_iter()
        .find(|k| k.id() == kind)
        .ok_or_else(|| format!("template.toml: unknown kind \"{kind}\""))?;
    let page = text("page")?;
    let page = page_size(page).ok_or_else(|| format!("template.toml: unknown page \"{page}\""))?;
    let formats = match manifest.get("formats") {
        None => FORMATS.iter().map(|f| f.id).collect(),
        Some(v) => named_formats(v)?,
    };
    if main.trim().is_empty() {
        return Err("template.typ is missing or empty".to_string());
    }
    if let Some(error) = typst::syntax::parse(&main).errors_and_warnings().0.first() {
        return Err(format!("template.typ: {}", error.message));
    }
    let like = builtins().into_iter().find(|t| t.kind == kind).map_or(PLAIN, |t| t.tokens);
    Ok(Template {
        id: id.to_string(),
        label: label.to_string(),
        kind,
        default_format: if formats.contains(&Format::Pdf) { Format::Pdf } else { formats[0] },
        formats,
        tokens: Tokens { page, ..like },
        typst: TypstSrc::User { main, files },
        sample,
        user: true,
    })
}

/// `letter`, `a4`, `6x9` (inches) or `<w>x<h>pt`.
fn page_size(name: &str) -> Option<PageSize> {
    match name {
        "letter" => Some(LETTER),
        "a4" => Some(A4),
        "6x9" => Some(TRADE),
        _ => {
            let (w, h) = name.strip_suffix("pt")?.split_once('x')?;
            let side = |s: &str| s.parse::<f32>().ok().filter(|n| *n > 0.0 && *n <= MAX_PAGE_PT);
            Some(PageSize { w_pt: side(w)?, h_pt: side(h)? })
        }
    }
}

/// A manifest's `formats`: at least one, each a format's extension.
fn named_formats(value: &toml::Value) -> Result<Vec<Format>, String> {
    let bad = || "template.toml: `formats` is a list of \"md\", \"html\", \"pdf\", \"docx\", \"epub\"".to_string();
    let mut out = Vec::new();
    for name in value.as_array().ok_or_else(bad)? {
        let format = FORMATS.iter().find(|f| Some(f.extension) == name.as_str()).ok_or_else(bad)?.id;
        if !out.contains(&format) {
            out.push(format);
        }
    }
    if out.is_empty() {
        Err(bad())
    } else {
        Ok(out)
    }
}

/// A heading's property, if it has a value.
fn prop<'a>(n: &'a Node, key: &str) -> Option<&'a str> {
    n.props.iter().find(|(k, v)| k == key && !v.trim().is_empty()).map(|(_, v)| v.trim())
}

/// The kind of document `e` looks like.
pub fn guess_kind(e: &Export) -> DocKind {
    let headings = |level: usize| e.root.children.iter().filter(move |n| n.kind == Kind::Heading(level));
    if e.meta.iter().any(|(k, _)| k == "TO") {
        DocKind::Letter
    } else if headings(2).filter(|h| prop(h, "DATES").or(prop(h, "ORG")).is_some()).count() >= 2 {
        DocKind::Resume
    } else if headings(1).count() >= 3 && e.words >= 20_000 {
        DocKind::Novel
    } else {
        DocKind::Document
    }
}

/// The values of the keyword lines named `key`.
fn meta<'a>(e: &'a Export, key: &'a str) -> impl Iterator<Item = &'a str> {
    e.meta.iter().filter(move |(k, _)| k == key).map(|(_, v)| v.trim()).filter(|v| !v.is_empty())
}

fn node(kind: Kind, text: String, children: Vec<Node>, src: std::ops::Range<usize>) -> Node {
    Node { kind, text, children, anchor: None, lang: None, src, tags: Vec::new(), props: Vec::new() }
}

/// A paragraph of `lines`, each on a line of its own, or none.
fn stacked<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<Node> {
    let mut children = Vec::new();
    for line in lines {
        if !children.is_empty() {
            children.push(node(Kind::HardBreak, String::new(), Vec::new(), 0..0));
        }
        children.push(node(Kind::Text, line.to_string(), Vec::new(), 0..0));
    }
    (!children.is_empty()).then(|| node(Kind::Para, String::new(), children, 0..0))
}

fn paragraph(text: String, src: std::ops::Range<usize>) -> Node {
    node(Kind::Para, String::new(), vec![node(Kind::Text, text, Vec::new(), 0..0)], src)
}

/// `e` with what `t`'s kind keeps in properties and keywords written out as paragraphs, for the
/// formats that have no template code to read them.
pub(crate) fn materialise(e: &Export, t: &Template) -> Export {
    let mut out = e.clone();
    match t.kind {
        DocKind::Resume => {
            let mut blocks = Vec::new();
            let keys = ["EMAIL", "PHONE", "ADDRESS", "WEBSITE", "LINKEDIN"];
            let contact: Vec<&str> = keys.into_iter().flat_map(|key| meta(e, key)).collect();
            if !contact.is_empty() {
                blocks.push(paragraph(contact.join(" · "), 0..0));
            }
            for block in std::mem::take(&mut out.root.children) {
                let line = (block.kind == Kind::Heading(2)).then(|| {
                    let parts = ["ORG", "LOCATION", "DATES"].into_iter().filter_map(|key| prop(&block, key));
                    parts.collect::<Vec<_>>().join(" · ")
                });
                let src = block.src.clone();
                blocks.push(block);
                if let Some(line) = line.filter(|l| !l.is_empty()) {
                    blocks.push(paragraph(line, src));
                }
            }
            out.root.children = blocks;
        }
        DocKind::Manuscript if t.id != PLAIN_MANUSCRIPT => {
            let contact = e.author.as_deref().into_iter();
            let contact = contact.chain(["ADDRESS", "PHONE", "EMAIL"].into_iter().flat_map(|key| meta(e, key)));
            let mut top: Vec<Node> = stacked(contact).into_iter().collect();
            top.push(paragraph(format!("about {} words", about(e.words)), 0..0));
            out.root.children.splice(0..0, top);
        }
        DocKind::Letter => {
            let sender = ["ADDRESS", "PHONE", "EMAIL", "WEBSITE", "LINKEDIN"].into_iter().flat_map(|key| meta(e, key));
            let head = [
                stacked(e.author.as_deref().into_iter().chain(sender)),
                stacked(meta(e, "DATE")),
                stacked(meta(e, "TO")),
            ];
            out.root.children.splice(0..0, head.into_iter().flatten());
            out.root.children.extend(stacked(e.author.as_deref()));
            // Both are in the flow now: HTML's title block would set them again, above the sender.
            out.author = None;
            out.meta.retain(|(k, _)| k != "DATE");
        }
        _ => {}
    }
    out
}

/// A manuscript's word count: to the nearest hundred, or thousand at novel length; a very
/// short text's as it is.
fn about(words: usize) -> usize {
    let step = match words {
        0..100 => 1,
        100..40_000 => 100,
        _ => 1_000,
    };
    words.saturating_add(step / 2) / step * step
}
