//! Builds the export tree from an Org document: blocks, Org's drop rules and the scope.
//! Inline content comes from [`crate::inline`].

use crate::inline::{flat_inlines, footnote_refs, inlines, is_label_char, Context};
use crate::ir::{plain, Export, Kind, Node, Scope, Toc};
use org_core::{item_subtree_range, list_of, table_at, Bullet, Defaults, Document, Headline, Item, LinkTarget, TableRow};
use org_view::lines::{classify, BlockKind, LineInfo, LineKind};
use orgize::ParseConfig;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// How deep lists and blocks nest in the tree. Deeper content stays, as flat paragraphs, so that
/// no input makes this walk (or a renderer's) recurse without bound.
const MAX_DEPTH: usize = 32;

/// How deep one footnote's definition may open another's; past it a reference stays its text.
const MAX_NOTE_NEST: usize = 8;

/// The export tree of `doc` in `scope`. Total: an unknown subtree index gives an empty body.
/// With no `#+TITLE` the title is empty; the file stem is only handed on as `stem`.
pub fn org_to_ir(doc: &Document, scope: Scope, file_stem: &str) -> Export {
    let lines = classify(doc).lines;
    let keywords = Keywords::read(doc, &lines);
    let hs = &doc.outline.headlines;
    // The headlines walked, and the text before the first of them.
    let (first, end, lead) = match scope {
        Scope::File => (0, hs.len(), Some(0..hs.first().map_or(doc.text.len(), |h| h.line_start))),
        Scope::Subtree(i) => match hs.get(i) {
            Some(h) => {
                let to = hs.get(i + 1).map_or(doc.text.len(), |n| n.line_start);
                (i + 1, h.subtree_end_idx, Some(h.next_line..to))
            }
            None => (0, 0, None),
        },
    };
    let title = match scope {
        Scope::File => doc.settings.title.clone(),
        Scope::Subtree(i) => hs.get(i).map(|h| {
            let own = doc.property(Some(i), "EXPORT_TITLE");
            own.unwrap_or(&doc.text[h.title.clone()]).to_string()
        }),
    };
    let mut title = title.unwrap_or_default();
    // One config for the whole document: the pieces parsed apart have no `#+TODO` lines.
    let cfg = org_view::inline::config_for(doc);
    // Definitions are found in the whole file, whatever the scope or the drop rules.
    let mut ctx = Ctx {
        cfg,
        doc,
        lines: &lines,
        anchors: Anchors::default(),
        notes: definitions(doc, &lines),
        seen: RefCell::default(),
        nest: Cell::new(0),
        here: Cell::new((0, 0)),
    };
    // A subtree's title is plain text.
    if matches!(scope, Scope::Subtree(_)) {
        let nodes = flat_inlines(&ctx.cfg, &title, &ctx);
        title = nodes.iter().map(plain).collect::<String>().trim().to_string();
    }

    let tagged = |i: usize, set: &[String]| hs[i].tag_list(&doc.text).iter().any(|t| set.iter().any(|s| s == t));
    // Select tags: which headlines carry one, and which have one somewhere below.
    let selected: Vec<bool> = (0..hs.len()).map(|i| i >= first && i < end && tagged(i, &keywords.select)).collect();
    let selecting = selected.contains(&true);
    let mut leads_to_selected = selected.clone();
    for i in (first..end).rev() {
        if let Some(p) = hs[i].parent.filter(|_| leads_to_selected[i]) {
            leads_to_selected[p] = true;
        }
    }
    // The headlines in the export, each with whether its section is too. All are known before any
    // text is built, because a link may point forward.
    let mut kept: Vec<(usize, bool)> = Vec::new();
    let mut selected_until = 0;
    let mut i = first;
    while i < end {
        let h = &hs[i];
        if selected[i] {
            selected_until = selected_until.max(h.subtree_end_idx);
        }
        let inside = !selecting || i < selected_until;
        if h.commented || tagged(i, &keywords.exclude) || !(inside || leads_to_selected[i]) {
            i = h.subtree_end_idx;
            continue;
        }
        let archived = h.tag_list(&doc.text).contains(&"ARCHIVE");
        // An ancestor of a selected tree keeps its headline only.
        kept.push((i, inside && !archived));
        i = if archived { h.subtree_end_idx } else { i + 1 };
    }

    ctx.anchors = Anchors::of(doc, &kept);
    let section_of = |i: usize| hs[i].next_line..hs.get(i + 1).map_or(doc.text.len(), |n| n.line_start);
    // The text whose keyword lines speak for the export: never an excluded or COMMENT subtree.
    let preamble = 0..hs.first().map_or(doc.text.len(), |h| h.line_start);
    let own = lead.clone().filter(|r| !selecting && *r != preamble);
    let sections = kept.iter().filter(|k| k.1).map(|k| section_of(k.0));
    let heard: Vec<Range<usize>> = std::iter::once(preamble).chain(own).chain(sections).collect();
    let toc = toc_option(doc, heard.iter().flat_map(|r| lines_in(&lines, r.clone())));
    let meta = metadata(doc, heard.iter().flat_map(|r| lines_in(&lines, r.clone())));
    let template = meta.iter().rev().find(|(k, v)| k == "EXPORT_TEMPLATE" && !v.is_empty()).map(|(_, v)| v.clone());
    let named: Vec<(Range<usize>, bool)> = heard
        .iter()
        .flat_map(|r| lines_in(&lines, r.clone()))
        .filter(|l| l.kind == LineKind::Keyword)
        .filter_map(|l| Some((l.start..l.end, keyword(&doc.text[l.start..l.end])?)))
        .filter(|(_, (k, _))| k.eq_ignore_ascii_case("EXPORT_TEMPLATE"))
        .map(|(at, (_, v))| (at, !v.is_empty()))
        .collect();
    let template_line = named.iter().rev().find(|n| n.1).or(named.last()).map(|n| n.0.clone());
    let mut out = Vec::new();
    // A line's range in the source; pieces of the document carry theirs along.
    let at: Vec<Range<usize>> = lines.iter().map(|l| l.start..l.end).collect();
    let section = |range: Range<usize>, out: &mut Vec<Node>| {
        let a = lines.partition_point(|l| l.start < range.start);
        let here = lines_in(&lines, range);
        elements(&ctx, doc, here, &at[a..a + here.len()], 0, None, out);
    };
    // With a select tag in use, Org drops the text before the first heading.
    if let Some(range) = lead.filter(|_| !selecting) {
        section(range, &mut out);
    }
    // Levels are relative to the smallest one exported.
    let top = kept.iter().map(|&(i, _)| hs[i].level).min().unwrap_or(1);
    for &(i, with_section) in &kept {
        let h = &hs[i];
        let level = h.level.saturating_sub(top) + 1;
        let src = h.line_start..h.line_end;
        let mut title = ctx.inlines(&doc.text[h.title.clone()], &src);
        trim_ends(&mut title);
        let mut heading = Node { src, ..with(Kind::Heading(level), title) };
        heading.anchor = ctx.anchors.by_index.get(&i).cloned();
        heading.tags = h.tag_list(&doc.text).iter().map(|t| t.to_lowercase()).collect();
        heading.props = properties(h);
        out.push(heading);
        if with_section {
            section(section_of(i), &mut out);
        }
    }

    let mut root = node(Kind::Doc);
    root.children = out;
    // The whole of what is exported.
    root.src = match scope {
        Scope::File => lines.first().map_or(0, |l| l.start)..doc.text.len(),
        Scope::Subtree(i) => hs.get(i).map_or(0..0, |h| h.line_start..h.subtree_end),
    };
    Export {
        title,
        stem: file_stem.to_string(),
        author: keywords.author,
        language: keywords.language,
        meta,
        template,
        template_line,
        toc,
        words: words(&root),
        root,
    }
}

/// The lines that start inside `range`.
fn lines_in(lines: &[LineInfo], range: Range<usize>) -> &[LineInfo] {
    let a = lines.partition_point(|l| l.start < range.start);
    let b = lines.partition_point(|l| l.start < range.end);
    &lines[a..b.max(a)]
}

/// What the last `toc:` of the `#+OPTIONS:` lines among `lines` asks for; no other option is read.
fn toc_option<'a>(doc: &Document, lines: impl Iterator<Item = &'a LineInfo>) -> Toc {
    let mut toc = Toc::Default;
    for l in lines.filter(|l| l.kind == LineKind::Keyword) {
        let option = keyword(&doc.text[l.start..l.end]).filter(|(k, _)| k.eq_ignore_ascii_case("options"));
        for value in option.iter().flat_map(|(_, v)| v.split_whitespace()).filter_map(|w| w.strip_prefix("toc:")) {
            toc = match value {
                "t" => Toc::Depth(usize::MAX),
                "nil" => Toc::Off,
                n => n.parse().map_or(toc, Toc::Depth),
            };
        }
    }
    toc
}

/// The `#+KEY: value` lines among `lines`, but for those that act where they stand or are
/// never read.
fn metadata<'a>(doc: &Document, lines: impl Iterator<Item = &'a LineInfo>) -> Vec<(String, String)> {
    lines
        .filter(|l| l.kind == LineKind::Keyword)
        .filter_map(|l| keyword(&doc.text[l.start..l.end]))
        .map(|(k, v)| (k.to_ascii_uppercase(), v.to_string()))
        .filter(|(k, _)| {
            !matches!(k.as_str(), "INCLUDE" | "SETUPFILE" | "BIND" | "MACRO" | "OPTIONS" | "TOC" | "HTML")
                && !(k == "CAPTION" || k.starts_with("CAPTION[") || k.starts_with("ATTR_"))
        })
        .collect()
}

/// A heading's drawer: keys upper-cased, values as written.
fn properties(h: &Headline) -> Vec<(String, String)> {
    let Some(drawer) = &h.properties else { return Vec::new() };
    let has = |key: &str| drawer.entries.iter().any(|q| q.key.eq_ignore_ascii_case(key));
    // A `KEY+` line is already part of its `KEY`'s value.
    let own = drawer.entries.iter().filter(|p| !p.key.strip_suffix('+').is_some_and(has));
    own.map(|p| (p.key.to_uppercase(), p.value.clone())).collect()
}

/// Whitespace-separated runs of the tree's plain text, each block and footnote counted apart
/// (`plain` alone would join the last word of one block to the first of the next).
fn words(root: &Node) -> usize {
    fn go(n: &Node, text: &mut String, notes: &mut usize) {
        match n.kind {
            Kind::Text | Kind::InlineCode => text.push_str(&n.text),
            Kind::SoftBreak | Kind::HardBreak => text.push('\n'),
            Kind::Em | Kind::Strong | Kind::Underline | Kind::Strike | Kind::Link(_) | Kind::Image(_) => {
                n.children.iter().for_each(|c| go(c, text, notes));
            }
            Kind::Footnote => {
                let mut own = String::new();
                n.children.iter().for_each(|c| go(c, &mut own, notes));
                *notes += own.split_whitespace().count();
            }
            _ => {
                text.push('\n');
                n.children.iter().for_each(|c| go(c, text, notes));
                text.push('\n');
            }
        }
    }
    let (mut text, mut notes) = (String::new(), 0);
    go(root, &mut text, &mut notes);
    text.split_whitespace().count() + notes
}

/// What inline content is built with, the same for the document and every piece of it.
struct Ctx<'d> {
    cfg: ParseConfig,
    doc: &'d Document,
    lines: &'d [LineInfo],
    anchors: Anchors<'d>,
    notes: HashMap<&'d str, Definition>,
    /// The labels whose definition is already in the tree.
    seen: RefCell<HashSet<String>>,
    nest: Cell<usize>,
    /// The source range of the block whose inline content is being built: an anonymous
    /// footnote's paragraph, written inside it, takes it.
    here: Cell<(usize, usize)>,
}

/// Where a footnote is defined.
enum Definition {
    /// Lines of the file, the first starting `[fn:LABEL]`.
    Lines(Range<usize>),
    /// The bytes of an inline definition's text.
    Inline(Range<usize>),
}

/// One more level of footnotes while it lives.
struct Nest<'a>(&'a Cell<usize>);

impl Drop for Nest<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

impl<'d> Ctx<'d> {
    /// The inline content of `chunk`, which stands in the block at `src`.
    fn inlines(&self, chunk: &str, src: &Range<usize>) -> Vec<Node> {
        let outer = self.here.replace((src.start, src.end));
        let out = inlines(&self.cfg, chunk, self);
        self.here.set(outer);
        out
    }

    /// The paragraph of an inline definition at `src`.
    fn inline_note(&self, text: &str, src: Range<usize>) -> Vec<Node> {
        let mut nodes = self.inlines(&text.lines().map(trim).collect::<Vec<_>>().join("\n"), &src);
        trim_ends(&mut nodes);
        if nodes.is_empty() {
            Vec::new()
        } else {
            vec![Node { src, ..with(Kind::Para, nodes) }]
        }
    }

    /// The blocks of the definition on `range`.
    fn line_note(&self, range: Range<usize>) -> Vec<Node> {
        let lines = &self.lines[range];
        let first = &self.doc.text[lines[0].start..lines[0].end];
        let at: Vec<Range<usize>> = lines.iter().map(|l| l.start..l.end).collect();
        let lead = first.split_once(']').map(|(_, rest)| trim(rest)).filter(|r| !r.is_empty());
        let lead = lead.map(|text| (text, at[0].clone()));
        let mut out = Vec::new();
        elements(self, self.doc, &lines[1..], &at[1..], 1, lead, &mut out);
        out
    }
}

impl Context for Ctx<'_> {
    fn resolve(&self, target: &LinkTarget) -> Option<(&str, &str)> {
        self.anchors.resolve(target)
    }

    fn defined(&self, label: &str) -> bool {
        self.notes.contains_key(label)
    }

    /// A labelled definition is expanded once, at its first reference; later ones (a cycle among
    /// them too) have no children. So the tree stays linear in the file, however notes refer to
    /// each other, and the nesting limit keeps a long chain off the stack.
    fn footnote(&self, label: &str, own: Option<&str>) -> Option<Node> {
        let definition = self.notes.get(label);
        if definition.is_none() && own.is_none() {
            return None;
        }
        let mut note = leaf(Kind::Footnote, label);
        if self.seen.borrow().contains(label) {
            return Some(note);
        }
        if self.nest.get() >= MAX_NOTE_NEST {
            return None;
        }
        if !label.is_empty() {
            self.seen.borrow_mut().insert(label.to_string());
        }
        self.nest.set(self.nest.get() + 1);
        let _nest = Nest(&self.nest);
        note.children = match definition {
            Some(Definition::Lines(range)) => self.line_note(range.clone()),
            Some(Definition::Inline(range)) => self.inline_note(&self.doc.text[range.clone()], range.clone()),
            None => {
                let (from, to) = self.here.get();
                self.inline_note(own.unwrap_or(""), from..to)
            }
        };
        Some(note)
    }
}

/// Every labelled definition of the file by its label, the first one winning. Comments, drawers,
/// keyword lines and code hold none.
fn definitions<'d>(doc: &'d Document, lines: &[LineInfo]) -> HashMap<&'d str, Definition> {
    use BlockKind::{Center, Other, Quote, Verse};
    let holds = |l: &LineInfo| {
        matches!(l.kind, LineKind::Text | LineKind::Heading(_) | LineKind::Table | LineKind::BlockBody(Quote | Center | Verse | Other))
    };
    let mut out = HashMap::new();
    // Where the run of text that inline definitions are looked for in started.
    let mut run = None;
    for (i, l) in lines.iter().enumerate() {
        if !holds(l) {
            continue;
        }
        if l.kind != LineKind::BlockBody(Verse) {
            if let Some(label) = definition_label(&doc.text[l.start..l.end]) {
                let end = i + definition_lines(doc, &lines[i..]);
                out.entry(label).or_insert(Definition::Lines(i..end));
            }
        }
        let from = *run.get_or_insert(l.start);
        // A heading and a table row are a run each.
        let alone = |l: &LineInfo| matches!(l.kind, LineKind::Heading(_) | LineKind::Table);
        if !alone(l) && lines.get(i + 1).is_some_and(|n| holds(n) && !alone(n)) {
            continue;
        }
        run = None;
        let chunk = &doc.text[from..l.end];
        for r in footnote_refs(chunk) {
            if let Some(d) = r.definition.filter(|_| !r.label.is_empty()) {
                out.entry(&chunk[r.label]).or_insert(Definition::Inline(from + d.start..from + d.end));
            }
        }
    }
    out
}

/// Blanks off both ends of a heading's inline content (a dropped cookie leaves one behind).
pub(crate) fn trim_ends(nodes: &mut Vec<Node>) {
    if let Some(last) = nodes.last_mut().filter(|n| n.kind == Kind::Text) {
        last.text.truncate(last.text.trim_end_matches([' ', '\t']).len());
    }
    if let Some(first) = nodes.first_mut().filter(|n| n.kind == Kind::Text) {
        first.text = first.text.trim_start_matches([' ', '\t']).to_string();
    }
    nodes.retain(|n| n.kind != Kind::Text || !n.text.is_empty());
}

/// A headline in the export: its anchor and its title as written.
type Target<'d> = (String, &'d str);

/// The headlines in the export, by what a link may name them; the first one wins.
#[derive(Default)]
struct Anchors<'d> {
    /// Each exported heading's anchor by its index; no two are alike.
    by_index: HashMap<usize, String>,
    custom_ids: HashMap<String, Target<'d>>,
    ids: HashMap<String, Target<'d>>,
    titles: HashMap<String, Target<'d>>,
}

impl<'d> Anchors<'d> {
    fn of(doc: &'d Document, kept: &[(usize, bool)]) -> Anchors<'d> {
        let mut a = Anchors::default();
        let mut used = HashSet::new();
        for &(i, _) in kept {
            let title = &doc.text[doc.outline.headlines[i].title.clone()];
            let custom = doc.property(Some(i), "CUSTOM_ID").filter(|v| !v.is_empty());
            let id = doc.id(Some(i)).filter(|v| !v.is_empty());
            // A value already taken, or one a heading's own `h-<index>` could take, is not used.
            let generated = |v: &str| {
                let n = v.strip_prefix("h-").and_then(|n| n.parse::<usize>().ok());
                n.is_some_and(|n| n < doc.outline.headlines.len() && v == format!("h-{n}"))
            };
            let own = custom.or(id).filter(|v| !generated(v) && !used.contains(v));
            used.extend(own);
            let anchor = own.map_or_else(|| format!("h-{i}"), str::to_string);
            let target = (anchor.clone(), title);
            a.by_index.insert(i, anchor);
            // A link by a repeated value leads to its first heading.
            if let Some(v) = custom {
                a.custom_ids.entry(v.to_string()).or_insert_with(|| target.clone());
            }
            if let Some(v) = id {
                a.ids.entry(v.to_string()).or_insert_with(|| target.clone());
            }
            a.titles.entry(folded(title)).or_insert(target);
        }
        a
    }

    /// The anchor and title of the heading `target` names.
    fn resolve(&self, target: &LinkTarget) -> Option<(&str, &str)> {
        let found = match target {
            LinkTarget::Id { id, .. } => self.ids.get(id),
            LinkTarget::Internal(s) => match s.strip_prefix('#') {
                Some(id) => self.custom_ids.get(id),
                None => self.titles.get(&folded(s.strip_prefix('*').unwrap_or(s))),
            },
            _ => None,
        };
        found.map(|(anchor, title)| (anchor.as_str(), *title))
    }
}

/// A title as links compare it: statistics cookies gone, blanks packed, case folded.
fn folded(title: &str) -> String {
    let cookie = |w: &&str| {
        let inner = w.strip_prefix('[').and_then(|w| w.strip_suffix(']'));
        inner.is_some_and(|s| s.contains(['%', '/']) && s.bytes().all(|b| b.is_ascii_digit() || b == b'%' || b == b'/'))
    };
    title.split_whitespace().filter(|w| !cookie(w)).collect::<Vec<_>>().join(" ").to_uppercase()
}

fn node(kind: Kind) -> Node {
    Node {
        kind,
        text: String::new(),
        children: Vec::new(),
        anchor: None,
        lang: None,
        src: 0..0,
        tags: Vec::new(),
        props: Vec::new(),
    }
}

fn leaf(kind: Kind, text: impl Into<String>) -> Node {
    Node { text: text.into(), ..node(kind) }
}

fn with(kind: Kind, children: Vec<Node>) -> Node {
    Node { children, ..node(kind) }
}

/// The file keywords export reads, from the whole file whatever the scope.
struct Keywords {
    author: Option<String>,
    language: Option<String>,
    exclude: Vec<String>,
    select: Vec<String>,
}

impl Keywords {
    fn read(doc: &Document, lines: &[LineInfo]) -> Keywords {
        let mut author: Vec<&str> = Vec::new();
        let mut language = None;
        let (mut exclude, mut select) = (None::<Vec<String>>, None::<Vec<String>>);
        for l in lines.iter().filter(|l| l.kind == LineKind::Keyword) {
            let Some((key, value)) = keyword(&doc.text[l.start..l.end]) else { continue };
            let words = || value.split_whitespace().map(str::to_string);
            match key.to_ascii_uppercase().as_str() {
                "AUTHOR" if !value.is_empty() => author.push(value),
                "LANGUAGE" if !value.is_empty() => {
                    language = Some(if is_language(value) { value } else { "en" }.to_string());
                }
                "EXCLUDE_TAGS" => exclude.get_or_insert_default().extend(words()),
                "SELECT_TAGS" => select.get_or_insert_default().extend(words()),
                _ => {}
            }
        }
        Keywords {
            author: (!author.is_empty()).then(|| author.join(" ")),
            language,
            exclude: exclude.unwrap_or_else(|| vec!["noexport".to_string()]),
            select: select.unwrap_or_else(|| vec!["export".to_string()]),
        }
    }
}

/// `(KEY, value)` of a `#+KEY: value` line.
fn keyword(line: &str) -> Option<(&str, &str)> {
    let rest = trim(line).strip_prefix("#+")?;
    let mut colon = rest.find(':')?;
    // `CAPTION[short]: long`: the short caption may hold colons of its own.
    let bracket = rest[..colon].find('[').filter(|&at| rest[..at].eq_ignore_ascii_case("caption"));
    if let Some(close) = bracket.and_then(|at| rest[at..].find("]:").map(|n| at + n)) {
        colon = close + 1;
    }
    Some((&rest[..colon], trim(&rest[colon + 1..])))
}

/// `^[A-Za-z]{2,8}(-[A-Za-z0-9]{1,8})*$`
pub(crate) fn is_language(s: &str) -> bool {
    let mut parts = s.split('-');
    let primary = parts.next().unwrap_or("");
    (2..=8).contains(&primary.len())
        && primary.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|p| (1..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn trim(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

/// The affiliated keywords waiting for the element they stand on.
#[derive(Default)]
struct Affiliated {
    caption: Vec<String>,
    /// From the first caption line to the last.
    caption_src: Range<usize>,
    /// The `:width` of a `#+ATTR_*` line.
    width: Option<String>,
}

impl Affiliated {
    /// Takes in the keyword line `KEY: value` (`key` upper-cased).
    fn read(&mut self, key: &str, value: &str, src: &Range<usize>) {
        if key == "CAPTION" || key.starts_with("CAPTION[") {
            if self.caption.is_empty() {
                self.caption_src.start = src.start;
            }
            self.caption_src.end = src.end;
            self.caption.push(value.to_string());
        } else if key.starts_with("ATTR_") {
            let mut words = value.split_whitespace().skip_while(|w| *w != ":width").skip(1);
            if let Some(width) = words.next().filter(|w| !w.starts_with(':')) {
                self.width = Some(width.to_string());
            }
        }
    }

    /// `element`, in a `Figure` with its `Caption` when it has one.
    fn captioned(self, ctx: &Ctx, element: Node) -> Node {
        if self.caption.is_empty() {
            return element;
        }
        let nodes = ctx.inlines(&self.caption.join("\n"), &self.caption_src);
        let src = self.caption_src.start..element.src.end;
        let caption = Node { src: self.caption_src, ..with(Kind::Caption, nodes) };
        Node { src, ..with(Kind::Figure, vec![element, caption]) }
    }
}

/// The image of a paragraph that holds nothing else.
fn lone_image(nodes: &mut [Node]) -> Option<&mut Node> {
    let blank = |n: &Node| n.kind == Kind::SoftBreak || (n.kind == Kind::Text && trim(&n.text).is_empty());
    let mut rest = nodes.iter_mut().filter(|n| !blank(n));
    let first = rest.next().filter(|n| matches!(n.kind, Kind::Image(_)))?;
    rest.next().is_none().then_some(first)
}

/// A paragraph being gathered: its lines, trimmed, the keywords above it and its source range.
#[derive(Default)]
struct Para<'a>(Vec<&'a str>, Affiliated, Range<usize>);

impl<'a> Para<'a> {
    fn push(&mut self, text: &'a str, src: &Range<usize>) {
        if self.0.is_empty() {
            self.2.start = src.start;
        }
        self.2.end = src.end;
        self.0.push(text);
    }

    fn flush(&mut self, ctx: &Ctx, out: &mut Vec<Node>) {
        let mut affiliated = std::mem::take(&mut self.1);
        if !self.0.is_empty() {
            // One chunk, so that emphasis may span lines.
            let src = self.2.clone();
            let mut nodes = ctx.inlines(&self.0.join("\n"), &src);
            // A paragraph of statistics cookies only is nothing.
            if !nodes.iter().all(|n| n.kind == Kind::SoftBreak || (n.kind == Kind::Text && trim(&n.text).is_empty())) {
                // Only an image takes a caption or a width from a paragraph.
                if let Some(image) = lone_image(&mut nodes) {
                    image.props.extend(affiliated.width.take().map(|w| ("width".to_string(), w)));
                    out.push(affiliated.captioned(ctx, Node { src, ..with(Kind::Para, nodes) }));
                } else {
                    out.push(Node { src, ..with(Kind::Para, nodes) });
                }
            }
            self.0.clear();
        }
    }
}

/// The lines' contents (line endings dropped), joined with `\n`.
fn joined(doc: &Document, lines: &[LineInfo]) -> String {
    lines.iter().map(|l| &doc.text[l.start..l.end]).collect::<Vec<_>>().join("\n")
}

/// A piece of a document (a block body, a list, a table) as a document of its own, so that
/// org-core's scans cost the piece's size and see inside blocks.
fn piece(text: String) -> (Document, Vec<LineInfo>) {
    let doc = Document::parse(text, &Defaults::default());
    let lines = classify(&doc).lines;
    (doc, lines)
}

/// From the start of the first of these source lines to the end of the last.
fn span(at: &[Range<usize>]) -> Range<usize> {
    at.first().map_or(0, |r| r.start)..at.last().map_or(0, |r| r.end)
}

/// The elements of `lines` (no headlines among them), appended to `out`. `at` holds each line's
/// range in the source. `lead` starts the first paragraph (the text after a list bullet).
fn elements<'a>(
    ctx: &Ctx,
    doc: &'a Document,
    lines: &[LineInfo],
    at: &[Range<usize>],
    depth: usize,
    lead: Option<(&'a str, Range<usize>)>,
    out: &mut Vec<Node>,
) {
    let nest = depth < MAX_DEPTH;
    let mut para = Para::default();
    if let Some((text, src)) = lead {
        para.push(text, &src);
    }
    let mut affiliated = Affiliated::default();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let t = trim(&doc.text[line.start..line.end]);
        // The lines from `i` on that share `kind`.
        let run = |kind: LineKind| lines[i..].iter().take_while(|l| l.kind == kind).count();
        let mut used = 1;
        match line.kind {
            LineKind::Blank
            | LineKind::Heading(_)
            | LineKind::Planning(_)
            | LineKind::PropertiesBegin(_)
            | LineKind::Property
            | LineKind::DrawerBegin
            | LineKind::DrawerEnd
            | LineKind::DrawerBody
            | LineKind::Comment
            | LineKind::BlockBody(BlockKind::Comment) => para.flush(ctx, out),
            LineKind::Keyword => {
                para.flush(ctx, out);
                if let Some((key, value)) = keyword(t) {
                    match key.to_ascii_uppercase().as_str() {
                        "HTML" => {
                            let raw = leaf(Kind::Raw("html".to_string()), format!("{value}\n"));
                            out.push(Node { src: at[i].clone(), ..raw });
                        }
                        "TOC" => out.extend(toc_here(value).map(|n| Node { src: at[i].clone(), ..n })),
                        key => affiliated.read(key, value, &at[i]),
                    }
                }
            }
            LineKind::FixedWidth => {
                para.flush(ctx, out);
                used = run(LineKind::FixedWidth);
                let text = lines[i..i + used].iter().map(|l| {
                    let rest = trim_start(&doc.text[l.start..l.end]).strip_prefix(':').unwrap_or("");
                    format!("{}\n", rest.strip_prefix(' ').unwrap_or(rest))
                });
                out.push(Node { src: span(&at[i..i + used]), ..leaf(Kind::Example, text.collect::<String>()) });
            }
            LineKind::BlockBegin(kind) if nest => {
                para.flush(ctx, out);
                let close = lines[i + 1..].iter().position(|l| matches!(l.kind, LineKind::BlockEnd(_)));
                let close = close.map_or(lines.len(), |n| i + 1 + n);
                used = close + 1 - i;
                let whole = span(&at[i..lines.len().min(i + used)]);
                block(ctx, doc, kind, t, (&lines[i + 1..close], &at[i + 1..close]), whole, depth, out);
            }
            // Past the depth limit a block's delimiters go and its body is ordinary text.
            LineKind::BlockBegin(_) | LineKind::BlockEnd(_) => para.flush(ctx, out),
            LineKind::Table => {
                para.flush(ctx, out);
                used = run(LineKind::Table);
                let mut made = Vec::new();
                table(ctx, joined(doc, &lines[i..i + used]), &at[i..i + used], &mut made);
                // `table` may fall back to a paragraph, which takes no caption.
                out.extend(made.into_iter().map(|n| match n.kind {
                    Kind::Table => std::mem::take(&mut affiliated).captioned(ctx, n),
                    _ => n,
                }));
            }
            // A footnote definition leaves the flow; it is read at its reference.
            LineKind::Text if definition_label(&doc.text[line.start..line.end]).is_some() => {
                para.flush(ctx, out);
                used = definition_lines(doc, &lines[i..]);
            }
            LineKind::Text | LineKind::BlockBody(_) => {
                if t.starts_with("CLOCK:") {
                    para.flush(ctx, out);
                } else if (t.len() >= 5 && t.bytes().all(|b| b == b'-'))
                    // Before the list test: an indented `* * *` looks like an item.
                    || (is_scene_break(t) && para.0.is_empty() && lines.get(i + 1).is_none_or(|n| n.kind != LineKind::Text))
                {
                    para.flush(ctx, out);
                    out.push(Node { src: at[i].clone(), ..node(Kind::Rule) });
                } else if let Some(n) = (nest && line.kind == LineKind::Text)
                    .then(|| list(ctx, doc, &lines[i..], &at[i..], depth))
                    .flatten()
                {
                    para.flush(ctx, out);
                    out.push(n.0);
                    used = n.1;
                } else if !t.is_empty() {
                    if para.0.is_empty() {
                        para.1 = std::mem::take(&mut affiliated);
                    }
                    para.push(t, &at[i]);
                } else {
                    para.flush(ctx, out);
                }
            }
        }
        // Keywords belong to the element right below them.
        if line.kind != LineKind::Keyword {
            affiliated = Affiliated::default();
        }
        i += used.max(1);
    }
    para.flush(ctx, out);
}

/// The node of `#+TOC: headlines N`; any other form of the keyword is dropped.
fn toc_here(value: &str) -> Option<Node> {
    let mut words = value.split_whitespace();
    words.next().filter(|w| w.eq_ignore_ascii_case("headlines"))?;
    let depth = words.next()?.parse().ok()?;
    words.next().is_none().then(|| node(Kind::TocHere(depth)))
}

/// A paragraph of this and nothing else is a scene break.
fn is_scene_break(text: &str) -> bool {
    matches!(text, "* * *" | "***" | "⁂")
}

/// The label of a line starting `[fn:LABEL]` at column 0.
fn definition_label(line: &str) -> Option<&str> {
    let line = line.strip_prefix('\u{FEFF}').unwrap_or(line);
    let rest = line.strip_prefix("[fn:")?;
    let after = rest.trim_start_matches(is_label_char);
    (after.len() < rest.len() && after.starts_with(']')).then(|| &rest[..rest.len() - after.len()])
}

/// The lines of the definition starting at `lines[0]`: up to the next definition, a heading, two
/// blank lines or, inside a block, its end.
fn definition_lines(doc: &Document, lines: &[LineInfo]) -> usize {
    let first = lines[0].kind;
    let in_block = matches!(first, LineKind::BlockBody(_));
    let mut blanks = 0;
    for (i, l) in lines.iter().enumerate().skip(1) {
        let next = l.kind == first && definition_label(&doc.text[l.start..l.end]).is_some();
        if next || matches!(l.kind, LineKind::Heading(_)) || (in_block && matches!(l.kind, LineKind::BlockEnd(_))) {
            return i;
        }
        blanks = if l.kind == LineKind::Blank { blanks + 1 } else { 0 };
        if blanks == 2 {
            return i + 1;
        }
    }
    lines.len()
}

fn trim_start(s: &str) -> &str {
    s.trim_start_matches([' ', '\t'])
}

/// A closed block: its begin line (trimmed), its body lines with their source ranges, and the
/// source range of the whole.
fn block(
    ctx: &Ctx,
    doc: &Document,
    kind: BlockKind,
    begin: &str,
    (body, at): (&[LineInfo], &[Range<usize>]),
    src: Range<usize>,
    depth: usize,
    out: &mut Vec<Node>,
) {
    let arg = begin.split_whitespace().nth(1);
    let raw = || body.iter().map(|l| &doc.text[l.start..l.end]).collect::<Vec<_>>();
    // Quote, center and special blocks hold elements.
    let inner = || {
        let (sub, lines) = piece(joined(doc, body));
        let mut children = Vec::new();
        elements(ctx, &sub, &lines, &at[..lines.len()], depth + 1, None, &mut children);
        children
    };
    let placed = |n: Node| Node { src: src.clone(), ..n };
    match kind {
        BlockKind::Src => {
            let lang = arg.filter(|a| !a.starts_with(['-', ':'])).map(str::to_string);
            out.push(placed(Node { lang, ..leaf(Kind::CodeBlock, code(&raw())) }));
        }
        BlockKind::Example => out.push(placed(leaf(Kind::Example, code(&raw())))),
        BlockKind::Export => {
            let backend = arg.unwrap_or("").to_ascii_lowercase();
            let text: String = raw().iter().map(|l| format!("{l}\n")).collect();
            out.push(placed(leaf(Kind::Raw(backend), text)));
        }
        BlockKind::Verse => {
            let lines = raw();
            let cut = common_indent(&lines);
            let text = lines.iter().map(|l| &l[cut.min(l.len())..]).collect::<Vec<_>>().join("\n");
            out.push(placed(with(Kind::Verse, ctx.inlines(&text, &src))));
        }
        BlockKind::Quote => out.push(placed(with(Kind::Quote, inner()))),
        BlockKind::Center => out.push(placed(with(Kind::Center, inner()))),
        BlockKind::Comment => {}
        // A special block has no node: its contents stand where it stood.
        BlockKind::Other => out.extend(inner()),
    }
}

/// Bytes of blank indentation every non-blank line starts with.
fn common_indent(lines: &[&str]) -> usize {
    let indents = lines.iter().filter(|l| !trim(l).is_empty()).map(|l| l.len() - trim_start(l).len());
    indents.min().unwrap_or(0)
}

/// A src or example body as Org exports it: common indentation and one escaping comma removed.
fn code(lines: &[&str]) -> String {
    let cut = common_indent(lines);
    let mut out = String::new();
    for line in lines {
        // A shorter line is blank.
        let line = line.get(cut..).unwrap_or("");
        let rest = trim_start(line);
        let after = rest.trim_start_matches(',');
        if rest.len() > after.len() && (after.starts_with('*') || after.starts_with("#+")) {
            out.push_str(&line[..line.len() - rest.len()]);
            out.push_str(&rest[1..]);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// The column of a line that looks like a list item (org-core decides what the list holds).
fn bullet_column(line: &str) -> Option<usize> {
    let rest = trim_start(line);
    let column = indent_columns(line);
    let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let after = match rest.as_bytes().first()? {
        b'-' | b'+' => &rest[1..],
        b'*' if column > 0 => &rest[1..],
        _ if (1..=9).contains(&digits) => rest[digits..].strip_prefix(['.', ')'])?,
        _ => return None,
    };
    (after.is_empty() || after.starts_with([' ', '\t'])).then_some(column)
}

/// Leading blanks in columns; a tab advances to the next multiple of 8.
fn indent_columns(line: &str) -> usize {
    line.bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .fold(0, |n, b| if b == b'\t' { (n / 8 + 1) * 8 } else { n + 1 })
}

/// The list starting at `lines[0]`, and the number of lines it takes.
fn list(ctx: &Ctx, doc: &Document, lines: &[LineInfo], at: &[Range<usize>], depth: usize) -> Option<(Node, usize)> {
    let text_of = |l: &LineInfo| &doc.text[l.start..l.end];
    let column = bullet_column(text_of(lines.first()?))?;
    // The furthest the list can reach, found without looking past it.
    let mut reach = 1;
    let mut blanks = 0;
    for l in &lines[1..] {
        match l.kind {
            LineKind::Blank => blanks += 1,
            LineKind::BlockBody(_)
            | LineKind::BlockEnd(_)
            | LineKind::DrawerBody
            | LineKind::DrawerEnd
            | LineKind::Property => blanks = 0,
            _ => {
                let at = indent_columns(text_of(l));
                if !(at > column || (at == column && bullet_column(text_of(l)).is_some())) {
                    break;
                }
                blanks = 0;
            }
        }
        if blanks >= 2 {
            break;
        }
        reach += 1;
    }
    let (sub, sub_lines) = piece(joined(doc, &lines[..reach]));
    let items = list_of(&sub, 0)?;
    let end = items.last()?.range.end;
    let used = sub_lines.partition_point(|l| l.start < end);

    let ordered = matches!(items[0].bullet, Bullet::Dot(_) | Bullet::Paren(_));
    let descriptive = !ordered && items[0].tag.is_some();
    let kind = if ordered {
        Kind::Ordered
    } else if descriptive {
        Kind::Descriptive
    } else {
        Kind::Bullet
    };
    let children = (0..items.len())
        .filter(|&i| items[i].parent.is_none())
        .map(|i| item(ctx, &sub, (&sub_lines, &at[..sub_lines.len()]), &items, i, descriptive, depth))
        .collect();
    let src = span(&at[..filled(&sub_lines[..used])]);
    Some((Node { src, ..with(kind, children) }, used))
}

/// How many of `lines` there are up to the last that is not blank.
fn filled(lines: &[LineInfo]) -> usize {
    lines.iter().rposition(|l| l.kind != LineKind::Blank).map_or(0, |n| n + 1)
}

/// Item `i` of a list in `doc`: its term, then its contents, sublists included.
fn item(
    ctx: &Ctx,
    doc: &Document,
    (lines, at): (&[LineInfo], &[Range<usize>]),
    items: &[Item],
    i: usize,
    descriptive: bool,
    depth: usize,
) -> Node {
    let it = &items[i];
    let range = item_subtree_range(items, i);
    let a = lines.partition_point(|l| l.start < range.start);
    let b = lines.partition_point(|l| l.start < range.end);
    let head = lines[a];
    let src = span(&at[a..a + filled(&lines[a..b])]);
    // The first line without its bullet and counter.
    let line = trim_start(&doc.text[head.start..head.end]);
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let mut rest = trim_start(line.get(digits + 1..).unwrap_or(""));
    if it.counter.is_some() {
        rest = rest.split_once(']').map_or(rest, |(_, after)| trim_start(after));
    }
    let mut children = Vec::new();
    if let Some(tag) = it.tag.clone().filter(|_| descriptive) {
        let term = ctx.inlines(&doc.text[tag.clone()], &at[a]);
        children.push(Node { src: at[a].clone(), ..with(Kind::Term, term) });
        // A checkbox stands before the term; the description follows ` ::`. The box is the
        // item's first paragraph, so that no renderer can lose it.
        let rest_at = head.end - rest.len();
        let check = trim(doc.text.get(rest_at..tag.start).unwrap_or(""));
        if !check.is_empty() {
            let check = with(Kind::Para, vec![leaf(Kind::Text, check)]);
            children.insert(0, Node { src: at[a].clone(), ..check });
        }
        let after = trim_start(&doc.text[tag.end..head.end]);
        rest = trim_start(after.strip_prefix("::").unwrap_or(after));
    }
    let more = joined(doc, &lines[a + 1..b]);
    // A block may open on the bullet line; anything else there is paragraph text.
    let opens_block = rest.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("#+begin_"));
    if opens_block {
        let (sub, sub_lines) = piece(format!("  {rest}\n{more}"));
        elements(ctx, &sub, &sub_lines, &at[a..a + sub_lines.len()], depth + 1, None, &mut children);
    } else {
        let (sub, sub_lines) = piece(more);
        let lead = (!rest.is_empty()).then(|| (rest, at[a].clone()));
        elements(ctx, &sub, &sub_lines, &at[a + 1..a + 1 + sub_lines.len()], depth + 1, lead, &mut children);
    }
    Node { src, ..with(Kind::Item, children) }
}

/// A row of `<l>`, `<10>` column cookies and empty cells only: it sets widths and is not exported.
fn is_cookie_row(doc: &Document, row: &TableRow) -> bool {
    let TableRow::Cells(cells) = row else { return false };
    let cookie = |s: &str| {
        let inner = s.strip_prefix('<').and_then(|s| s.strip_suffix('>')).unwrap_or("");
        let width = inner.strip_prefix(['l', 'r', 'c']).unwrap_or(inner);
        !inner.is_empty() && width.bytes().all(|b| b.is_ascii_digit())
    };
    let mut full = cells.iter().map(|c| trim(&doc.text[c.clone()])).filter(|s| !s.is_empty()).peekable();
    full.peek().is_some() && full.all(cookie)
}

/// The table made of `text`'s lines; header rows are those above a rule.
fn table(ctx: &Ctx, text: String, at: &[Range<usize>], out: &mut Vec<Node>) {
    let (doc, lines) = piece(text);
    let Some(t) = table_at(&doc, 0) else {
        let all = lines.iter().map(|l| trim(&doc.text[l.start..l.end])).collect::<Vec<_>>();
        let src = span(at);
        let nodes = ctx.inlines(&all.join("\n"), &src);
        out.push(Node { src, ..with(Kind::Para, nodes) });
        return;
    };
    // Cookie rows go first, so that one never decides the header.
    // Each row keeps its line's index.
    let numbered: Vec<(usize, &TableRow)> =
        t.rows.iter().enumerate().filter(|(_, r)| !is_cookie_row(&doc, r)).collect();
    let table_rows: Vec<&TableRow> = numbered.iter().map(|&(_, r)| r).collect();
    // The first rule with rows on both sides ends the header.
    let is_rule = |r: &&TableRow| **r == TableRow::Rule;
    let first_row = table_rows.iter().position(|r| !is_rule(r));
    let header_end = first_row.and_then(|a| {
        let rule = a + table_rows[a..].iter().position(is_rule)?;
        table_rows[rule..].iter().any(|r| !is_rule(r)).then_some(rule)
    });
    let mut rows = Vec::new();
    for (i, row) in table_rows.iter().enumerate() {
        let TableRow::Cells(cells) = row else { continue };
        let src = at.get(numbered[i].0).cloned().unwrap_or_default();
        let cells = cells.iter().map(|c| {
            let nodes = ctx.inlines(trim(&doc.text[c.clone()]), &src);
            Node { src: src.clone(), ..with(Kind::Cell, nodes) }
        });
        let header = header_end.is_some_and(|end| i < end);
        let cells = cells.collect();
        rows.push(Node { src, ..with(Kind::Row { header }, cells) });
    }
    if !rows.is_empty() {
        out.push(Node { src: span(at), ..with(Kind::Table, rows) });
    }
}
