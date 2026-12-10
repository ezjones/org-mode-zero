//! Link hover previews, the pure part (#263): which card a link asks for, and the card's text. Nothing here
//! touches the disk (the caller injects `exists` and reads the file) or runs anything.
use crate::links::{id_in, is_foreign_unc, line_start, link_home, percent_decode, resolve, tidy};
use org_core::{parse_link, Defaults, Document, LinkTarget, SearchHit};
use org_index::Index;
use org_view::LineKind;
use std::path::{Path, PathBuf};

const MAX_LINES: usize = 6;
const MAX_CHARS: usize = 120;

/// What `plan` reads; none of it is the disk.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    /// The open documents, in `follow`'s order, by their tab paths.
    pub open: &'a [(PathBuf, &'a Document)],
    pub index: Option<&'a Index>,
    pub root: &'a Path,
    /// The OS home; a WSL root's own home wins (`link_home`).
    pub home: &'a Path,
    /// Never called on a foreign UNC path.
    pub exists: &'a dyn Fn(&Path) -> bool,
}

/// Where in the target document the card points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Find {
    /// A plain file link: the file itself.
    Top,
    /// 1-based.
    Line(usize),
    /// `org_core::find_search`.
    Search(String),
    Id { id: String, search: Option<String> },
}

/// The document a card needs: an open buffer, or a file to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    Live { path: PathBuf, search: Find },
    Disk { path: PathBuf, search: Find },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Show {
    Show(Need),
    /// What was looked for.
    NotFound(String),
    NoCard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    pub title: String,
    pub todo: Option<String>,
    pub tags: Vec<String>,
    pub lines: Vec<String>,
}

/// The card wanted for the link `target` written in the file `from`.
pub fn plan(target: &str, from: &Path, src: &Sources) -> Show {
    match parse_link(target) {
        LinkTarget::File { path, search } => plan_file(&path, search, from, src),
        LinkTarget::Id { id, search } => plan_id(id, search, src),
        LinkTarget::Internal(_) | LinkTarget::Web(_) | LinkTarget::Other { .. } => Show::NoCard,
    }
}

/// The open document for `path`, with its tab path.
fn open_doc<'a>(src: &Sources<'a>, path: &Path) -> Option<&'a (PathBuf, &'a Document)> {
    let want = tidy(path);
    src.open.iter().find(|(p, _)| tidy(p) == want)
}

/// A live target is checked here: its text is at hand.
fn live(path: &Path, doc: &Document, search: Find) -> Show {
    match locate(doc, &search) {
        // The tab's own path, so the caller finds the document by equality.
        Ok(_) => Show::Show(Need::Live { path: path.to_path_buf(), search }),
        Err(m) => Show::NotFound(m),
    }
}

fn need(src: &Sources, path: PathBuf, search: Find) -> Show {
    match open_doc(src, &path) {
        Some((p, doc)) => live(p, doc, search),
        None => Show::Show(Need::Disk { path, search }),
    }
}

fn plan_file(path: &str, search: Option<String>, from: &Path, src: &Sources) -> Show {
    let home = link_home(&src.root.to_string_lossy()).map(PathBuf::from).unwrap_or_else(|| src.home.to_path_buf());
    let base = from.parent().unwrap_or(Path::new(""));
    // As written too: off Windows, `resolve` folds `//host/share` into a local-looking path.
    // Three leading slashes (`file:///home/..`) are a local path.
    let sep = |c: &u8| matches!(c, b'/' | b'\\');
    let three = |w: &str| w.len() >= 3 && w.as_bytes()[..3].iter().all(sep);
    let foreign = |written: &str, full: &Path| (!three(written) && is_foreign_unc(Path::new(written))) || is_foreign_unc(full);
    let mut full = resolve(path, base, &home);
    if foreign(path, &full) {
        return Show::NoCard;
    }
    let present = |p: &Path| open_doc(src, p).is_some() || (src.exists)(p);
    let mut found = present(&full);
    if !found {
        if let Some(d) = percent_decode(path) {
            let alt = resolve(&d, base, &home);
            if foreign(&d, &alt) {
                return Show::NoCard;
            }
            if present(&alt) {
                (full, found) = (alt, true);
            }
        }
    }
    if !full.extension().is_some_and(|e| e.eq_ignore_ascii_case("org")) {
        return Show::NoCard;
    }
    if !found {
        return Show::NotFound(format!("{} does not exist", full.display()));
    }
    let find = match search {
        None => Find::Top,
        Some(s) => match s.parse::<usize>() {
            Ok(n) if s.bytes().all(|b| b.is_ascii_digit()) => Find::Line(n),
            _ => Find::Search(s),
        },
    };
    need(src, full, find)
}

/// `follow_id`'s order: the open documents first, then the index (a duplicate id takes the first).
fn plan_id(id: String, search: Option<String>, src: &Sources) -> Show {
    if let Some((path, doc)) = src.open.iter().find(|(_, d)| id_in(d, &id).is_some()) {
        return live(path, doc, Find::Id { id, search });
    }
    let missing = format!("ID \"{id}\"");
    let Some(loc) = src.index.and_then(|ix| ix.resolve_id(&id)) else { return Show::NotFound(missing) };
    let full = src.root.join(&loc.rel_path);
    if is_foreign_unc(&full) {
        return Show::NoCard;
    }
    if open_doc(src, &full).is_none() && !(src.exists)(&full) {
        return Show::NotFound(format!("{missing}: {} does not exist", full.display()));
    }
    need(src, full, Find::Id { id, search })
}

/// The heading `find` names in `doc` (`None`: the file itself); `Err` says what was not found.
pub fn locate(doc: &Document, find: &Find) -> Result<Option<usize>, String> {
    let search = |s: &str| match org_core::find_search(doc, s)? {
        SearchHit::Heading(i) => Ok(Some(i)),
        SearchHit::Offset(o) => Ok(org_core::heading_index_at(&doc.outline, o)),
    };
    match find {
        Find::Top => Ok(None),
        Find::Line(n) => Ok(org_core::heading_index_at(&doc.outline, line_start(&doc.text, *n))),
        Find::Search(s) => search(s),
        Find::Id { id, search: s } => {
            let heading = id_in(doc, id).ok_or_else(|| format!("ID \"{id}\""))?;
            match s {
                Some(s) => search(s),
                None => Ok(heading),
            }
        }
    }
}

/// `locate`, then `card`: what a caller does with the document a `Need` names.
pub fn preview(doc: &Document, path: &Path, find: &Find) -> Result<Preview, String> {
    Ok(card(doc, locate(doc, find)?, path))
}

/// The card of headline `heading` of `doc`, or of the file at `path` (`None`).
pub fn card(doc: &Document, heading: Option<usize>, path: &Path) -> Preview {
    let text = doc.text.as_str();
    match heading.and_then(|i| Some((i, doc.outline.headlines.get(i)?))) {
        Some((i, h)) => {
            // The entry's own text: up to the next headline, so no children.
            let end = doc.outline.headlines.get(i + 1).map_or(text.len(), |n| n.line_start);
            Preview {
                title: text[h.title.clone()].trim().to_string(),
                todo: h.keyword.clone().map(|r| text[r].to_string()),
                tags: h.tag_list(text).into_iter().map(String::from).collect(),
                lines: body_lines(&text[h.line_start..end]),
            }
        }
        None => Preview {
            title: doc.settings.title.clone().unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
            todo: None,
            tags: doc.settings.filetags.clone(),
            lines: body_lines(&text[..doc.outline.preamble_end]),
        },
    }
}

/// The first lines of one section's body. Only that section is parsed and classified, not the whole file.
fn body_lines(section: &str) -> Vec<String> {
    use LineKind::*;
    let doc = Document::parse(section.to_string(), &Defaults::default());
    let preamble = doc.outline.headlines.is_empty();
    let mut out: Vec<String> = org_view::classify(&doc)
        .lines
        .iter()
        .filter(|l| !matches!(l.kind, Heading(_) | Planning(_) | PropertiesBegin(_) | Property | DrawerBegin | DrawerBody | DrawerEnd))
        .filter(|l| !(preamble && l.kind == Keyword))
        .map(|l| doc.text[l.start..l.end].replace('\r', "").chars().take(MAX_CHARS).collect::<String>())
        .skip_while(|l| l.trim().is_empty())
        .take(MAX_LINES)
        .collect();
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out
}
