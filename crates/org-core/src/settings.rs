//! In-file settings (`#+TODO:`, `#+STARTUP:`, ...).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogWhat {
    None,
    Time,
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeqKind {
    Sequence,
    Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoKeyword {
    pub name: String,
    pub key: Option<char>,
    pub enter: LogWhat,
    pub exit: LogWhat,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoSeq {
    pub active: Vec<String>,
    pub done: Vec<String>,
    pub kind: SeqKind,
    /// Active then done.
    pub keywords: Vec<TodoKeyword>,
}

impl TodoSeq {
    pub fn new(active: &[&str], done: &[&str]) -> TodoSeq {
        let kw = |n: &&str| TodoKeyword { name: n.to_string(), key: None, enter: LogWhat::None, exit: LogWhat::None };
        TodoSeq {
            active: active.iter().map(|s| s.to_string()).collect(),
            done: done.iter().map(|s| s.to_string()).collect(),
            kind: SeqKind::Sequence,
            keywords: active.iter().chain(done).map(kw).collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogDone {
    None,
    Time,
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogSettings {
    pub done: LogDone,
    pub into_drawer: bool,
    pub reversed: bool,
}

impl Default for LogSettings {
    fn default() -> Self {
        LogSettings { done: LogDone::None, into_drawer: false, reversed: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startup {
    Overview,
    Content,
    ShowAll,
    ShowEverything,
    ShowLevels(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defaults {
    pub todo: Vec<TodoSeq>,
    pub log: LogSettings,
    /// Org's `org-priority-highest`, `-lowest` and `-default` (`A`, `C`, `B`).
    pub priority_highest: char,
    pub priority_lowest: char,
    pub priority_default: char,
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults {
            todo: vec![TodoSeq::new(&["TODO"], &["DONE"])],
            log: LogSettings::default(),
            priority_highest: 'A',
            priority_lowest: 'C',
            priority_default: 'B',
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSettings {
    pub todo: Vec<TodoSeq>,
    pub log: LogSettings,
    pub startup: Option<Startup>,
    pub title: Option<String>,
    pub filetags: Vec<String>,
    pub tags: Vec<String>,
    pub properties: Vec<(String, String)>,
    /// From `#+PRIORITIES: highest lowest default`, else the defaults'.
    pub priority_highest: char,
    pub priority_lowest: char,
    pub priority_default: char,
}

fn strip_fast_key(w: &str) -> &str {
    match w.find('(') {
        Some(i) if w.ends_with(')') => &w[..i],
        _ => w,
    }
}

fn log_what(c: char) -> Option<LogWhat> {
    match c {
        '!' => Some(LogWhat::Time),
        '@' => Some(LogWhat::Note),
        _ => None,
    }
}

/// `[key][log]['/' log]` inside the parentheses of a keyword word.
fn parse_paren(inner: &str) -> Option<(Option<char>, LogWhat, LogWhat)> {
    let mut chars = inner.chars().peekable();
    let key = match chars.peek() {
        Some(&c) if !matches!(c, '!' | '@' | '/') => {
            chars.next();
            Some(c)
        }
        _ => None,
    };
    let rest: String = chars.collect();
    let (enter, exit) = match rest.split_once('/') {
        Some((e, x)) => (e, x),
        None => (rest.as_str(), ""),
    };
    let one = |s: &str| -> Option<LogWhat> {
        let mut it = s.chars();
        match (it.next(), it.next()) {
            (None, _) => Some(LogWhat::None),
            (Some(c), None) => log_what(c),
            _ => None,
        }
    };
    Some((key, one(enter)?, one(exit)?))
}

fn parse_word(w: &str) -> Option<TodoKeyword> {
    match w.find('(') {
        Some(i) if w.ends_with(')') => {
            let (key, enter, exit) = parse_paren(&w[i + 1..w.len() - 1])?;
            Some(TodoKeyword { name: w[..i].to_string(), key, enter, exit })
        }
        _ => Some(TodoKeyword { name: w.to_string(), key: None, enter: LogWhat::None, exit: LogWhat::None }),
    }
}

fn build_seq(active: Vec<TodoKeyword>, done: Vec<TodoKeyword>, kind: SeqKind) -> TodoSeq {
    TodoSeq {
        active: active.iter().map(|k| k.name.clone()).collect(),
        done: done.iter().map(|k| k.name.clone()).collect(),
        kind,
        keywords: active.into_iter().chain(done).collect(),
    }
}

/// Strict parse of a `#+TODO:` value; the `Err` text is the UI message.
pub fn parse_todo_spec(value: &str, kind: SeqKind) -> Result<TodoSeq, String> {
    let mut active = Vec::new();
    let mut done = Vec::new();
    let mut bars = 0;
    for w in value.split_whitespace() {
        if w == "|" {
            bars += 1;
            if bars > 1 {
                return Err("more than one |".into());
            }
            continue;
        }
        let kw = parse_word(w).ok_or_else(|| format!("bad keyword {w}"))?;
        if kw.name.is_empty() || kw.name.contains(['*', '"']) {
            return Err(format!("bad keyword {}", if kw.name.is_empty() { w } else { &kw.name }));
        }
        if bars == 1 { done.push(kw) } else { active.push(kw) }
    }
    if bars == 0 {
        match active.pop() {
            Some(last) => done.push(last),
            None => return Err("no keywords".into()),
        }
    }
    if active.is_empty() && done.is_empty() {
        return Err("no keywords".into());
    }
    let all: Vec<&TodoKeyword> = active.iter().chain(&done).collect();
    for (i, k) in all.iter().enumerate() {
        if all[..i].iter().any(|o| o.name == k.name) {
            return Err(format!("{} appears twice", k.name));
        }
        if let Some(c) = k.key {
            if let Some(o) = all[..i].iter().find(|o| o.key == Some(c)) {
                return Err(format!("key {c} is used by {} and {}", o.name, k.name));
            }
        }
    }
    Ok(build_seq(active, done, kind))
}

/// Lenient parse used when reading a file: a malformed word loses its parentheses, duplicates stay.
fn parse_todo(value: &str, kind: SeqKind) -> Option<TodoSeq> {
    let mut active = Vec::new();
    let mut done = Vec::new();
    let mut seen_bar = false;
    for w in value.split_whitespace() {
        if w == "|" {
            seen_bar = true;
            continue;
        }
        let kw = parse_word(w).unwrap_or_else(|| TodoKeyword {
            name: strip_fast_key(w).to_string(),
            key: None,
            enter: LogWhat::None,
            exit: LogWhat::None,
        });
        if kw.name.is_empty() {
            continue;
        }
        if seen_bar { done.push(kw) } else { active.push(kw) }
    }
    if !seen_bar {
        let last = active.pop()?;
        done.push(last);
    }
    if active.is_empty() && done.is_empty() {
        return None;
    }
    Some(build_seq(active, done, kind))
}

/// `#+PRIORITIES: highest lowest default`: three one-character words, highest <= default <= lowest.
/// Anything else is ignored (the defaults stand).
fn parse_priorities(value: &str) -> Option<(char, char, char)> {
    let mut it = value.split_whitespace().map(|w| {
        let mut c = w.chars();
        match (c.next(), c.next()) {
            (Some(x), None) if x.is_ascii_uppercase() || x.is_ascii_digit() => Some(x),
            _ => None,
        }
    });
    let (hi, lo, de) = (it.next()??, it.next()??, it.next()??);
    let same_kind = (hi.is_ascii_digit() == lo.is_ascii_digit()) && (hi.is_ascii_digit() == de.is_ascii_digit());
    if it.next().is_some() || !same_kind || hi > de || de > lo {
        return None;
    }
    Some((hi, lo, de))
}

fn parse_startup(word: &str) -> Option<Startup> {
    let w = word.to_ascii_lowercase();
    Some(match w.as_str() {
        "overview" | "fold" => Startup::Overview,
        "content" => Startup::Content,
        "showall" | "nofold" => Startup::ShowAll,
        "showeverything" => Startup::ShowEverything,
        "show2levels" => Startup::ShowLevels(2),
        "show3levels" => Startup::ShowLevels(3),
        "show4levels" => Startup::ShowLevels(4),
        "show5levels" => Startup::ShowLevels(5),
        _ => return None,
    })
}

fn starts_with_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

pub fn file_settings(text: &str, defaults: &Defaults) -> FileSettings {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut todo: Vec<TodoSeq> = Vec::new();
    let mut startup = None;
    let mut log = defaults.log;
    let mut title_parts: Vec<String> = Vec::new();
    let mut filetags = Vec::new();
    let mut tags = Vec::new();
    let mut properties = Vec::new();
    let mut prio: Option<(char, char, char)> = None;
    let mut in_block = false;
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let t = line.trim_start_matches([' ', '\t']);
        if in_block {
            if starts_with_ci(t, "#+end_") {
                in_block = false;
            }
            continue;
        }
        if starts_with_ci(t, "#+begin_") {
            in_block = true;
            continue;
        }
        let Some(rest) = t.strip_prefix("#+") else { continue };
        let Some(colon) = rest.find(':') else { continue };
        let key = rest[..colon].to_ascii_uppercase();
        let value = rest[colon + 1..].trim_matches([' ', '\t']);
        match key.as_str() {
            "TODO" | "SEQ_TODO" | "TYP_TODO" => {
                let kind = if key == "TYP_TODO" { SeqKind::Type } else { SeqKind::Sequence };
                if let Some(seq) = parse_todo(value, kind) {
                    todo.push(seq);
                }
            }
            "STARTUP" => {
                for w in value.split_whitespace() {
                    if let Some(s) = parse_startup(w) {
                        startup = Some(s);
                    }
                    match w.to_ascii_lowercase().as_str() {
                        "logdone" => log.done = LogDone::Time,
                        "lognotedone" => log.done = LogDone::Note,
                        "nologdone" => log.done = LogDone::None,
                        "logdrawer" => log.into_drawer = true,
                        "nologdrawer" => log.into_drawer = false,
                        "logstatesreversed" => log.reversed = true,
                        "nologstatesreversed" => log.reversed = false,
                        _ => {}
                    }
                }
            }
            "PRIORITIES" => {
                if let Some(r) = parse_priorities(value) {
                    prio = Some(r);
                }
            }
            "TITLE" => title_parts.push(value.to_string()),
            "FILETAGS" => filetags.extend(
                value.split(|c: char| c == ':' || c.is_whitespace()).filter(|s| !s.is_empty()).map(String::from),
            ),
            "TAGS" => {
                for w in value.split_whitespace() {
                    if matches!(w, "{" | "}" | ":") {
                        continue;
                    }
                    let w = strip_fast_key(w);
                    if !w.is_empty() {
                        tags.push(w.to_string());
                    }
                }
            }
            "PROPERTY" => {
                let (k, v) = match value.split_once(|c: char| c.is_whitespace()) {
                    Some((k, v)) => (k, v.trim_start()),
                    None => (value, ""),
                };
                if !k.is_empty() {
                    properties.push((k.to_string(), v.to_string()));
                }
            }
            _ => {}
        }
    }
    if todo.is_empty() {
        todo = defaults.todo.clone();
    }
    let title = if title_parts.is_empty() { None } else { Some(title_parts.join(" ")) };
    FileSettings {
        todo,
        log,
        startup,
        title,
        filetags,
        tags,
        properties,
        priority_highest: prio.map_or(defaults.priority_highest, |p| p.0),
        priority_lowest: prio.map_or(defaults.priority_lowest, |p| p.1),
        priority_default: prio.map_or(defaults.priority_default, |p| p.2),
    }
}

impl FileSettings {
    pub fn seq_of(&self, w: &str) -> Option<&TodoSeq> {
        self.todo.iter().find(|s| s.active.iter().chain(&s.done).any(|k| k == w))
    }
    pub fn is_keyword(&self, w: &str) -> bool {
        self.seq_of(w).is_some()
    }
    pub fn keyword(&self, w: &str) -> Option<&TodoKeyword> {
        self.todo.iter().flat_map(|s| &s.keywords).find(|k| k.name == w)
    }
    /// All sequences in order (Org's `org-todo-keywords-1`).
    pub fn flat_keywords(&self) -> Vec<&str> {
        self.todo.iter().flat_map(|s| s.keywords.iter().map(|k| k.name.as_str())).collect()
    }
    pub fn has_fast_keys(&self) -> bool {
        self.todo.iter().flat_map(|s| &s.keywords).any(|k| k.key.is_some())
    }
    /// Some keyword has an enter or exit log.
    pub fn logs_states(&self) -> bool {
        self.todo.iter().flat_map(|s| &s.keywords).any(|k| k.enter != LogWhat::None || k.exit != LogWhat::None)
    }
    pub fn is_done(&self, w: &str) -> bool {
        self.todo.iter().any(|s| s.done.iter().any(|k| k == w))
    }
}
