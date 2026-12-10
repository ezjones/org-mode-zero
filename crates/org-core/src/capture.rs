//! Capture templates: prompts and expansion. Nothing is evaluated: `%(sexp)`, `%[file]` and
//! `%^t`-style date prompts are reported in `Expanded.unsupported` and stay in the text as typed.

use crate::ops::refile::prepare;
use crate::ops::stamp::Stamp;
use crate::scan::{bom_len, parse_outline};
use crate::Document;

/// Everything `expand` needs besides the template. `new_id` is made by the caller (for `${id}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ctx {
    pub now: Stamp,
    pub initial: String,
    pub annotation: String,
    pub clipboard: String,
    pub file_name: String,
    pub file_path: String,
    pub user: String,
    pub answers: Vec<String>,
    pub new_id: String,
}

/// LF-only text; `caret` is the byte offset of `%?` in `text`, else `text.len()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expanded {
    pub text: String,
    pub caret: usize,
    pub prompts: Vec<Prompt>,
    pub unsupported: Vec<String>,
}

/// A question asked before the panel opens. `choices` holds every `|` entry after the label
/// when there are two or more (the first is the default); `tags` is `%^g` / `%^G`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub label: String,
    pub default: String,
    pub choices: Vec<String>,
    pub tags: bool,
}

enum Tok {
    Lit(String),
    Caret,
    Prompt(Prompt),
    Back(usize),
    Var(u8),
    Fmt(String),
    Unsupported(String),
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// Index just past the `close` that matches an already-opened `open` (nesting counted), if any.
fn matching(s: &str, from: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 1usize;
    for (i, &b) in s.as_bytes().iter().enumerate().skip(from) {
        if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
    }
    None
}

fn tokenize(t: &str) -> Vec<Tok> {
    let mut toks = Vec::new();
    let mut lit = String::new();
    let mut i = 0;
    while i < t.len() {
        let Some(rel) = t[i..].find('%') else {
            lit.push_str(&t[i..]);
            break;
        };
        lit.push_str(&t[i..i + rel]);
        let at = i + rel;
        let rest = &t[at + 1..];
        let b = rest.as_bytes().first().copied();
        // `Some((token, bytes consumed after the %))`
        let tok: Option<(Tok, usize)> = match b {
            Some(b'?') => Some((Tok::Caret, 1)),
            Some(b'%') => Some((Tok::Lit("%".into()), 1)),
            Some(c @ (b'i' | b'a' | b'U' | b'u' | b'T' | b't' | b'c' | b'x' | b'f' | b'F' | b'n')) => {
                Some((Tok::Var(c), 1))
            }
            Some(b'<') => rest[1..].find('>').map(|e| (Tok::Fmt(rest[1..1 + e].to_string()), e + 2)),
            Some(b'(') => matching(rest, 1, b'(', b')').map(|e| (Tok::Unsupported(t[at..at + 1 + e].to_string()), e)),
            Some(b'[') => rest[1..].find(']').map(|e| (Tok::Unsupported(t[at..at + e + 3].to_string()), e + 2)),
            Some(b'\\') => match rest.as_bytes().get(1) {
                Some(d @ b'1'..=b'9') => Some((Tok::Back((d - b'0') as usize), 2)),
                _ => None,
            },
            Some(b'^') => match rest.as_bytes().get(1) {
                Some(b'g' | b'G') => {
                    Some((Tok::Prompt(Prompt { label: "Tags".into(), default: String::new(), choices: vec![], tags: true }), 2))
                }
                Some(b't' | b'T' | b'u' | b'U' | b'C' | b'L') => {
                    Some((Tok::Unsupported(t[at..at + 3].to_string()), 2))
                }
                Some(b'{') => rest[2..].find('}').map(|e| {
                    let mut parts = rest[2..2 + e].split('|');
                    let label = parts.next().unwrap_or("").to_string();
                    let entries: Vec<String> = parts.map(str::to_string).collect();
                    let default = entries.first().cloned().unwrap_or_default();
                    let choices = if entries.len() >= 2 { entries } else { vec![] };
                    (Tok::Prompt(Prompt { label, default, choices, tags: false }), e + 3)
                }),
                _ => None,
            },
            _ => None,
        };
        match tok {
            Some((tk, used)) => {
                if let Tok::Lit(s) = &tk {
                    lit.push_str(s);
                } else {
                    if !lit.is_empty() {
                        toks.push(Tok::Lit(std::mem::take(&mut lit)));
                    }
                    toks.push(tk);
                }
                i = at + 1 + used;
            }
            None => {
                lit.push('%');
                i = at + 1;
            }
        }
    }
    if !lit.is_empty() {
        toks.push(Tok::Lit(lit));
    }
    toks
}

/// The questions to ask, in template order.
pub fn prompts_of(template: &str) -> Vec<Prompt> {
    tokenize(&lf(template))
        .into_iter()
        .filter_map(|t| if let Tok::Prompt(p) = t { Some(p) } else { None })
        .collect()
}

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
    "November", "December",
];

fn day_of_year(s: &Stamp) -> u32 {
    let leap = (s.year % 4 == 0 && s.year % 100 != 0) || s.year % 400 == 0;
    let len = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let m = (s.month as usize).clamp(1, 12);
    len[..m - 1].iter().sum::<u32>() + s.day as u32
}

/// A strftime subset with English names; unknown specifiers stay literal. Seconds are `00`.
fn strftime(fmt: &str, s: &Stamp) -> String {
    let day = DAYS[s.weekday as usize % 7];
    let month = MONTHS[(s.month as usize).clamp(1, 12) - 1];
    let mut out = String::new();
    let mut it = fmt.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('Y') => out.push_str(&format!("{:04}", s.year)),
            Some('y') => out.push_str(&format!("{:02}", s.year.rem_euclid(100))),
            Some('m') => out.push_str(&format!("{:02}", s.month)),
            Some('d') => out.push_str(&format!("{:02}", s.day)),
            Some('e') => out.push_str(&format!("{:2}", s.day)),
            Some('H') => out.push_str(&format!("{:02}", s.hour)),
            Some('M') => out.push_str(&format!("{:02}", s.minute)),
            Some('S') => out.push_str("00"),
            Some('a') => out.push_str(&day[..3]),
            Some('A') => out.push_str(day),
            Some('b') => out.push_str(&month[..3]),
            Some('B') => out.push_str(month),
            Some('j') => out.push_str(&format!("{:03}", day_of_year(s))),
            Some('F') => out.push_str(&format!("{:04}-{:02}-{:02}", s.year, s.month, s.day)),
            Some('T') => out.push_str(&format!("{:02}:{:02}:00", s.hour, s.minute)),
            Some('R') => out.push_str(&format!("{:02}:{:02}", s.hour, s.minute)),
            Some('%') => out.push('%'),
            Some(o) => {
                out.push('%');
                out.push(o);
            }
            None => out.push('%'),
        }
    }
    out
}

fn stamp_text(s: &Stamp, time: bool, active: bool) -> String {
    let body = strftime(if time { "%Y-%m-%d %a %H:%M" } else { "%Y-%m-%d %a" }, s);
    if active { format!("<{body}>") } else { format!("[{body}]") }
}

/// Expand a template once, with every answer in `ctx.answers` (one per prompt, in order; a
/// missing answer is the prompt's default). Values are inserted as is, never expanded again.
pub fn expand(template: &str, ctx: &Ctx) -> Expanded {
    let toks = tokenize(&lf(template));
    let prompts: Vec<Prompt> =
        toks.iter().filter_map(|t| if let Tok::Prompt(p) = t { Some(p.clone()) } else { None }).collect();
    let answer = |i: usize| -> String {
        lf(&ctx.answers.get(i).cloned().unwrap_or_else(|| prompts[i].default.clone()))
    };
    // answers of the `%^{}` prompts only, for `%\N`
    let plain: Vec<usize> = (0..prompts.len()).filter(|&i| !prompts[i].tags).collect();
    let mut text = String::new();
    let mut caret = None;
    let mut unsupported = Vec::new();
    let mut n = 0;
    for t in &toks {
        match t {
            Tok::Lit(s) => text.push_str(s),
            Tok::Caret => {
                caret.get_or_insert(text.len());
            }
            Tok::Prompt(p) => {
                let a = answer(n);
                n += 1;
                if p.tags {
                    let tags: Vec<&str> = a.split(':').filter(|x| !x.trim().is_empty()).collect();
                    if !tags.is_empty() {
                        text.push_str(&format!(":{}:", tags.join(":")));
                    }
                } else {
                    text.push_str(&a);
                }
            }
            Tok::Back(k) => match plain.get(k - 1) {
                Some(&i) => text.push_str(&answer(i)),
                None => text.push_str(&format!("%\\{k}")),
            },
            Tok::Var(c) => match c {
                b'i' => text.push_str(&lf(&ctx.initial)),
                b'a' => text.push_str(&lf(&ctx.annotation)),
                b'c' | b'x' => text.push_str(&lf(&ctx.clipboard)),
                b'f' => text.push_str(&lf(&ctx.file_name)),
                b'F' => text.push_str(&lf(&ctx.file_path)),
                b'n' => text.push_str(&lf(&ctx.user)),
                b'U' => text.push_str(&stamp_text(&ctx.now, true, false)),
                b'u' => text.push_str(&stamp_text(&ctx.now, false, false)),
                b'T' => text.push_str(&stamp_text(&ctx.now, true, true)),
                _ => text.push_str(&stamp_text(&ctx.now, false, true)),
            },
            Tok::Fmt(f) => text.push_str(&strftime(f, &ctx.now)),
            Tok::Unsupported(s) => {
                text.push_str(s);
                unsupported.push(s.clone());
            }
        }
    }
    let caret = caret.unwrap_or(text.len());
    Expanded { text, caret, prompts, unsupported }
}

/// The head text of a `file+head` target, or its file name pattern: `%<fmt>` and the date
/// placeholders use `ctx.now`, then `${id}` becomes `ctx.new_id`. Nothing is evaluated.
pub fn expand_head(head: &str, ctx: &Ctx) -> String {
    let e = expand(head, &Ctx { answers: vec![], ..ctx.clone() });
    e.text.replace("${id}", &ctx.new_id)
}

// ---- Task 7b: placement (stubs until implemented) ----

/// Where a capture goes. `Head` is org-roam's `file+head`: a file-name pattern and the head text of a new file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File,
    Headline(String),
    Olp(Vec<String>),
    Datetree,
    /// The heading at this index of the document's outline (a refile destination the caller already resolved).
    HeadingAt(usize),
    Head { file_pattern: String, head: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Entry,
    Item,
    CheckItem,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub target: Target,
    pub kind: EntryKind,
    pub prepend: bool,
    pub empty_lines_before: usize,
    pub empty_lines_after: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    NoSuchHeading(String),
    NotUnderHeading,
    FolderMissing(String),
    Unsupported(String),
}

fn blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// Blank (whitespace-only) lines starting at `at`.
fn blanks_after(text: &str, at: usize) -> usize {
    let (mut pos, mut n) = (at, 0);
    while pos < text.len() {
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i + 1);
        if !blank(&text[pos..end]) {
            break;
        }
        n += 1;
        pos = end;
    }
    n
}

/// The start of the line before `end` (a line start or the end of the text), if it lies past `floor`.
fn prev_line(text: &str, end: usize, floor: usize) -> Option<usize> {
    if end <= floor {
        return None;
    }
    let body = text[..end].strip_suffix('\n').unwrap_or(&text[..end]);
    Some(body.rfind('\n').map_or(0, |i| i + 1).max(floor))
}

/// `at` moved up over the blank lines just before it.
fn trim_back(text: &str, at: usize, floor: usize) -> usize {
    let mut end = at;
    while let Some(ls) = prev_line(text, end, floor) {
        if !blank(&text[ls..end]) {
            break;
        }
        end = ls;
    }
    end
}

fn next_line_start(text: &str, pos: usize) -> usize {
    if pos > 0 && text.as_bytes().get(pos - 1) == Some(&b'\n') {
        pos
    } else {
        text[pos..].find('\n').map_or(text.len(), |i| pos + i + 1)
    }
}

fn is_item(line: &str) -> bool {
    let t = line.trim_start_matches([' ', '\t']);
    let indent = line.len() - t.len();
    let t = t.trim_end_matches(['\r', '\n']);
    if t == "-" || t == "+" {
        return true;
    }
    if t.starts_with("- ") || t.starts_with("+ ") || (indent > 0 && t.starts_with("* ")) {
        return true;
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
}

/// The first list in `text[from..to]`: its first line start and the end of its last non-blank line.
fn first_list(text: &str, from: usize, to: usize) -> Option<(usize, usize)> {
    let mut pos = from;
    let mut list: Option<(usize, usize, usize)> = None; // start, indent, last end
    let mut blank_run = 0;
    while pos < to {
        let end = text[pos..].find('\n').map_or(text.len(), |i| pos + i + 1).min(to);
        let line = &text[pos..end];
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        match &mut list {
            None => {
                if is_item(line) {
                    list = Some((pos, indent, end));
                }
            }
            Some((_, i0, last)) => {
                if blank(line) {
                    blank_run += 1;
                    if blank_run >= 2 {
                        break;
                    }
                } else if indent > *i0 || (indent == *i0 && is_item(line)) {
                    blank_run = 0;
                    *last = end;
                } else {
                    break;
                }
            }
        }
        pos = end;
    }
    list.map(|(s, _, e)| (s, e))
}

/// The `YYYY[-MM[-DD]]` token a datetree heading starts with, if its title is one.
fn dt_token(title: &str, len: usize) -> Option<&str> {
    let t = title.trim();
    let tok = t.get(..len)?;
    let ok = tok.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    (ok && t[len..].chars().next().is_none_or(char::is_whitespace)).then_some(tok)
}

/// Where the entry goes: an existing heading, the file itself, or after headings this insert creates.
enum Tgt {
    File,
    Heading(usize),
    Created { at: usize, headings: Vec<String>, level: usize },
}

fn title_of<'a>(doc: &'a Document, i: usize) -> &'a str {
    let mut t = doc.text[doc.outline.headlines[i].title.clone()].trim();
    // Org ignores statistics cookies (`[n/m]`, `[n%]`) around the title when matching.
    loop {
        let before = t;
        if t.ends_with(']') {
            if let Some(o) = t.rfind('[') {
                if is_cookie(&t[o..]) {
                    t = t[..o].trim_end();
                }
            }
        }
        if t.starts_with('[') {
            if let Some(c) = t.find(']') {
                if is_cookie(&t[..=c]) {
                    t = t[c + 1..].trim_start();
                }
            }
        }
        if t == before {
            return t;
        }
    }
}

fn is_cookie(s: &str) -> bool {
    let Some(inner) = s.strip_prefix('[').and_then(|r| r.strip_suffix(']')) else { return false };
    let digits = |x: &str| x.bytes().all(|b| b.is_ascii_digit());
    match inner.strip_suffix('%') {
        Some(n) => digits(n),
        None => matches!(inner.split_once('/'), Some((a, b)) if digits(a) && digits(b)),
    }
}

fn children(doc: &Document, parent: Option<usize>) -> Vec<usize> {
    let hs = &doc.outline.headlines;
    match parent {
        Some(p) => {
            let mut v = vec![];
            let mut c = hs[p].first_child;
            while let Some(i) = c {
                v.push(i);
                c = hs[i].next_sibling;
            }
            v
        }
        None => (0..hs.len()).filter(|&i| hs[i].level == 1).collect(),
    }
}

fn datetree(doc: &Document, today: crate::Date) -> Tgt {
    let hs = &doc.outline.headlines;
    let floor = bom_len(&doc.text);
    let months = MONTHS[(today.month as usize).clamp(1, 12) - 1];
    let toks = [
        (4usize, format!("{:04}", today.year), format!("{:04}", today.year)),
        (7, format!("{:04}-{:02}", today.year, today.month), format!("{:04}-{:02} {months}", today.year, today.month)),
        (
            10,
            format!("{:04}-{:02}-{:02}", today.year, today.month, today.day),
            format!("{:04}-{:02}-{:02} {}", today.year, today.month, today.day, DAYS[today.weekday() as usize % 7]),
        ),
    ];
    let mut parent: Option<usize> = None;
    for (depth, (len, tok, _)) in toks.iter().enumerate() {
        let kids = children(doc, parent);
        let mut found = None;
        let mut later = None;
        for &c in &kids {
            if let Some(t) = dt_token(title_of(doc, c), *len) {
                if t == tok {
                    found = Some(c);
                    break;
                }
                if t > tok.as_str() && later.is_none() {
                    later = Some(c);
                }
            }
        }
        if let Some(c) = found {
            parent = Some(c);
            continue;
        }
        let at = match (later, parent) {
            (Some(l), _) => trim_back(&doc.text, hs[l].line_start, floor),
            (None, Some(p)) => trim_back(&doc.text, hs[p].subtree_end, floor),
            (None, None) => trim_back(&doc.text, doc.text.len(), floor),
        };
        let base = parent.map_or(0, |p| hs[p].level);
        let headings = toks[depth..]
            .iter()
            .enumerate()
            .map(|(k, (_, _, n))| format!("{} {n}\n", "*".repeat(base + k + 1)))
            .collect();
        return Tgt::Created { at, headings, level: base + 4 - depth };
    }
    Tgt::Heading(parent.expect("day found"))
}

fn find_heading(doc: &Document, parent: Option<usize>, name: &str, any_level: bool) -> Option<usize> {
    if any_level {
        (0..doc.outline.headlines.len()).find(|&i| title_of(doc, i).eq_ignore_ascii_case(name))
    } else {
        children(doc, parent).into_iter().find(|&i| title_of(doc, i).eq_ignore_ascii_case(name))
    }
}

/// Splices that only insert `text` (LF-only, converted to the document's newline) at `place`.
pub fn capture_place(
    doc: &crate::Document,
    place: &Place,
    text: &str,
    today: crate::Date,
) -> Result<crate::OpResult, CaptureError> {
    let t = &doc.text;
    let hs = &doc.outline.headlines;
    let floor = bom_len(t);
    let tgt = match &place.target {
        Target::File | Target::Head { .. } => Tgt::File,
        Target::Headline(name) => match find_heading(doc, None, name.trim(), true) {
            Some(i) => Tgt::Heading(i),
            None => Tgt::Created { at: t.len(), headings: vec![format!("* {}\n", name.trim())], level: 2 },
        },
        Target::Olp(path) => {
            let mut parent = None;
            for name in path {
                match find_heading(doc, parent, name.trim(), false) {
                    Some(i) => parent = Some(i),
                    None => return Err(CaptureError::NoSuchHeading(name.clone())),
                }
            }
            parent.map_or(Tgt::File, Tgt::Heading)
        }
        Target::Datetree => datetree(doc, today),
        Target::HeadingAt(i) if *i < hs.len() => Tgt::Heading(*i),
        Target::HeadingAt(_) => return Err(CaptureError::NotUnderHeading),
    };

    // The insert point, the level an entry takes, and the headings created before it.
    let (mut at, level, created): (usize, usize, Vec<String>) = match &tgt {
        Tgt::Created { at, headings, level } => (*at, *level, headings.clone()),
        Tgt::File => (t.len(), 1, vec![]),
        Tgt::Heading(i) => (hs[*i].subtree_end, hs[*i].level + 1, vec![]),
    };
    let lf_text = lf(text);
    let mut body = lf_text.clone();
    if place.kind == EntryKind::Entry {
        let first = parse_outline(&lf_text, &doc.settings).headlines.first().map(|h| h.level);
        if let Some(l0) = first {
            body = prepare(doc, &lf_text, l0, level, false);
        }
    }
    if !body.ends_with('\n') {
        body.push('\n');
    }

    match (&tgt, place.kind) {
        (Tgt::File, _) if place.prepend => {
            at = hs.first().map_or(t.len(), |h| h.line_start).max(floor);
        }
        (Tgt::Heading(i), kind) => {
            let h = &hs[*i];
            let body_end = h.first_child.map_or(h.subtree_end, |c| hs[c].line_start);
            let mut meta = h.next_line.min(t.len());
            for r in [h.planning.as_ref(), h.properties.as_ref().map(|p| &p.range)].into_iter().flatten() {
                meta = meta.max(next_line_start(t, r.end));
            }
            let meta = meta.min(body_end);
            match kind {
                EntryKind::Entry => {
                    if place.prepend {
                        at = body_end;
                    }
                }
                EntryKind::Item | EntryKind::CheckItem => {
                    at = match first_list(t, meta, body_end) {
                        Some((s, _)) if place.prepend => s,
                        Some((_, e)) => e,
                        None if place.prepend => meta,
                        None => body_end,
                    };
                }
                EntryKind::Plain => at = if place.prepend { meta } else { body_end },
            }
        }
        _ => {}
    }

    let nl = doc.newline();
    let mut ins = String::new();
    if at == t.len() && !t.is_empty() && !t.ends_with('\n') {
        ins.push('\n');
    }
    // Org adds a blank line when a datetree year goes in at the very top of the file.
    if matches!(place.target, Target::Datetree) && !created.is_empty() && at == floor {
        ins.push('\n');
    }
    let pad = matches!(place.kind, EntryKind::Entry | EntryKind::Plain);
    let (mut before, mut after) = (0, 0);
    if pad {
        let mut have_before = 0;
        if created.is_empty() && place.empty_lines_before > 0 {
            // Go back over the blank lines, then forward over as many as are wanted before the entry.
            let orig = at;
            at = trim_back(t, orig, floor);
            while have_before < place.empty_lines_before && at < orig && blanks_after(t, at) > 0 {
                at = t[at..].find('\n').map_or(t.len(), |i| at + i + 1);
                have_before += 1;
            }
        }
        before = place.empty_lines_before.saturating_sub(have_before);
        after = place.empty_lines_after.saturating_sub(blanks_after(t, at));
    }
    for h in &created {
        ins.push_str(h);
    }
    ins.push_str(&"\n".repeat(before));
    let entry_off = ins.len();
    ins.push_str(&body);
    ins.push_str(&"\n".repeat(after));
    let (ins, entry_off) = if nl == "\r\n" {
        (ins.replace('\n', "\r\n"), ins[..entry_off].replace('\n', "\r\n").len())
    } else {
        (ins, entry_off)
    };
    Ok(crate::OpResult { splices: vec![crate::Splice { from: at, to: at, insert: ins }], caret: at + entry_off })
}

/// Head text plus the expanded entry, for `Target::Head` on a missing file.
pub fn new_file_text(head: &str, expanded_entry: &str, newline: &str) -> String {
    let conv = |s: &str| lf(s).replace('\n', newline);
    let mut out = conv(head);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(newline);
    }
    out.push_str(&conv(expanded_entry));
    if !out.ends_with('\n') {
        out.push_str(newline);
    }
    out
}
