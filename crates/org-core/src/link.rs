//! Org link parsing, checked against `org-element-link-parser` (Emacs 30.2 goldens).

use crate::document::Document;
use crate::outline::PropertyDrawer;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    File {
        path: String,
        search: Option<String>,
    },
    Id {
        id: String,
        search: Option<String>,
    },
    Web(String),
    Internal(String),
    Other {
        kind: String,
        rest: String,
    },
}

/// Split `path::search` at the first `::`; an empty option is no option.
fn split_search(s: &str) -> (String, Option<String>) {
    match s.split_once("::") {
        Some((p, o)) if !o.is_empty() => (p.to_string(), Some(o.to_string())),
        Some((p, _)) => (p.to_string(), None),
        None => (s.to_string(), None),
    }
}

/// `scheme:` at the start of `s`: the scheme and the rest. A drive letter (`C:/`, `C:\`) is not a scheme.
fn scheme(s: &str) -> Option<(&str, &str)> {
    let (k, rest) = s.split_once(':')?;
    let mut cs = k.chars();
    let first = cs.next()?;
    if !first.is_ascii_alphabetic()
        || !k
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    {
        return None;
    }
    Some((k, rest))
}

/// Classify a link's path (`raw`, Org's backslash escapes already undone). Percent escapes stay as
/// written. Types Emacs does not know in batch (`pdf:`, `video:`, `message:`, `denote:`, a drive
/// letter path) are `Other` or `Internal`, as org-element types them; the app decides what to open.
pub fn parse_link(raw: &str) -> LinkTarget {
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return LinkTarget::Web(raw.to_string());
    }
    if lower.starts_with("file:") {
        let (path, search) = split_search(&raw[5..]);
        return LinkTarget::File { path, search };
    }
    if lower.starts_with("id:") {
        let (id, search) = split_search(&raw[3..]);
        return LinkTarget::Id { id, search };
    }
    if raw.starts_with('*') || raw.starts_with('#') {
        return LinkTarget::Internal(raw.to_string());
    }
    if ["./", "../", "/", "~/"].iter().any(|p| raw.starts_with(p)) {
        let (path, search) = split_search(raw);
        return LinkTarget::File { path, search };
    }
    if let Some((kind, rest)) = scheme(raw) {
        if kind.len() > 1 {
            return LinkTarget::Other {
                kind: kind.to_string(),
                rest: rest.to_string(),
            };
        }
    }
    LinkTarget::Internal(raw.to_string())
}

/// Types Emacs 30.2 registers in batch (`org-link-types`, plus `id` from org-id).
const EMACS_TYPES: &[&str] = &[
    "shell",
    "news",
    "mailto",
    "ftp",
    "help",
    "elisp",
    "file+sys",
    "file+emacs",
    "id",
];

/// `(type, path, search-option)` as `org-element-link-parser` names them. A scheme Emacs does not
/// know is a `fuzzy` link whose path is the whole text; `*Heading` is fuzzy, `#id` is `custom-id`.
pub fn org_triple(t: &LinkTarget) -> (String, String, Option<String>) {
    match t {
        LinkTarget::File { path, search } => ("file".into(), path.clone(), search.clone()),
        LinkTarget::Id { id, search } => {
            let path = match search {
                Some(o) => format!("{id}::{o}"),
                None => id.clone(),
            };
            ("id".into(), path, None)
        }
        LinkTarget::Web(u) => match u.split_once(':') {
            Some((k, rest)) => (k.to_ascii_lowercase(), rest.to_string(), None),
            None => ("fuzzy".into(), u.clone(), None),
        },
        LinkTarget::Internal(s) => match s.strip_prefix('#') {
            Some(id) => ("custom-id".into(), id.to_string(), None),
            None => ("fuzzy".into(), s.clone(), None),
        },
        LinkTarget::Other { kind, rest } => {
            if EMACS_TYPES.contains(&kind.as_str()) {
                (kind.clone(), rest.clone(), None)
            } else {
                ("fuzzy".into(), format!("{kind}:{rest}"), None)
            }
        }
    }
}

/// Where a `::search` option lands: a headline (by index) or a byte offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchHit {
    Heading(usize),
    Offset(usize),
}

fn chars_eq_fold(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// Match `words` at the start of `s`, case-insensitively, with `sep_ok` chars (at least one)
/// between them; the byte length of the match.
fn match_words(s: &str, words: &[&str], sep_ok: &dyn Fn(char) -> bool) -> Option<usize> {
    let mut pos = 0;
    for (n, w) in words.iter().enumerate() {
        if n > 0 {
            let sep = s[pos..].find(|c| !sep_ok(c)).unwrap_or(s.len() - pos);
            if sep == 0 {
                return None;
            }
            pos += sep;
        }
        let mut it = s[pos..].chars();
        for wc in w.chars() {
            let c = it.next()?;
            if !chars_eq_fold(c, wc) {
                return None;
            }
            pos += c.len_utf8();
        }
    }
    Some(pos)
}

/// Org's `org-link--normalize-string` without the context part: statistics cookies become a
/// space, white space is packed and trimmed.
fn normalize_title(title: &str) -> String {
    let mut out = String::new();
    let b: Vec<char> = title.chars().collect();
    let mut i = 0;
    while i < b.len() {
        if b[i] == '[' {
            let mut j = i + 1;
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let ok = match b.get(j) {
                Some('%') => {
                    j += 1;
                    true
                }
                Some('/') => {
                    j += 1;
                    while j < b.len() && b[j].is_ascii_digit() {
                        j += 1;
                    }
                    true
                }
                _ => false,
            };
            if ok && b.get(j) == Some(&']') {
                out.push(' ');
                i = j + 1;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Find a `::search` option in `doc` as Org's `org-link-search` does with
/// `org-link-search-must-match-exact-headline` set to `t`: `#custom-id`, targets, `#+NAME:`
/// elements, then headline titles (words equal, case-insensitive, TODO keyword, priority, tags,
/// COMMENT and statistics cookies ignored); `*Title` looks at headlines only. Searches start at
/// the file's start. Plain text that is none of these is an error. `(coderef)` and `/regex/`
/// searches are not supported. `Err` is Org's echo text.
pub fn find_search(doc: &Document, search: &str) -> Result<SearchHit, String> {
    if search.trim().is_empty() {
        return Err(format!("Invalid search string \"{search}\""));
    }
    // "\n[ \t]*" becomes one space.
    let mut normalized = String::new();
    let mut it = search.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\n' {
            while matches!(it.peek(), Some(' ' | '\t')) {
                it.next();
            }
            normalized.push(' ');
        } else {
            normalized.push(c);
        }
    }
    let text = doc.text.as_str();
    let starred = normalized.starts_with('*');
    let words: Vec<&str> = (if starred { &search[1..] } else { search }).split_whitespace().collect();
    if search.starts_with('#') {
        let id = &normalized[1..];
        return find_custom_id(doc, id).ok_or_else(|| format!("No match for custom ID: {id}"));
    }
    if normalized.len() >= 2 && normalized.starts_with('(') && normalized.ends_with(')') {
        return Err("Coderef searches are not supported yet".to_string());
    }
    if normalized.len() >= 2 && normalized.starts_with('/') && normalized.ends_with('/') {
        return Err("Regex searches are not supported yet".to_string());
    }
    if !starred {
        if let Some(h) = find_target(text, &words).or_else(|| find_name(text, &words)) {
            return Ok(SearchHit::Offset(h));
        }
    }
    let want: Vec<String> = words.iter().map(|w| w.to_uppercase()).collect();
    for (i, h) in doc.outline.headlines.iter().enumerate() {
        let title = normalize_title(&text[h.title.clone()]);
        let have: Vec<String> = title.split_whitespace().map(|w| w.to_uppercase()).collect();
        if have == want {
            return Ok(SearchHit::Heading(i));
        }
    }
    Err(format!("No match for fuzzy expression: {normalized}"))
}

fn find_custom_id(doc: &Document, id: &str) -> Option<SearchHit> {
    let has = |d: &PropertyDrawer| {
        d.entries.iter().any(|p| {
            p.key.eq_ignore_ascii_case("CUSTOM_ID") && chars_fold_eq_str(p.value.trim(), id.trim_end_matches([' ', '\t']))
        })
    };
    if doc.outline.file_properties.as_ref().is_some_and(has) {
        return Some(SearchHit::Offset(if doc.outline.bom { 3 } else { 0 }));
    }
    doc.outline
        .headlines
        .iter()
        .position(|h| h.properties.as_ref().is_some_and(has))
        .map(SearchHit::Heading)
}

fn chars_fold_eq_str(a: &str, b: &str) -> bool {
    a.chars().count() == b.chars().count() && a.chars().zip(b.chars()).all(|(x, y)| chars_eq_fold(x, y))
}

/// `<<w1 w2>>` (white space between words, newlines allowed); the offset of the `<<`.
fn find_target(text: &str, words: &[&str]) -> Option<usize> {
    if words.is_empty() || words.iter().any(|w| w.contains(['<', '>'])) {
        return None;
    }
    let mut from = 0;
    while let Some(p) = text[from..].find("<<") {
        let at = from + p;
        let rest = &text[at + 2..];
        if let Some(n) = match_words(rest, words, &|c| matches!(c, ' ' | '\t' | '\n')) {
            if rest[n..].starts_with(">>") {
                return Some(at);
            }
        }
        from = at + 1;
    }
    None
}

/// A `#+NAME: w1 w2` line (any case, spaces or tabs between words) that names the element on
/// the next line; the offset of the line start.
fn find_name(text: &str, words: &[&str]) -> Option<usize> {
    if words.is_empty() {
        return None;
    }
    let mut start = 0;
    let lines: Vec<(usize, &str)> = text
        .split('\n')
        .map(|l| {
            let s = start;
            start += l.len() + 1;
            (s, l.strip_suffix('\r').unwrap_or(l))
        })
        .collect();
    for (n, (off, line)) in lines.iter().enumerate() {
        let t = line.trim_start_matches([' ', '\t']);
        if t.len() < 8 || !t.is_char_boundary(8) || !t[..8].eq_ignore_ascii_case("#+NAME: ") {
            continue;
        }
        let rest = t[8..].trim_start_matches(' ');
        let Some(k) = match_words(rest, words, &|c| matches!(c, ' ' | '\t')) else { continue };
        if !rest[k..].trim_matches([' ', '\t']).is_empty() {
            continue;
        }
        if lines.get(n + 1).is_some_and(|(_, l)| !l.trim().is_empty()) {
            return Some(*off);
        }
    }
    None
}
