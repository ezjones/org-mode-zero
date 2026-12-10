//! Capture state (plan 7, Task 9a): templates, the panel's phase and editor, and the placeholders' inputs.
//! No filing here (Task 10a) and no picker or prompts (Task 9b). `MotionEvent` is plan 8's, defined in
//! `en_editor::motion`; Workspace only emits it, after the state has changed.
use serde::{Deserialize, Serialize};
use crate::workspace::Workspace;
use crate::completing::{Accepted, Candidate, Payload, Request, Source};
use en_editor::{normalize_newlines, EditorEvent, MotionEvent, OrgEditor};
use gpui_kit::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureTemplate {
    pub key: String,
    pub name: String,
    pub entry: String,
    pub target: TargetSpec,
    pub text: String,
    pub prepend: bool,
    pub empty_lines_before: usize,
    pub empty_lines_after: usize,
    pub immediate_finish: bool,
    pub jump_to_captured: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetSpec {
    File { file: String },
    Headline { file: String, headline: String },
    Olp { file: String, path: Vec<String> },
    Datetree { file: String },
    Head { pattern: String, head: String },
}

pub fn default_templates() -> Vec<CaptureTemplate> {
    vec![
        CaptureTemplate {
            key: "t".into(),
            name: "Todo".into(),
            entry: "entry".into(),
            target: TargetSpec::Headline { file: "tasks.org".into(), headline: "INBOX".into() },
            text: "* %?%i\n".into(),
            prepend: false,
            empty_lines_before: 1,
            empty_lines_after: 1,
            immediate_finish: false,
            jump_to_captured: false,
        },
        CaptureTemplate {
            key: "d".into(),
            name: "Daily".into(),
            entry: "entry".into(),
            target: TargetSpec::Head {
                pattern: "dailies/%<%Y-%m-%d>.org".into(),
                head: ":PROPERTIES:\n:ID:       ${id}\n:END:\n#+title: %<%Y-%m-%d>\n\n".into(),
            },
            text: "* %<%H:%M> %?\n".into(),
            prepend: false,
            empty_lines_before: 0,
            empty_lines_after: 0,
            immediate_finish: false,
            jump_to_captured: false,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapturePhase {
    Closed,
    Opening,
    Open,
    Filing { target: FilingTarget },
    Filed { target: FilingTarget },
    Cancelled,
    Refused(String),
}

/// Where a capture went: the sidebar row the entry flies to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilingTarget {
    pub rel: PathBuf,
    pub olpath: Vec<String>,
    pub sidebar_key: String,
}

/// The panel's state, held by the Workspace.
pub(crate) struct CaptureState {
    pub(crate) phase: CapturePhase,
    pub(crate) template: Option<CaptureTemplate>,
    pub(crate) editor: Option<Entity<OrgEditor>>,
    /// Captures filed this session, per file (the sidebar badge).
    pub(crate) filed: BTreeMap<PathBuf, usize>,
    /// The answers to the template's prompts, shown read-only in the header.
    pub(crate) answers: Vec<String>,
    /// Calls to `capture::finalize` and `capture::refile` (stubs until Tasks 10a and 11b).
    pub(crate) finalize_calls: usize,
    pub(crate) refile_calls: usize,
    /// The panel editor's events (the role arms of `C-c C-c` and `C-c C-w`).
    pub(crate) sub: Option<Subscription>,
    /// The open panel's template is refused for good (text that would need evaluating); not a filing refusal.
    pub(crate) unsupported: bool,
    /// Task 11a: the draft's debounce counter (only the latest edit's timer writes), the question a draft on
    /// disk asks at startup, and the draft waiting for an answer.
    pub(crate) draft_gen: u64,
    pub(crate) offer: Option<crate::capture_draft::Draft>,
    /// The text the panel opened with; a cancel asks first when the text differs.
    pub(crate) initial: String,
}

impl Default for CaptureState {
    fn default() -> Self {
        CaptureState {
            phase: CapturePhase::Closed,
            template: None,
            editor: None,
            filed: BTreeMap::new(),
            answers: Vec::new(),
            finalize_calls: 0,
            refile_calls: 0,
            sub: None,
            unsupported: false,
            draft_gen: 0,
            offer: None,
            initial: String::new(),
        }
    }
}

/// What a target shows in the panel header.
pub fn target_label(t: &TargetSpec) -> String {
    match t {
        TargetSpec::File { file } => file.clone(),
        TargetSpec::Headline { file, headline } => format!("{file} / {headline}"),
        TargetSpec::Olp { file, path } => format!("{file} / {}", path.join(" / ")),
        TargetSpec::Datetree { file } => format!("{file} (date tree)"),
        TargetSpec::Head { pattern, .. } => pattern.clone(),
    }
}

/// A v4-shaped UUID from blake3 over the clock, the pid and a counter (nothing random is needed, only unique).
pub(crate) fn new_id(now: &org_core::Stamp) -> String {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut h = blake3::Hasher::new();
    h.update(format!("{now:?}|{}|{n}", std::process::id()).as_bytes());
    if let Ok(d) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        h.update(&d.as_nanos().to_le_bytes());
    }
    let mut b = [0u8; 16];
    b.copy_from_slice(&h.finalize().as_bytes()[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let x: String = b.iter().map(|v| format!("{v:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &x[..8], &x[8..12], &x[12..16], &x[16..20], &x[20..])
}

impl Workspace {
    fn capture_busy(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A startup draft nobody answered stays on disk; a new capture would overwrite or delete it. Ask again.
        if self.capture.offer.is_some() {
            self.draft_offer_start(window, cx);
            return true;
        }
        // The quick window owns the draft slot while it is open or holds a draft: never overwrite or delete it.
        if self.quick_holds_draft() {
            self.message("A quick capture is waiting; use the capture hotkey", cx);
            return true;
        }
        if !matches!(self.capture.phase, CapturePhase::Opening | CapturePhase::Open | CapturePhase::Filing { .. } | CapturePhase::Refused(_)) {
            return false;
        }
        if let Some(ed) = &self.capture.editor {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        }
        self.message("A capture is already open", cx);
        true
    }

    /// Opens the capture panel on template `key` (`None`: the `capture_default` setting, else the picker).
    /// One capture at a time. Prompts are asked in the minibuffer first.
    pub fn capture_start(&mut self, key: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if self.capture_busy(window, cx) {
            return;
        }
        let key = match key {
            Some(k) => k.to_string(),
            None if !self.settings.capture_default.is_empty() => self.settings.capture_default.clone(),
            None => return self.capture_pick(window, cx),
        };
        let Some(tpl) = self.settings.capture_templates.iter().find(|t| t.key == key).cloned() else {
            self.message(format!("No capture template \"{key}\""), cx);
            return;
        };
        self.capture.phase = CapturePhase::Opening;
        let prompts = Rc::new(org_core::prompts_of(&tpl.text));
        self.capture_ask(tpl, prompts, Vec::new(), window, cx);
    }

    /// The template picker (`org-capture-select`, and `org-capture` when `capture_default` is empty).
    pub fn capture_pick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.capture_busy(window, cx) {
            return;
        }
        let candidates: Vec<Candidate> = self
            .settings
            .capture_templates
            .iter()
            .map(|t| Candidate { text: format!("{} {}", t.key, t.name), annotation: Some(target_label(&t.target)), payload: Payload::Key(t.key.clone()) })
            .collect();
        let accept = Rc::new(|a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            let Accepted::Candidate(Candidate { payload: Payload::Key(k), .. }) = a else { return };
            w.capture_start(Some(&k), window, cx);
        });
        let mut req = Request::new("Capture template: ", "org-capture", vec![Source { name: "", narrow: None, candidates }], accept);
        req.sort = en_search::sort::SortMode::Keep;
        self.completing_read(req, window, cx);
    }

    /// Asks the next prompt of the template in the minibuffer, or opens the panel once all are answered.
    /// A quit in a prompt cancels the capture.
    fn capture_ask(&mut self, tpl: CaptureTemplate, prompts: Rc<Vec<org_core::Prompt>>, answers: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = prompts.get(answers.len()).cloned() else {
            return self.capture_open(tpl, answers, window, cx);
        };
        let default = p.default.clone();
        let accept = {
            let (tpl, prompts) = (tpl.clone(), prompts.clone());
            Rc::new(move |a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
                let text = match a {
                    Accepted::Candidate(c) => c.text,
                    Accepted::Input(s) => s,
                };
                let mut answers = answers.clone();
                answers.push(if text.is_empty() { default.clone() } else { text });
                w.capture_ask(tpl.clone(), prompts.clone(), answers, window, cx);
            })
        };
        let sources = if p.choices.len() >= 2 {
            vec![Source {
                name: "",
                narrow: None,
                candidates: p.choices.iter().map(|c| Candidate { text: c.clone(), annotation: None, payload: Payload::None }).collect(),
            }]
        } else {
            Vec::new()
        };
        let mut req = Request::new(&format!("{}: ", p.label), "org-capture", sources, accept);
        req.require_match = false;
        req.sort = en_search::sort::SortMode::Keep;
        if p.choices.len() >= 2 {
            req.select = Some(0);
        } else {
            req.initial = p.default.clone();
        }
        req.restore = Some(Rc::new(|_, w: &mut Workspace, window, cx| w.capture_abort_prompt(window, cx)));
        self.completing_read(req, window, cx);
    }

    /// `mb::quit` in a prompt: no panel exists yet, nothing was written.
    fn capture_abort_prompt(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.capture.template = None;
        self.capture.answers.clear();
        self.capture.phase = CapturePhase::Cancelled;
        self.message("Capture cancelled", cx);
        cx.emit(MotionEvent::CaptureAborted);
    }

    /// Expands the template with the answers and opens the panel. Template text that would need evaluating
    /// (`%(...)`) is shown in the header as not supported and never run.
    fn capture_open(&mut self, tpl: CaptureTemplate, answers: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        // The prompts before this took time: a quick capture may have taken the draft slot meanwhile.
        if self.quick_holds_draft() {
            self.message("A quick capture is waiting; use the capture hotkey", cx);
            return;
        }
        let ctx = self.capture_ctx(answers.clone(), cx);
        let ex = org_core::expand(&tpl.text, &ctx);
        let unsupported = ex.unsupported.first().cloned();
        let immediate = tpl.immediate_finish && unsupported.is_none();
        self.capture_panel_open(tpl, answers, ex.text, ex.caret, unsupported, window, cx);
        if immediate {
            self.capture_finalize(window, cx);
        }
    }

    /// Opens the panel on `text` with the caret at `caret` (a fresh expansion, or a resumed draft).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn capture_panel_open(
        &mut self,
        tpl: CaptureTemplate,
        answers: Vec<String>,
        text: String,
        caret: usize,
        unsupported: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let defaults = self.defaults();
        let theme = self.editor_theme_now();
        let (opts, measure, tab_fold) = (self.display_options(), self.settings.measure_px, self.settings.tab_fold);
        let cstyle = (self.settings.cursor_style, self.settings.cursor_blink, self.settings.cursor_smooth);
        let ed = cx.new(|cx| {
            let mut e = OrgEditor::new_scratch(&text, caret, &defaults, cx);
            e.set_theme(theme, cx);
            e.set_display(opts, cx);
            e.set_measure(measure, cx);
            e.set_caret_style(cstyle.0, cx);
            e.set_caret_blink(cstyle.1, cx);
            e.set_caret_smooth(cstyle.2, cx);
            e.set_tab_fold(tab_fold);
            e
        });
        self.capture.sub = Some(cx.subscribe(&ed, |w, _, ev: &EditorEvent, cx| match ev {
            EditorEvent::CaptureFinalize => w.later(cx, |w, window, cx| {
                let _ = w.run_command("capture::finalize", window, cx);
            }),
            EditorEvent::CaptureRefile => w.later(cx, |w, window, cx| {
                let _ = w.run_command("capture::refile", window, cx);
            }),
            EditorEvent::Edited { .. } => w.draft_edited(cx),
            EditorEvent::Message(m) => w.message(m.clone(), cx),
            _ => {}
        }));
        let h = ed.read(cx).focus_handle().clone();
        self.capture.editor = Some(ed);
        self.capture.initial = text;
        self.capture.template = Some(tpl);
        self.capture.answers = answers;
        self.capture.unsupported = unsupported.is_some();
        self.capture.phase = match &unsupported {
            Some(u) => CapturePhase::Refused(format!("Not supported: {u}")),
            None => CapturePhase::Open,
        };
        self.echo = None;
        cx.notify();
        h.focus(window, cx);
        if self.capture.phase == CapturePhase::Open {
            cx.emit(MotionEvent::CaptureOpened);
        }
    }

    /// `capture::finalize`: files the panel's text into the template's target (Task 10a: closed and new files).
    /// The tab underneath is never saved. A refusal from an earlier try leaves the panel open: this retries.
    pub fn capture_finalize(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        match self.capture.phase.clone() {
            CapturePhase::Open => {
                self.capture.finalize_calls += 1;
                self.capture_file_from_panel(cx);
            }
            CapturePhase::Refused(m) if self.capture.unsupported => self.message(m, cx),
            CapturePhase::Refused(_) => {
                self.capture.finalize_calls += 1;
                self.capture_file_from_panel(cx);
            }
            _ => {}
        }
    }

    /// `capture::refile`: asks for a destination heading (plan 5's picker, over the whole folder); the choice
    /// files the text there (`capture_refile_to`). `entry` templates only, as in Org. Quitting the picker
    /// leaves the panel as it was.
    pub fn capture_refile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.capture.phase.clone() {
            CapturePhase::Refused(m) if self.capture.unsupported => self.message(m, cx),
            CapturePhase::Open | CapturePhase::Refused(_) => {
                self.capture.refile_calls += 1;
                if self.capture.template.as_ref().is_some_and(|t| t.entry != "entry") {
                    self.message("Refiling from a capture buffer makes only sense for `entry'-type templates", cx);
                    return;
                }
                crate::refile_ui::open_for_capture(self, window, cx);
            }
            _ => {}
        }
    }

    /// The picker's choice: files the panel's text as a child of `dest` (or at the file's end) through the
    /// same engine, preflight and outcomes as `C-c C-c`.
    pub(crate) fn capture_refile_to(&mut self, dest: crate::outline_move::DestRef, _window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.capture.phase, CapturePhase::Open | CapturePhase::Refused(_)) || self.capture.unsupported {
            return;
        }
        let (Some(ed), Some(tpl)) = (self.capture.editor.clone(), self.capture.template.clone()) else { return };
        let text = en_editor::normalize_newlines(ed.read(cx).text(cx), "\n");
        let place = place_of(&tpl);
        self.capture_file(text, place, crate::capture_file::FileTarget::Refile(dest), cx).detach();
    }

    /// Whether the focus is inside the capture panel.
    pub(crate) fn capture_focused(&self, window: &Window, cx: &App) -> bool {
        self.capture.editor.as_ref().is_some_and(|e| e.read(cx).focus_handle().contains_focused(window, cx))
    }

    /// The header's text: template, answers read-only, and the refusal if any.
    pub fn capture_header(&self) -> String {
        let Some(t) = &self.capture.template else { return String::new() };
        let mut s = format!("Capture: {}  {}", t.name, target_label(&t.target));
        if !self.capture.answers.is_empty() {
            s.push_str(&format!("  [{}]", self.capture.answers.join(", ")));
        }
        if let CapturePhase::Refused(m) = &self.capture.phase {
            s.push_str(&format!("  {m}"));
        }
        s
    }

    /// The open capture's template key.
    pub fn capture_template_key(&self) -> Option<String> {
        self.capture.template.as_ref().map(|t| t.key.clone())
    }

    /// How often the finalize and refile stubs ran.
    pub fn capture_stub_calls(&self) -> (usize, usize) {
        (self.capture.finalize_calls, self.capture.refile_calls)
    }

    /// `capture::abort`: closes the panel; nothing is written. Text that differs from what the template
    /// expanded to asks first (the panel stays while the question is open).
    pub fn capture_abort(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.capture.phase, CapturePhase::Open | CapturePhase::Refused(_)) {
            return;
        }
        let changed = self.capture.editor.as_ref().is_some_and(|e| e.read(cx).text(cx) != self.capture.initial);
        if !changed {
            return self.capture_abort_now(window, cx);
        }
        let candidates = ["no", "yes"]
            .iter()
            .map(|t| Candidate { text: t.to_string(), annotation: None, payload: Payload::None })
            .collect();
        let accept = Rc::new(|a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            let text = match a {
                Accepted::Candidate(c) => c.text,
                Accepted::Input(s) => s,
            };
            if text == "yes" && matches!(w.capture.phase, CapturePhase::Open | CapturePhase::Refused(_)) {
                w.capture_abort_now(window, cx);
            }
        });
        let mut req = Request::new("Discard this capture? ", "org-capture", vec![Source { name: "", narrow: None, candidates }], accept);
        req.sort = en_search::sort::SortMode::Keep;
        req.select = Some(0);
        self.completing_read(req, window, cx);
    }

    fn capture_abort_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft_gone();
        self.capture.editor = None;
        self.capture.template = None;
        self.capture.sub = None;
        self.capture.answers.clear();
        self.capture.phase = CapturePhase::Cancelled;
        self.message("Capture cancelled", cx);
        match self.editor().cloned() {
            Some(ed) => {
                let h = ed.read(cx).focus_handle().clone();
                h.focus(window, cx);
            }
            None => self.focus.focus(window, cx),
        }
        cx.emit(MotionEvent::CaptureAborted);
    }

    pub fn capture_phase(&self) -> CapturePhase {
        self.capture.phase.clone()
    }

    /// How many captures this session filed into `rel` (the sidebar badge).
    pub fn capture_filed_count(&self, rel: &Path) -> usize {
        self.capture.filed.get(rel).copied().unwrap_or(0)
    }

    /// The panel's editor while a capture is open.
    pub fn capture_editor(&self) -> Option<&Entity<OrgEditor>> {
        self.capture.editor.as_ref()
    }

    /// The placeholders' inputs: the clock, the active tab's selection, link, file and user, the clipboard.
    pub(crate) fn capture_ctx(&self, answers: Vec<String>, cx: &mut Context<Self>) -> org_core::Ctx {
        let now = self.now();
        let mut ctx = org_core::Ctx {
            now,
            initial: String::new(),
            annotation: String::new(),
            clipboard: cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default(),
            file_name: String::new(),
            file_path: String::new(),
            user: std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default(),
            answers,
            new_id: new_id(&now),
        };
        if let Some(ed) = self.editor() {
            let e = ed.read(cx);
            if let Some(r) = e.selection() {
                ctx.initial = normalize_newlines(&e.text(cx)[r], "\n");
            }
            if let Some(path) = e.path(cx) {
                ctx.file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ctx.file_path = path.to_string_lossy().into_owned();
                let home = crate::links::link_home(&self.root.to_string_lossy()).map(PathBuf::from).unwrap_or_else(|| self.home().to_path_buf());
                let shown = match path.strip_prefix(&home) {
                    Ok(r) => format!("~/{}", r.to_string_lossy().replace('\\', "/")),
                    Err(_) => path.to_string_lossy().into_owned(),
                };
                let doc = e.document(cx);
                ctx.annotation = match org_core::heading_index_at(&doc.outline, e.point()) {
                    Some(i) => {
                        let h = &doc.outline.headlines[i];
                        format!("[[file:{shown}::*{}]]", doc.text[h.title.clone()].trim())
                    }
                    None => format!("[[file:{shown}]]"),
                };
            }
        }
        ctx
    }

    /// The panel under the tab: a header (template and target) over the scratch editor.
    pub(crate) fn capture_view(&self, ws: WeakEntity<Workspace>) -> Option<PanelView> {
        let editor = self.capture.editor.clone()?;
        let tpl = self.capture.template.as_ref()?;
        let key = |id: &str| en_ext::key_label(self.settings.preset, id);
        Some(PanelView {
            ws,
            // Filing and refiling ride the editor's own keys inside the panel.
            keys: [key("capture::finalize").or_else(|| key("editor::ctrl_c_ctrl_c")), key("capture::refile").or_else(|| key("editor::refile")), key("capture::abort")],
            editor,
            name: tpl.name.clone(),
            target: target_label(&tpl.target),
            answers: self.capture.answers.join(", "),
            refusal: match &self.capture.phase {
                CapturePhase::Refused(m) => Some(m.clone()),
                _ => None,
            },
        })
    }
}

/// What the panel draws. Plan 8 keeps one to paint an aborted panel while it fades.
#[derive(Clone)]
pub(crate) struct PanelView {
    /// For the header's buttons; they run the same commands the keys do.
    ws: WeakEntity<Workspace>,
    /// The key labels of file, refile and cancel, where the preset binds them.
    keys: [Option<String>; 3],
    editor: Entity<OrgEditor>,
    name: String,
    target: String,
    answers: String,
    refusal: Option<String>,
}

impl PanelView {
    /// The panel's element. A `live` one takes keys and answers to `capture-panel`; the other only fades.
    pub(crate) fn element(&self, p: crate::theme::Palette, live: bool) -> Div {
        let root = if live {
            div().key_context(en_ext::CAPTURE_PANEL).debug_selector(|| "capture-panel".to_string())
        } else {
            div().debug_selector(|| "capture-closing".to_string())
        };
        root.w_full()
            .h(px(220.))
            .flex_none()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(p.border)
            .child(
                div()
                    .debug_selector(|| "capture-header".to_string())
                    .px_3()
                    .py_1()
                    .flex()
                    .items_center()
                    .gap_3()
                    .bg(p.bg_alt)
                    .child(format!("Capture: {}", self.name))
                    .child(div().debug_selector(|| "capture-target".to_string()).text_color(p.muted).child(self.target.clone()))
                    .children((!self.answers.is_empty()).then(|| div().text_color(p.muted).child(self.answers.clone())))
                    .children(self.refusal.clone().map(|m| div().text_color(p.fg).child(m)))
                    .child(div().flex_1())
                    .children(live.then(|| self.buttons(p))),
            )
            .child(div().debug_selector(|| "capture-editor".to_string()).flex_1().min_h_0().child(self.editor.clone()))
    }
}

impl PanelView {
    /// What the keys do, in sight: Refile, Cancel and (filled) File it, each with its key.
    fn buttons(&self, p: crate::theme::Palette) -> Div {
        let button = |sel: &'static str, label: &'static str, cmd: &'static str, key: &Option<String>, primary: bool| {
            let ws = self.ws.clone();
            let (fill, hover) = if primary { (p.accent, p.accent.opacity(0.85)) } else { (p.bg, p.track) };
            div()
                .id(sel)
                .debug_selector(move || sel.to_string())
                .h(px(24.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(6.))
                .rounded(px(6.))
                .border_1()
                .border_color(if primary { p.accent } else { p.border })
                .bg(fill)
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if primary { p.bg } else { p.fg })
                .cursor_pointer()
                .hover(move |d| d.bg(hover))
                .child(label)
                .children(key.clone().map(|k| div().font_family(p.ui_mono_font).text_size(px(10.5)).opacity(0.7).child(k)))
                .on_click(move |_, window, cx| {
                    ws.update(cx, |w, cx| {
                        let _ = w.run_command(cmd, window, cx);
                    })
                    .ok();
                })
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(button("capture-refile", "Refile\u{2026}", "capture::refile", &self.keys[1], false))
            .child(button("capture-cancel", "Cancel", "capture::abort", &self.keys[2], false))
            .child(button("capture-file", "File it", "capture::finalize", &self.keys[0], true))
    }
}

impl EventEmitter<MotionEvent> for Workspace {}

/// The placement a template asks for.
pub(crate) fn place_of(t: &CaptureTemplate) -> org_core::Place {
    use org_core::{EntryKind, Target};
    org_core::Place {
        target: match &t.target {
            TargetSpec::File { .. } => Target::File,
            TargetSpec::Headline { headline, .. } => Target::Headline(headline.clone()),
            TargetSpec::Olp { path, .. } => Target::Olp(path.clone()),
            TargetSpec::Datetree { .. } => Target::Datetree,
            TargetSpec::Head { pattern, head } => Target::Head { file_pattern: pattern.clone(), head: head.clone() },
        },
        kind: match t.entry.as_str() {
            "item" => EntryKind::Item,
            "checkitem" => EntryKind::CheckItem,
            "plain" => EntryKind::Plain,
            _ => EntryKind::Entry,
        },
        prepend: t.prepend,
        empty_lines_before: t.empty_lines_before,
        empty_lines_after: t.empty_lines_after,
    }
}
