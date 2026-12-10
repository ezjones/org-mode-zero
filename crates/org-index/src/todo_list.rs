//! The global TODO list, Org's tag/property match and the agenda filter (plan 7, task 5). Pure over an `AgendaSource`.
use crate::source::SourceHeading;
use crate::{AgendaDay, AgendaSource, FileSet, RowKey};
use std::collections::HashMap;
use org_core::Date;
use std::path::PathBuf;

/// What a match string tests on one heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Test {
    /// A tag, inherited ones included (parents and `#+FILETAGS:`).
    Tag(String),
    /// `TODO="NEXT"`: the heading's keyword is exactly this (an empty string tests for no keyword).
    Keyword(String),
    /// `PRIORITY="A"`: the heading's priority cookie letter.
    Priority(char),
}

/// One term of a match: a test, optionally negated (`-work`, `TODO<>"NEXT"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub negated: bool,
    pub test: Test,
}

/// A parsed match string: any of the alternatives (`|`), each the AND (`&`, `+`, `-`) of its terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagMatch {
    pub any: Vec<Vec<Term>>,
}

/// The "When" facet of the TODOs view; dates are the heading's scheduled and deadline dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum When {
    #[default]
    Any,
    /// A scheduled or deadline date before today.
    Overdue,
    /// A scheduled or deadline date of today.
    Today,
    /// A date from today to the coming Sunday (weeks start on Monday).
    ThisWeek,
    /// Neither scheduled nor deadline.
    NoDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub tags: Option<TagMatch>,
    /// State chips: the heading's keyword is one of these (empty: any, DONE hidden unless `include_done`).
    pub keywords: Vec<String>,
    pub priority: Option<(char, char)>,
    /// Priority chips: a cookie letter, `None` for no cookie (empty: any).
    pub priorities: Vec<Option<char>>,
    /// Case-insensitive title words, plus Org match terms: a word like `+work` or `-someday` is a tag test.
    pub text: String,
    pub only_todo: bool,
    pub include_done: bool,
    pub when: When,
    /// The day `when` is measured from.
    pub today: Date,
    /// Files (rel paths, or folders); empty: all.
    pub files: Vec<PathBuf>,
    /// Tags that must all be on the heading (inherited ones count).
    pub all_tags: Vec<String>,
}

impl Default for Filter {
    fn default() -> Self {
        Filter {
            tags: None,
            keywords: Vec::new(),
            priority: None,
            priorities: Vec::new(),
            text: String::new(),
            only_todo: false,
            include_done: false,
            when: When::Any,
            today: Date { year: 1970, month: 1, day: 1 },
            files: Vec::new(),
            all_tags: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoRow {
    pub key: RowKey,
    pub rel: PathBuf,
    pub offset: usize,
    pub olpath: Vec<String>,
    pub category: String,
    pub keyword: String,
    pub priority: Option<char>,
    pub title: String,
    pub tags: Vec<String>,
    pub scheduled: Option<Date>,
    pub deadline: Option<Date>,
}

fn tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '%')
}

fn parse_alt(alt: &str) -> Result<Vec<Term>, String> {
    let cs: Vec<char> = alt.chars().collect();
    if cs.is_empty() {
        return Err("empty alternative in match (nothing before or after '|')".into());
    }
    let mut i = 0;
    let mut terms = Vec::new();
    while i < cs.len() {
        let mut negated = false;
        let mut sign = None;
        if matches!(cs[i], '+' | '-' | '&') {
            sign = Some(cs[i]);
            negated = cs[i] == '-';
            i += 1;
        }
        let start = i;
        while i < cs.len() && (tag_char(cs[i])) {
            i += 1;
        }
        let name: String = cs[start..i].iter().collect();
        if name.is_empty() {
            return Err(match sign {
                Some(c) if i >= cs.len() => format!("'{c}' needs a tag or property test after it"),
                _ if i < cs.len() => format!("unexpected '{}' in match", cs[i]),
                _ => "empty match".into(),
            });
        }
        let op = if cs[i..].starts_with(&['<', '>']) {
            Some(true)
        } else if cs.get(i) == Some(&'=') {
            Some(false)
        } else {
            None
        };
        let test = match op {
            None => Test::Tag(name),
            Some(ne) => {
                i += if ne { 2 } else { 1 };
                if name != "TODO" && name != "PRIORITY" {
                    return Err(format!("property test on {name} is not supported (only TODO and PRIORITY)"));
                }
                if cs.get(i) != Some(&'"') {
                    return Err(format!("{name}{} needs a quoted value, like {name}=\"A\"", if ne { "<>" } else { "=" }));
                }
                i += 1;
                let vs = i;
                while i < cs.len() && cs[i] != '"' {
                    i += 1;
                }
                if i >= cs.len() {
                    return Err(format!("unterminated quote in the {name} test"));
                }
                let val: String = cs[vs..i].iter().collect();
                i += 1;
                if ne {
                    negated = !negated;
                }
                if name == "TODO" {
                    Test::Keyword(val)
                } else {
                    let mut it = val.chars();
                    match (it.next(), it.next()) {
                        (Some(c), None) => Test::Priority(c),
                        _ => return Err("PRIORITY needs a single letter, like PRIORITY=\"A\"".into()),
                    }
                }
            }
        };
        terms.push(Term { negated, test });
        if i < cs.len() && !matches!(cs[i], '+' | '-' | '&') {
            return Err(format!("unexpected '{}' in match", cs[i]));
        }
    }
    Ok(terms)
}

/// Parse a match string: `+work-home`, `work|home`, `work&urgent`, `TODO="NEXT"`, `PRIORITY="A"`, `TODO<>"DONE"`.
/// Unlike Emacs, an empty string, a lone sign and a test without a value are errors.
pub fn parse_match(s: &str) -> Result<TagMatch, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("empty match: type a tag, like work, or TODO=\"NEXT\"".into());
    }
    let mut alts = Vec::new();
    let (mut cur, mut quoted) = (String::new(), false);
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            '|' if !quoted => alts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    alts.push(cur);
    Ok(TagMatch { any: alts.iter().map(|a| parse_alt(a.trim())).collect::<Result<_, _>>()? })
}

fn pri(p: Option<char>) -> char {
    p.unwrap_or('B')
}

fn term_holds(t: &Term, keyword: Option<&str>, priority: Option<char>, tags: &[String]) -> bool {
    let v = match &t.test {
        Test::Tag(g) => tags.iter().any(|x| x == g),
        Test::Keyword(k) => keyword.unwrap_or("") == k,
        Test::Priority(c) => pri(priority) == *c,
    };
    v != t.negated
}

fn matches_tags(m: &TagMatch, keyword: Option<&str>, priority: Option<char>, tags: &[String]) -> bool {
    m.any.iter().any(|alt| alt.iter().all(|t| term_holds(t, keyword, priority, tags)))
}

/// The `+tag -tag` words of a search box as a match, and the remaining words as plain text.
fn split_text(text: &str) -> (Option<TagMatch>, String) {
    let (mut terms, mut words) = (String::new(), Vec::new());
    for w in text.split_whitespace() {
        let mut cs = w.chars();
        let tag_term = matches!(cs.next(), Some('+' | '-')) && w.chars().count() > 1 && cs.all(tag_char);
        if tag_term {
            terms.push_str(w);
        } else {
            words.push(w);
        }
    }
    (if terms.is_empty() { None } else { parse_match(&terms).ok() }, words.join(" "))
}

fn when_holds(w: When, today: Date, s: Option<Date>, d: Option<Date>) -> bool {
    let dates = [s, d];
    let mut it = dates.iter().flatten();
    let end = today.add_days(6 - i64::from(today.weekday()));
    match w {
        When::Any => true,
        When::NoDate => s.is_none() && d.is_none(),
        When::Overdue => it.any(|x| *x < today),
        When::Today => it.any(|x| *x == today),
        When::ThisWeek => it.any(|x| *x >= today && *x <= end),
    }
}

fn passes(f: &Filter, keyword: Option<&str>, done: bool, priority: Option<char>, title: &str, tags: &[String]) -> bool {
    if f.only_todo && keyword.is_none() {
        return false;
    }
    if !f.keywords.is_empty() {
        if !keyword.is_some_and(|k| f.keywords.iter().any(|w| w == k)) {
            return false;
        }
    } else if done && !f.include_done {
        return false;
    }
    if let Some((a, b)) = f.priority {
        let (lo, hi) = (a.min(b), a.max(b));
        if !(lo..=hi).contains(&pri(priority)) {
            return false;
        }
    }
    if !f.priorities.is_empty() && !f.priorities.contains(&priority) {
        return false;
    }
    if !f.all_tags.iter().all(|t| tags.contains(t)) {
        return false;
    }
    if !f.text.is_empty() {
        let (m, words) = split_text(&f.text);
        if !words.is_empty() && !title.to_lowercase().contains(&words.to_lowercase()) {
            return false;
        }
        if m.is_some_and(|m| !matches_tags(&m, keyword, priority, tags)) {
            return false;
        }
    }
    f.tags.as_ref().is_none_or(|m| matches_tags(m, keyword, priority, tags))
}

fn in_set(set: &FileSet, rel: &std::path::Path) -> bool {
    (set.include.is_empty() || set.include.iter().any(|p| rel.starts_with(p))) && !set.exclude.iter().any(|p| rel.starts_with(p))
}

fn date_of(d: (i32, u8, u8)) -> Date {
    Date { year: d.0, month: d.1, day: d.2 }
}

fn collect(src: &AgendaSource, files: &FileSet, keep: impl Fn(&SourceHeading) -> bool) -> Vec<TodoRow> {
    let mut out = Vec::new();
    for (rel, file) in src.files.iter() {
        if !in_set(files, rel) {
            continue;
        }
        let mut seen: HashMap<&[String], usize> = HashMap::new();
        for h in file.headings.iter() {
            let c = seen.entry(&h.olpath).or_insert(0);
            let nth = *c;
            *c += 1;
            if !keep(h) {
                continue;
            }
            out.push(TodoRow {
                // a list row has no date: the key's date is a fixed placeholder and its kind 255
                key: RowKey { rel: rel.clone(), olpath: h.olpath.to_vec(), nth, date: Date { year: 0, month: 1, day: 1 }, kind: 255 },
                rel: rel.clone(),
                offset: h.offset,
                olpath: h.olpath.to_vec(),
                category: file.category.clone(),
                keyword: h.keyword.clone().unwrap_or_default(),
                priority: h.priority,
                title: h.title.clone(),
                tags: h.tags.clone(),
                scheduled: h.scheduled.as_ref().map(|s| date_of(s.date)),
                deadline: h.deadline.as_ref().map(|s| date_of(s.date)),
            });
        }
    }
    out
}

/// The global TODO list: priority-down (no cookie counts as B), then category, then file order.
pub fn todo_list(src: &AgendaSource, files: &FileSet, f: &Filter) -> Vec<TodoRow> {
    let mut rows = collect(src, files, |h| {
        passes(f, h.keyword.as_deref(), h.done, h.priority, &h.title, &h.tags)
            && when_holds(f.when, f.today, h.scheduled.as_ref().map(|s| date_of(s.date)), h.deadline.as_ref().map(|s| date_of(s.date)))
    });
    if !f.files.is_empty() {
        rows.retain(|r| f.files.iter().any(|p| r.rel.starts_with(p)));
    }
    rows.sort_by(|a, b| pri(a.priority).cmp(&pri(b.priority)).then_with(|| a.category.cmp(&b.category)));
    rows
}

/// `org-tags-view`: any heading that matches, done and keyword-less included, in file order.
pub fn match_list(src: &AgendaSource, files: &FileSet, m: &TagMatch) -> Vec<TodoRow> {
    collect(src, files, |h| matches_tags(m, h.keyword.as_deref(), h.priority, &h.tags))
}

/// Drop the rows that fail `f`; every day stays, empty or not.
pub fn filter_agenda(days: &[AgendaDay], f: &Filter) -> Vec<AgendaDay> {
    days.iter()
        .map(|d| AgendaDay {
            date: d.date,
            grid: d.grid.clone(),
            rows: d.rows.iter().filter(|r| passes(f, r.keyword.as_deref(), r.done, r.priority, &r.title, &r.tags)).cloned().collect(),
        })
        .collect()
}

/// How the TODOs view groups its rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupBy {
    Priority,
    File,
    State,
    Tag,
    #[default]
    None,
}

/// Group rows, keeping each group's rows in their given order. Groups are sorted by name (priorities A, B, C, none;
/// `None` is one group "All"). A row with several tags is in each tag's group; an untagged row is in "untagged".
pub fn group_rows(rows: &[TodoRow], by: GroupBy) -> Vec<(String, Vec<TodoRow>)> {
    let mut m: std::collections::BTreeMap<String, Vec<TodoRow>> = std::collections::BTreeMap::new();
    for r in rows {
        let keys: Vec<String> = match by {
            GroupBy::None => vec!["All".into()],
            GroupBy::Priority => vec![r.priority.map_or("none".into(), |c| c.to_string())],
            GroupBy::File => vec![r.rel.display().to_string()],
            GroupBy::State => vec![if r.keyword.is_empty() { "none".into() } else { r.keyword.clone() }],
            GroupBy::Tag if r.tags.is_empty() => vec!["untagged".into()],
            GroupBy::Tag => r.tags.clone(),
        };
        for k in keys {
            m.entry(k).or_default().push(r.clone());
        }
    }
    let mut out: Vec<_> = m.into_iter().collect();
    if by == GroupBy::Priority {
        out.sort_by_key(|(k, _)| (k == "none", k.clone()));
    }
    out
}

/// The built-in saved views of the TODOs view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SavedViewKind {
    Everything,
    /// Keyword NEXT.
    NextUp,
    /// Keyword WAITING.
    Waiting,
    /// Keyword TODO with neither a scheduled nor a deadline date.
    Unscheduled,
    /// Tag `someday` or keyword SOMEDAY.
    Someday,
}

impl SavedViewKind {
    pub const ALL: [SavedViewKind; 5] = [Self::Everything, Self::NextUp, Self::Waiting, Self::Unscheduled, Self::Someday];

    pub fn label(self) -> &'static str {
        match self {
            Self::Everything => "Everything",
            Self::NextUp => "Next up",
            Self::Waiting => "Waiting",
            Self::Unscheduled => "Unscheduled",
            Self::Someday => "Someday",
        }
    }

    pub fn matches(self, r: &TodoRow) -> bool {
        match self {
            Self::Everything => true,
            Self::NextUp => r.keyword == "NEXT",
            Self::Waiting => r.keyword == "WAITING",
            Self::Unscheduled => r.keyword == "TODO" && r.scheduled.is_none() && r.deadline.is_none(),
            Self::Someday => r.keyword == "SOMEDAY" || r.tags.iter().any(|t| t == "someday"),
        }
    }
}

/// How many of `rows` a saved view holds.
pub fn saved_view_count(rows: &[TodoRow], k: SavedViewKind) -> usize {
    rows.iter().filter(|r| k.matches(r)).count()
}

/// Counts for the filter column's chips, over the rows given (priority key `"none"` for no cookie).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FacetCounts {
    pub states: std::collections::BTreeMap<String, usize>,
    pub priorities: std::collections::BTreeMap<String, usize>,
    pub files: std::collections::BTreeMap<String, usize>,
    pub tags: std::collections::BTreeMap<String, usize>,
    pub saved_views: Vec<(SavedViewKind, usize)>,
}

pub fn facet_counts(rows: &[TodoRow]) -> FacetCounts {
    let mut c = FacetCounts::default();
    for r in rows {
        if !r.keyword.is_empty() {
            *c.states.entry(r.keyword.clone()).or_default() += 1;
        }
        *c.priorities.entry(r.priority.map_or("none".into(), |p| p.to_string())).or_default() += 1;
        *c.files.entry(r.rel.display().to_string()).or_default() += 1;
        for t in &r.tags {
            *c.tags.entry(t.clone()).or_default() += 1;
        }
    }
    c.saved_views = SavedViewKind::ALL.iter().map(|k| (*k, saved_view_count(rows, *k))).collect();
    c
}
