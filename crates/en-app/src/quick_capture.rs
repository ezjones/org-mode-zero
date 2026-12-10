//! Quick capture (#423, part A): the model behind the small capture window.
//!
//! A template's prompts become fields (`%^{..}` text, `%^g` tag chips, `%^t` dates, the TODO keyword and
//! priority of a TODO heading, and the body at `%?`). `render` gives the exact Org text to be filed: the
//! template is expanded by `org_core::expand` (the `C-c c` expansion), date prompts are filled in as stamps,
//! the body goes at the caret. Filing is `Workspace::capture_file`, the one path of `C-c c`; hiding keeps the
//! draft in `capture-draft.json` (`capture_draft.rs`), reopening restores it. No window, no hotkey thread here.
use crate::capture::{place_of, CapturePhase, CaptureTemplate};
use crate::capture_draft::{Draft, DRAFT_FILE};
use crate::capture_file::{FileOutcome, FileTarget};
use crate::outline_move::DestRef;
use crate::date_prompt::{preview, read_date};
use crate::settings::Settings;
use crate::workspace::Workspace;
use gpui_kit::*;
use org_core::{Ctx, Stamp};

/// What the window knows besides the template.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuickEnv {
    /// Candidate tags for the chips.
    pub tags: Vec<String>,
    /// The TODO keywords (`TODO`, `NEXT`, `DONE`...).
    pub keywords: Vec<String>,
    /// The Org link to the place the main window last had focus; `None` leaves `%a` empty.
    pub place: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    /// `%^{Prompt}` (choices when the prompt lists two or more).
    Text { choices: Vec<String> },
    /// `%^g` / `%^G`: the value is the tags joined by `:`.
    Tags { candidates: Vec<String> },
    /// `%^t` / `%^T` (active) and `%^u` / `%^U` (inactive): the value is what the user typed ("tomorrow").
    Date { active: bool },
    /// The keyword of a TODO heading (empty: none).
    Todo { keywords: Vec<String> },
    /// The priority letter of a TODO heading (empty: none).
    Priority,
    /// What goes at `%?`.
    Body,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub kind: FieldKind,
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Just the line (the body) over the default template.
    OneLine,
    /// The whole form.
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickCapture {
    template: CaptureTemplate,
    env: QuickEnv,
    fields: Vec<Field>,
    mode: Mode,
    /// What the template's heading line carries before editing: (keyword, priority).
    initial_head: Option<(String, String)>,
    /// A destination picked in the window: filed there instead of at the template's target (not kept in the draft).
    dest: Option<(String, DestRef)>,
}

/// Splits `* KW [#P] rest` into (stars, keyword, priority, rest); `None` when the line is no heading.
fn split_head<'a>(line: &'a str, keywords: &[String]) -> Option<(&'a str, String, String, &'a str)> {
    let stars = line.len() - line.trim_start_matches('*').len();
    if stars == 0 || !line[stars..].starts_with(' ') {
        return None;
    }
    let mut rest = line[stars + 1..].trim_start_matches(' ');
    let mut kw = String::new();
    for k in keywords {
        if let Some(after) = rest.strip_prefix(k.as_str()) {
            if after.is_empty() || after.starts_with(' ') {
                kw = k.clone();
                rest = after.trim_start_matches(' ');
                break;
            }
        }
    }
    let mut prio = String::new();
    let b = rest.as_bytes();
    if b.len() >= 4 && &b[..2] == b"[#" && b[2].is_ascii_alphabetic() && b[3] == b']' {
        prio = (b[2] as char).to_string();
        rest = rest[4..].trim_start_matches(' ');
    }
    Some((&line[..stars], kw, prio, rest))
}

/// The date prompts of a template as (byte range, active), skipping `%%`.
fn date_prompts(t: &str) -> Vec<(std::ops::Range<usize>, bool)> {
    let b = t.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'%' {
            i += 1;
            continue;
        }
        match (b.get(i + 1), b.get(i + 2)) {
            (Some(b'%'), _) => i += 2,
            (Some(b'^'), Some(c @ (b't' | b'T' | b'u' | b'U'))) => {
                out.push((i..i + 3, matches!(c, b't' | b'T')));
                i += 3;
            }
            _ => i += 1,
        }
    }
    out
}

impl QuickCapture {
    pub fn new(template: CaptureTemplate, env: QuickEnv) -> QuickCapture {
        let text = template.text.replace("\r\n", "\n");
        let mut fields = Vec::new();
        let mut initial_head = None;
        if template.entry == "entry" {
            if let Some((_, kw, prio, _)) = text.lines().next().and_then(|l| split_head(l, &env.keywords)) {
                if !kw.is_empty() {
                    fields.push(Field { kind: FieldKind::Todo { keywords: env.keywords.clone() }, label: "State".into(), value: kw.clone() });
                    fields.push(Field { kind: FieldKind::Priority, label: "Priority".into(), value: prio.clone() });
                    initial_head = Some((kw, prio));
                }
            }
        }
        for p in org_core::prompts_of(&text) {
            fields.push(if p.tags {
                Field { kind: FieldKind::Tags { candidates: env.tags.clone() }, label: p.label, value: String::new() }
            } else {
                Field { kind: FieldKind::Text { choices: p.choices }, label: p.label, value: p.default }
            });
        }
        for (_, active) in date_prompts(&text) {
            fields.push(Field { kind: FieldKind::Date { active }, label: "Date".into(), value: String::new() });
        }
        fields.push(Field { kind: FieldKind::Body, label: "Body".into(), value: String::new() });
        QuickCapture { template, env, fields, mode: Mode::Full, initial_head, dest: None }
    }

    /// The window as it opens: one line over the template.
    pub fn one_line(template: CaptureTemplate, env: QuickEnv) -> QuickCapture {
        QuickCapture { mode: Mode::OneLine, ..QuickCapture::new(template, env) }
    }

    /// The picked destination's label, if any.
    pub fn dest_label(&self) -> Option<&str> {
        self.dest.as_ref().map(|d| d.0.as_str())
    }
    pub(crate) fn set_dest(&mut self, d: Option<(String, DestRef)>) {
        self.dest = d;
    }

    pub fn template(&self) -> &CaptureTemplate {
        &self.template
    }
    pub fn template_key(&self) -> &str {
        &self.template.key
    }
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    /// Enter files in the one-line mode; in the full form it belongs to the field.
    pub fn enter_files(&self) -> bool {
        self.mode == Mode::OneLine
    }
    /// Tab reveals the full form.
    pub fn tab(&mut self) {
        self.mode = Mode::Full;
    }
    pub fn set(&mut self, i: usize, value: &str) {
        if let Some(f) = self.fields.get_mut(i) {
            f.value = value.to_string();
        }
    }
    /// The one line of the one-line mode is the body.
    pub fn type_line(&mut self, text: &str) {
        if let Some(f) = self.fields.iter_mut().find(|f| f.kind == FieldKind::Body) {
            f.value = text.to_string();
        }
    }
    /// The chosen tags of field `i`.
    pub fn tags(&self, i: usize) -> Vec<String> {
        self.fields.get(i).map(|f| f.value.split(':').filter(|t| !t.is_empty()).map(str::to_string).collect()).unwrap_or_default()
    }
    /// Adds the tag to the chips of field `i`, or removes it when it is there.
    pub fn toggle_tag(&mut self, i: usize, tag: &str) {
        let mut t = self.tags(i);
        match t.iter().position(|x| x == tag) {
            Some(k) => {
                t.remove(k);
            }
            None => t.push(tag.to_string()),
        }
        self.set(i, &t.join(":"));
    }
    /// The Org stamp (without brackets) a date field's text means now: `2026-11-22 Sun`.
    pub fn date_stamp(&self, i: usize, now: Stamp) -> Result<String, String> {
        let f = self.fields.get(i).ok_or("no such field")?;
        read_date(&f.value, now, None).map(|a| preview(&a))
    }

    /// The exact text to file: LF-only, as the panel's text would be.
    pub fn render(&self, ctx: &Ctx) -> Result<String, String> {
        let mut text = self.template.text.replace("\r\n", "\n");
        // date prompts become stamps, last to first so the ranges hold
        let dates: Vec<_> = self.fields.iter().enumerate().filter(|(_, f)| matches!(f.kind, FieldKind::Date { .. })).collect();
        for ((range, active), (i, _)) in date_prompts(&text).into_iter().zip(dates).rev() {
            let s = self.date_stamp(i, ctx.now).map_err(|_| format!("Invalid date: {}", self.fields[i].value))?;
            text.replace_range(range, &if active { format!("<{s}>") } else { format!("[{s}]") });
        }
        let prompts = org_core::prompts_of(&text);
        let mut answers = Vec::new();
        let mut it = self.fields.iter().filter(|f| matches!(f.kind, FieldKind::Text { .. } | FieldKind::Tags { .. }));
        for p in &prompts {
            let v = it.next().map(|f| f.value.clone()).unwrap_or_default();
            answers.push(if v.is_empty() { p.default.clone() } else { v });
        }
        let ex = org_core::expand(&text, &Ctx { answers, ..ctx.clone() });
        if let Some(u) = ex.unsupported.first() {
            return Err(format!("Not supported: {u}"));
        }
        let body = self.fields.iter().find(|f| f.kind == FieldKind::Body).map(|f| f.value.replace("\r\n", "\n")).unwrap_or_default();
        let mut out = ex.text;
        out.insert_str(ex.caret, &body);
        Ok(self.retitle(out))
    }

    /// Applies the keyword and priority fields to the first line when they differ from the template's.
    fn retitle(&self, text: String) -> String {
        let Some(initial) = &self.initial_head else { return text };
        let get = |k: fn(&FieldKind) -> bool| self.fields.iter().find(|f| k(&f.kind)).map(|f| f.value.trim().to_string()).unwrap_or_default();
        let kw = get(|k| matches!(k, FieldKind::Todo { .. }));
        let prio = get(|k| matches!(k, FieldKind::Priority)).to_uppercase();
        if (&kw, &prio) == (&initial.0, &initial.1) {
            return text;
        }
        let (first, tail) = match text.split_once('\n') {
            Some((a, b)) => (a, Some(b)),
            None => (text.as_str(), None),
        };
        let Some((stars, _, _, rest)) = split_head(first, &self.env.keywords) else { return text };
        let mut line = String::from(stars);
        for part in [kw, if prio.is_empty() { prio } else { format!("[#{prio}]") }] {
            if !part.is_empty() {
                line.push(' ');
                line.push_str(&part);
            }
        }
        if !rest.is_empty() {
            line.push(' ');
            line.push_str(rest);
        }
        match tail {
            Some(t) => format!("{line}\n{t}"),
            None => line,
        }
    }

    fn answers(&self) -> Vec<String> {
        self.fields.iter().map(|f| f.value.clone()).collect()
    }
}

/// The key to register with the OS: `None` when the setting is empty (or not a valid global key).
pub fn hotkey_to_register(s: &Settings) -> Option<String> {
    let k = s.quick_capture_key.trim();
    (!k.is_empty() && en_ext::check_global_key(k).is_ok()).then(|| k.to_string())
}

impl Workspace {
    /// The window's template: `key`, else `capture_default`, else the first one.
    pub fn quick_capture_template(&self, key: Option<&str>) -> Option<CaptureTemplate> {
        let ts = &self.settings.capture_templates;
        let want = key.unwrap_or(self.settings.capture_default.as_str());
        ts.iter().find(|t| t.key == want).or_else(|| ts.first()).cloned()
    }

    /// The exact Org text the form files (the fold-out preview).
    pub fn quick_capture_text(&mut self, q: &QuickCapture, cx: &mut Context<Self>) -> Result<String, String> {
        let mut ctx = self.capture_ctx(Vec::new(), cx);
        ctx.initial = String::new();
        ctx.annotation = q.env.place.clone().unwrap_or_default();
        q.render(&ctx)
    }

    /// Hiding the window: a touched form is written to `capture-draft.json` marked `quick`; an untouched one
    /// writes nothing and drops the quick draft. A panel's draft is never overwritten or deleted here.
    pub fn quick_capture_hide(&mut self, q: &QuickCapture, cx: &mut Context<Self>) {
        if self.draft_on_disk().is_some_and(|d| !d.quick) {
            return;
        }
        let untouched = QuickCapture::new(q.template.clone(), q.env.clone()).fields == q.fields;
        if untouched {
            if let Some(data) = &self.data {
                let _ = data.remove(DRAFT_FILE);
            }
            return;
        }
        let text = self.quick_capture_text(q, cx).unwrap_or_default();
        let draft = Draft { template: q.template.key.clone(), answers: q.answers(), text, origin: None, caret: 0, filing: None, quick: true, filed: None };
        if let (Some(data), Ok(json)) = (self.data.as_ref(), serde_json::to_string(&draft)) {
            // A failed write must not stop the hide: the form still holds the text.
            let _ = data.write(DRAFT_FILE, &json);
        }
    }

    /// Showing the window again: the form the quick draft describes, or `None` when there is none (or its
    /// template is gone, or the draft is the panel's).
    pub fn quick_capture_reopen(&mut self, env: QuickEnv, _cx: &mut Context<Self>) -> Option<QuickCapture> {
        let d = self.draft_on_disk().filter(|d| d.quick)?;
        if let Some(rel) = &d.filing {
            // A crash after the write was dispatched: the file holding the planned bytes means the entry is in,
            // so the draft is dropped; any other state restores it with a warning.
            let now = org_store::load(&self.root.join(rel)).ok().map(|l| l.disk.hash.iter().map(|b| format!("{b:02x}")).collect::<String>());
            if d.filed.is_some() && now == d.filed {
                if let Some(data) = &self.data {
                    let _ = data.remove(DRAFT_FILE);
                }
                self.message(format!("That capture was already filed to {rel}"), _cx);
                return None;
            }
            self.message(format!("This capture may already be in {rel}"), _cx);
        }
        let tpl = self.settings.capture_templates.iter().find(|t| t.key == d.template).cloned()?;
        let mut q = QuickCapture::new(tpl, env);
        if d.answers.len() == q.fields.len() {
            for (f, a) in q.fields.iter_mut().zip(d.answers) {
                f.value = a;
            }
        }
        Some(q)
    }

    /// Files the form through `capture_file`, the path of `C-c c`: preflight, `org_store::save` for a closed
    /// file, the buffer for an open one, a dirty buffer never saved. The draft is written first and goes once
    /// the filing is confirmed; a refusal leaves it (and `Closed` phase, so the next capture is not blocked).
    pub fn quick_capture_file(&mut self, q: &QuickCapture, cx: &mut Context<Self>) -> Task<FileOutcome> {
        if self.capture.offer.is_some() || !matches!(self.capture.phase, CapturePhase::Closed | CapturePhase::Filed { .. } | CapturePhase::Cancelled) {
            let m = "A capture is already open".to_string();
            self.message(m.clone(), cx);
            return Task::ready(FileOutcome::Refused(m));
        }
        let text = match self.quick_capture_text(q, cx) {
            Ok(t) => t,
            Err(m) => {
                self.message(m.clone(), cx);
                return Task::ready(FileOutcome::Refused(m));
            }
        };
        self.quick_capture_hide(q, cx);
        let tpl = q.template.clone();
        self.capture.template = Some(tpl.clone());
        let target = match &q.dest {
            Some((_, d)) => FileTarget::Refile(d.clone()),
            None => FileTarget::Template(tpl.target.clone()),
        };
        let inner = self.capture_file(text, place_of(&tpl), target, cx);
        cx.spawn(async move |this, cx| {
            let out = inner.await;
            if !matches!(out, FileOutcome::Filed { .. }) {
                this.update(cx, |w, _| {
                    w.capture.phase = CapturePhase::Closed;
                    w.capture.template = None;
                })
                .ok();
            }
            out
        })
    }
}
