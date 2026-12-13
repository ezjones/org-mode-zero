//! The minibuffer view (Task 12b-1): a prompt line with an Input and a vertico-style candidate list.
use crate::commands::mb as act;
use crate::completing::{Accepted, Candidate, Hook, Request, Source};
use crate::embark::{self, Action};
use crate::mb_motion::{note, Cascade, Glide};
use crate::motion::tokens::{DROP_PX, FAST, FLASH_ALPHA, ROW_RISE_PX};
use crate::motion::{fx, Level, Motion};
use crate::theme::Palette;
use crate::workspace::Workspace;
use en_search::completion::{Accept, Cand, Completion, Group, SYNC_MAX, Visible};
use en_search::orderless::Mark;
use en_search::sort::{History, SortMode};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// The selection must rest this long before the request's preview hook runs.
pub const PREVIEW_MS: u64 = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MbRow {
    Header(String),
    Cand { text: String, annotation: Option<String>, selected: bool, marks: Vec<Mark> },
}

#[derive(Debug, Clone, Copy)]
enum RowClick {
    Match(usize),
    Narrow(char),
}

pub struct Minibuffer {
    ws: WeakEntity<Workspace>,
    input: Entity<InputState>,
    comp: Completion,
    /// The request's candidates, flattened in the order of `comp.cands()`.
    flat: Vec<Candidate>,
    prompt: String,
    history_key: &'static str,
    history: History,
    mode: SortMode,
    require_match: bool,
    rows: usize,
    reverse: bool,
    depth: usize,
    refresh: Option<Rc<dyn Fn(&str) -> Option<Vec<Source>>>>,
    restore: Option<Hook<()>>,
    /// Bumped when `refresh` replaces the candidates: an answer computed for older ones is dropped.
    epoch: usize,
    dir_enter: bool,
    backspace: Option<Rc<dyn Fn(&str) -> Option<String>>>,
    preview: Option<Hook<Option<Candidate>>>,
    preview_task: Option<Task<()>>,
    hint_fn: Option<crate::completing::HintFn>,
    validate: Option<crate::completing::ValidateFn>,
    /// The last answer `validate` refused; cleared by the next change.
    error: Option<String>,
    win: AnyWindowHandle,
    accept: Hook<Accepted>,
    /// The Input's text the completion was last set from.
    last_text: String,
    /// The embark popup: the actions and the candidate they act on.
    embark: Option<(Vec<Action>, Candidate)>,
    /// Motion (paint only): this panel's serial, the effect-key ledger, the selection glide, the
    /// cascade and, once closed, whether the chosen row flashes.
    serial: usize,
    fx_keys: Vec<String>,
    glide: Glide,
    cascade: Cascade,
    cascade_pending: bool,
    closing: Option<bool>,
    _sub: Subscription,
}

fn flatten(sources: Vec<Source>) -> (Vec<Group>, Vec<Cand>, Vec<Candidate>) {
    let single = sources.len() == 1;
    let mut groups = Vec::new();
    let mut cands = Vec::new();
    let mut flat = Vec::new();
    for (g, s) in sources.into_iter().enumerate() {
        groups.push(Group { name: if single { String::new() } else { s.name.to_string() }, narrow: s.narrow });
        for c in s.candidates {
            cands.push(Cand { text: c.text.clone(), group: g as u16 });
            flat.push(c);
        }
    }
    (groups, cands, flat)
}

impl Minibuffer {
    pub(crate) fn new(
        ws: WeakEntity<Workspace>,
        req: Request,
        history: History,
        rows: usize,
        reverse: bool,
        depth: usize,
        serial: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (groups, cands, flat) = flatten(req.sources);
        let mut comp = Completion::new(groups, Arc::new(cands), req.sort, history.clone(), rows, req.require_match);
        if let Some(i) = req.select {
            comp.select_cand(i as u32);
            comp.filter_now();
        }
        let input = cx.new(|cx| InputState::new(window, cx));
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::Change) {
                this.changed(window, cx);
            }
        });
        let mut mb = Minibuffer {
            ws,
            input,
            comp,
            flat,
            prompt: req.prompt,
            history_key: req.history,
            history,
            mode: req.sort,
            require_match: req.require_match,
            rows,
            reverse,
            depth,
            refresh: req.refresh,
            restore: req.restore,
            epoch: 0,
            dir_enter: req.dir_enter,
            backspace: req.backspace,
            preview: req.preview,
            preview_task: None,
            hint_fn: req.hint,
            validate: req.validate,
            error: None,
            win: window.window_handle(),
            accept: req.accept,
            last_text: String::new(),
            embark: None,
            serial,
            fx_keys: Vec::new(),
            glide: Glide::default(),
            cascade: Cascade::default(),
            cascade_pending: true,
            closing: None,
            _sub: sub,
        };
        if !req.initial.is_empty() {
            let initial = req.initial;
            mb.input.update(cx, |s, cx| s.set_value(initial, window, cx));
            mb.changed(window, cx);
        }
        mb.input.update(cx, |s, cx| s.focus(window, cx));
        mb.schedule_preview(cx);
        mb
    }

    /// This minibuffer's serial: the key of its effects.
    pub fn serial(&self) -> usize {
        self.serial
    }

    /// Keys of the effects this minibuffer started (each once).
    pub fn motion_keys(&self) -> Vec<String> {
        self.fx_keys.clone()
    }

    /// (visible index, delay ms) of each row that cascaded in.
    pub fn cascade_delays(&self) -> Vec<(usize, u64)> {
        self.cascade.delays()
    }

    /// The glide's target, in drawn rows from the top.
    pub fn glide_target(&self) -> f32 {
        self.glide.target()
    }

    /// Marks the panel closed: it keeps painting for `FAST` (the workspace holds it) while the chosen
    /// row flashes. The caller has already acted; this only starts the drawing.
    fn begin_close(&mut self, flash: bool, cx: &mut Context<Self>) {
        self.closing = Some(flash);
        if flash && Motion::level(cx) != Level::Off {
            note(&mut self.fx_keys, format!("mb-flash:{}", self.serial));
        }
        cx.notify();
    }

    /// The live line after the prompt: the last error, else the request's hint for the input.
    pub fn hint(&self, cx: &App) -> Option<String> {
        if let Some(e) = &self.error {
            return Some(e.clone());
        }
        let f = self.hint_fn.as_ref()?;
        let w = self.ws.upgrade()?;
        f(&self.input_text(cx), w.read(cx))
    }

    /// Puts the keyboard focus back on the prompt's Input.
    pub fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.focus(window, cx));
    }

    pub(crate) fn history_key(&self) -> &'static str {
        self.history_key
    }

    /// Marks the minibuffer closed for an external abort and hands back its `restore` hook.
    pub(crate) fn take_abort(&mut self, cx: &mut Context<Self>) -> Option<Hook<()>> {
        self.preview_task = None;
        self.closing = Some(false);
        cx.notify();
        self.restore.take()
    }

    /// Keeps keyboard focus on the prompt input when the minibuffer is clicked so Workspace's
    /// `track_focus` cannot steal it.
    fn keep_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_some() {
            return;
        }
        cx.stop_propagation();
        if !self.input.read(cx).focus_handle(cx).is_focused(window) {
            self.focus_input(window, cx);
        }
    }

    /// Selects and activates the clicked candidate row (or narrows on a `<` help row).
    fn click_row(&mut self, action: RowClick, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_some() {
            return;
        }
        if self.embark.take().is_some() {
            cx.notify();
        }
        match action {
            RowClick::Narrow(k) => self.set_text(format!("{k} "), window, cx),
            RowClick::Match(m) => {
                self.comp.select_match(m);
                self.accept_selected(window, cx);
            }
        }
    }

    /// The count label, a space, the prompt.
    pub fn prompt_line(&self) -> String {
        let outer = if self.depth > 1 { format!("[{}] ", self.depth) } else { String::new() };
        format!("{outer}{} {}", self.comp.count_label(), self.prompt)
    }

    pub fn input_text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Rows top to bottom as drawn.
    pub fn drawn_rows(&self) -> Vec<MbRow> {
        self.render_rows().into_iter().map(|(r, _)| r).collect()
    }

    fn render_rows(&self) -> Vec<(MbRow, Option<RowClick>)> {
        if self.comp.showing_narrow_help() {
            return self
                .comp
                .narrow_keys()
                .into_iter()
                .map(|(k, name)| {
                    (
                        MbRow::Cand { text: format!("{k} {name}"), annotation: None, selected: false, marks: Vec::new() },
                        Some(RowClick::Narrow(k)),
                    )
                })
                .collect();
        }
        let cands = self.comp.cands();
        self.comp
            .visible(self.reverse)
            .into_iter()
            .map(|v| match v {
                Visible::Header(h) => (MbRow::Header(h), None),
                Visible::Row { m, selected } => {
                    let mat = &self.comp.matches()[m];
                    let i = mat.index as usize;
                    (
                        MbRow::Cand {
                            text: cands[i].text.clone(),
                            annotation: self.flat[i].annotation.clone(),
                            selected,
                            marks: mat.marks.clone(),
                        },
                        Some(RowClick::Match(m)),
                    )
                }
            })
            .collect()
    }

    /// Whether the embark popup is showing.
    pub fn embark_open(&self) -> bool {
        self.embark.is_some()
    }

    /// The popup's lines: (key, label).
    pub fn embark_rows(&self) -> Vec<(char, &'static str)> {
        self.embark.as_ref().map(|(a, _)| a.iter().map(|x| (x.key, x.label)).collect()).unwrap_or_default()
    }

    fn selected_candidate(&self) -> Option<Candidate> {
        self.comp.selected().and_then(|s| self.comp.matches().get(s)).and_then(|m| self.flat.get(m.index as usize)).cloned()
    }

    /// C-.: lists the actions for the selected candidate (a second press closes the popup).
    fn embark_act(&mut self, cx: &mut Context<Self>) {
        if self.embark.take().is_none()
            && let Some(c) = self.selected_candidate()
        {
            let acts = embark::actions(&c.payload);
            if !acts.is_empty() {
                self.embark = Some((acts, c));
            }
        }
        cx.notify();
    }

    /// While the popup shows, the next printable key picks an action; any other key closes the popup.
    fn embark_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((acts, c)) = self.embark.clone() else { return };
        let k = &ev.keystroke;
        if matches!(k.key.as_str(), "shift" | "control" | "alt" | "platform" | "function") {
            return;
        }
        cx.stop_propagation();
        let plain = !k.modifiers.control && !k.modifiers.alt && !k.modifiers.platform;
        let ch = if plain { k.key_char.as_deref().unwrap_or(&k.key).chars().next().filter(|_| k.key.chars().count() == 1) } else { None };
        self.embark = None;
        cx.notify();
        let Some(act) = ch.and_then(|ch| acts.iter().find(|a| a.key == ch)).map(|a| a.id) else { return };
        self.begin_close(false, cx);
        self.ws
            .update(cx, |w, cx| {
                w.pop_minibuffer(window, cx);
                if let Err(e) = embark::run_action(act, &c, w, window, cx) {
                    w.message(e, cx);
                }
            })
            .ok();
    }

    /// C-,: closes the minibuffer (restoring) and opens a Collect tab with the current matches.
    fn embark_collect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows: Vec<Candidate> =
            self.comp.matches().iter().filter_map(|m| self.flat.get(m.index as usize)).cloned().collect();
        let prompt = self.prompt.clone();
        self.close(None, window, cx);
        self.ws.update(cx, |w, cx| w.open_collect(&prompt, rows, window, cx)).ok();
    }

    /// Restarts the rest timer; when it runs out the preview hook gets the selected candidate (None when
    /// nothing matches).
    fn schedule_preview(&mut self, cx: &mut Context<Self>) {
        self.preview_task = None;
        let Some(hook) = self.preview.clone() else { return };
        self.preview_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(PREVIEW_MS)).await;
            let Some(this) = this.upgrade() else { return };
            let (ws, win, cand) = this.read_with(cx, |t, _| {
                let cand = t.comp.selected().and_then(|s| t.comp.matches().get(s)).and_then(|m| t.flat.get(m.index as usize)).cloned();
                (t.ws.clone(), t.win, cand)
            });
            if let Some(ws) = ws.upgrade() {
                win.update(cx, |_, window, cx| ws.update(cx, |w, cx| hook(cand, w, window, cx))).ok();
            }
        }));
    }

    /// The input changed: refresh the sources when asked to, then filter (on the UI thread for few
    /// candidates, else on a background thread whose stale answers are dropped by generation).
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        if text == self.last_text && self.comp.input() == text {
            return;
        }
        self.last_text = text.clone();
        self.error = None;
        if let Some(f) = self.refresh.clone()
            && let Some(sources) = f(&text)
        {
            let (groups, cands, flat) = flatten(sources);
            self.comp = Completion::new(
                groups,
                Arc::new(cands),
                self.mode,
                self.history.clone(),
                self.rows,
                self.require_match,
            );
            self.flat = flat;
            self.epoch += 1;
        }
        let q = self.comp.set_input(&text);
        if self.comp.input() != text {
            // A narrowing prefix was consumed: the prompt shows only what is left.
            let rest = self.comp.input().to_string();
            self.last_text = rest.clone();
            self.input.update(cx, |s, cx| s.set_value(rest, window, cx));
        }
        if self.comp.cands().len() <= SYNC_MAX {
            self.comp.filter_now();
        } else {
            let cands = self.comp.cands().clone();
            let history = self.history.clone();
            let mode = self.mode;
            let generation = q.generation;
            let epoch = self.epoch;
            cx.spawn(async move |this, cx| {
                let ms = cx.background_spawn(async move { Completion::run(&q, &cands, &history, mode) }).await;
                this.update(cx, |t, cx| {
                    if t.epoch == epoch && t.comp.apply(generation, ms) {
                        t.schedule_preview(cx);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        self.schedule_preview(cx);
        cx.notify();
    }

    /// Sets the Input's text ourselves, then refreshes and refilters (set_value may not raise Change).
    fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.set_value(text, window, cx));
        self.changed(window, cx);
    }

    fn insert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = if self.refresh.is_some() { self.comp.common_prefix() } else { self.comp.insert_text() };
        if let Some(t) = text {
            self.set_text(t, window, cx);
        }
    }

    fn history_prev(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.comp.history_prev() {
            self.set_text(t, window, cx);
        }
    }

    fn history_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.comp.history_next() {
            self.set_text(t, window, cx);
        }
    }

    /// Narrowed with an empty prompt: widen. Otherwise Input deletes a character.
    fn backspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.backspace.clone()
            && let Some(t) = f(self.input.read(cx).value().as_ref())
        {
            self.set_text(t, window, cx);
            return;
        }
        if self.comp.narrowed().is_some() && self.input.read(cx).value().is_empty() && self.comp.widen() {
            self.last_text = String::new();
            self.changed(window, cx);
            cx.notify();
        } else {
            cx.propagate();
        }
    }

    fn mv(&mut self, f: impl FnOnce(&mut Completion), cx: &mut Context<Self>) {
        f(&mut self.comp);
        self.schedule_preview(cx);
        cx.notify();
    }

    fn finish(&mut self, what: Option<Accepted>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = what else { return };
        if let (Accepted::Input(text), Some(check)) = (&a, self.validate.clone())
            && let Some(ws) = self.ws.upgrade()
            && let Err(e) = check(text, ws.read(cx))
        {
            self.error = Some(e.clone());
            ws.update(cx, |w, cx| w.message(e, cx));
            cx.notify();
            return;
        }
        self.close(Some(a), window, cx);
    }

    fn close(&mut self, what: Option<Accepted>, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_some() {
            return; // a second Enter while the flash plays does nothing
        }
        self.begin_close(matches!(what, Some(Accepted::Candidate(_))), cx);
        let (key, accept, restore) = (self.history_key, self.accept.clone(), self.restore.clone());
        self.ws.update(cx, |w, cx| w.finish_minibuffer(key, accept, restore, what, window, cx)).ok();
    }

    fn accept_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dir_enter
            && let Accept::Cand(i) = self.comp.accept()
            && let Some(c) = self.flat.get(i as usize)
            && c.text.ends_with('/')
            && !c.text.ends_with("/./")
            && c.text != "./"
        {
            let t = c.text.clone();
            self.set_text(t, window, cx);
            return;
        }
        let a = match self.comp.accept() {
            Accept::Cand(i) => self.flat.get(i as usize).cloned().map(Accepted::Candidate),
            Accept::Input(s) => Some(Accepted::Input(s)),
            Accept::Nothing => None,
        };
        self.finish(a, window, cx);
    }

    fn accept_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let a = match self.comp.accept_input() {
            Accept::Input(s) => Some(Accepted::Input(s)),
            _ => None,
        };
        self.finish(a, window, cx);
    }

    fn marked(text: &str, marks: &[Mark], p: Palette, window: &Window) -> StyledText {
        let ranges: Vec<(Range<usize>, HighlightStyle)> = marks
            .iter()
            .filter(|m| m.range.end <= text.len() && text.is_char_boundary(m.range.start) && text.is_char_boundary(m.range.end))
            .map(|m| {
                let style = HighlightStyle {
                    color: Some(p.match_colors[m.component as usize % p.match_colors.len()]),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                };
                (m.range.clone(), style)
            })
            .collect();
        StyledText::new(text.to_string()).with_default_highlights(&window.text_style(), ranges)
    }
}

impl Render for Minibuffer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = match self.ws.upgrade() {
            Some(w) => w.read(cx).palette(),
            None => return div().into_any_element(),
        };
        let now = cx.background_executor().now();
        let level = Motion::level(cx);
        let drawn = self.render_rows();
        let selected_at = drawn.iter().position(|(r, _)| matches!(r, MbRow::Cand { selected: true, .. }));
        if self.cascade_pending && !drawn.is_empty() && level != Level::Off {
            self.cascade_pending = false;
            self.cascade.restart(now);
        }
        let cascading = level != Level::Off && self.cascade.active(now);
        // The glide: one quad whose row position follows a spring; rows keep no selection background.
        let glide_on = level != Level::Off && selected_at.is_some();
        if let Some(at) = selected_at.filter(|_| glide_on) {
            if self.glide.retarget(at as f32, level != Level::Full, now, cx) {
                note(&mut self.fx_keys, format!("mb-glide:{}", self.serial));
            }
            if self.glide.advance(now) {
                window.request_animation_frame();
            }
        }
        let line_h = f32::from(window.line_height());
        let glide_quad = glide_on.then(|| {
            div().absolute().left_0().right_0().top(px(self.glide.pos() * line_h)).h(px(line_h)).bg(p.selection)
        });
        let flash_row = if level != Level::Off && self.closing == Some(true) { selected_at } else { None };
        let serial = self.serial;
        let mut idx = 0usize;
        let mut rows: Vec<AnyElement> = Vec::new();
        for (at, (r, click)) in drawn.into_iter().enumerate() {
            match r {
                MbRow::Header(h) => rows.push(div().px_3().text_color(p.muted).font_weight(FontWeight::BOLD).child(h).into_any_element()),
                MbRow::Cand { text, annotation, selected, marks } => {
                    let i = idx;
                    idx += 1;
                    // The text is flex-1 / min-w-0 and truncates first; the annotation is flex-none (truncated
                    // only when it alone is wider than the row), so it always ends at the content's right edge.
                    let row = div()
                        .id(("mb-row", i))
                        .px_3()
                        .cursor_pointer()
                        .bg(if selected && !glide_on { p.selection } else if glide_on { gpui_kit::transparent_black() } else { p.bg_alt })
                        .when(!selected, |d| d.hover(move |s| s.bg(p.border)))
                        .text_color(p.fg)
                        .on_mouse_down(MouseButton::Left, cx.listener(|t, _, window, cx| t.keep_focus(window, cx)))
                        .when_some(click, |d, action| d.on_click(cx.listener(move |t, _, window, cx| t.click_row(action, window, cx))))
                        .child(
                            div()
                                .debug_selector(move || format!("mb-content-{i}"))
                                .w_full()
                                .flex()
                                .gap_3()
                                .child(
                                    div()
                                        .debug_selector(move || format!("mb-text-{i}"))
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .child(Minibuffer::marked(&text, &marks, p, window)),
                                )
                                .children(annotation.map(|a| {
                                    div()
                                        .debug_selector(move || format!("mb-annotation-{i}"))
                                        .flex_initial()
                                        .min_w_0()
                                        .max_w_full()
                                        .overflow_hidden()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_color(p.muted)
                                        .child(a)
                                })),
                        );
                    let mut el = row.into_any_element();
                    if flash_row == Some(at) {
                        let accent = Hsla { a: FLASH_ALPHA, ..p.accent };
                        el = fx::flash(el, SharedString::from(format!("mb-flash:{serial}")), accent, cx);
                    }
                    if cascading {
                        let delay = self.cascade.row_started(i);
                        let epoch = self.cascade.epoch();
                        el = fx::rise_in(el, SharedString::from(format!("mb-row:{serial}:{epoch}:{i}")), ROW_RISE_PX, delay, cx);
                        note(&mut self.fx_keys, format!("mb-row:{serial}:{epoch}:{i}"));
                    }
                    rows.push(el);
                }
            }
        }
        let popup = self.embark.as_ref().map(|(acts, _)| {
            div()
                .debug_selector(|| "embark-popup".to_string())
                .px_3()
                .py_1()
                .bg(p.bg_alt)
                .border_t_1()
                .border_color(p.border)
                .children(acts.iter().map(|a| {
                    div().flex().gap_3().child(div().text_color(p.accent).font_weight(FontWeight::BOLD).child(a.key.to_string())).child(a.label)
                }))
        });
        let prompt = div()
            .px_3()
            .flex()
            .items_center()
            .child(div().flex_none().text_color(p.muted).child(self.prompt_line()))
            .child(div().flex_1().child(Input::new(&self.input).appearance(false).bordered(false).focus_bordered(false)))
            .children(self.hint(cx).map(|h| div().flex_none().pl_3().text_color(p.muted).child(h)))
            .child(
                div()
                    .id(("mb-close", self.serial))
                    .debug_selector(|| "mb-close".to_string())
                    .flex_none()
                    .ml_2()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(18.))
                    .rounded(px(3.))
                    .cursor_pointer()
                    .text_color(p.muted)
                    .hover(move |s| s.bg(p.border).text_color(p.fg))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|t, _, window, cx| t.close(None, window, cx)))
                    .child(gpui_kit::component::Icon::new(gpui_kit::component::IconName::Close).size(px(11.))),
            );
        let reverse = self.reverse;
        let list = div().relative().flex().flex_col().children(glide_quad).children(rows);
        let (above, below) = if reverse { (Some(list), None) } else { (None, Some(list)) };
        let panel = div()
            .id(("mb-panel", self.serial))
            .debug_selector(|| "minibuffer".to_string())
            .key_context("Minibuffer")
            .on_mouse_down(MouseButton::Left, cx.listener(|t, _, window, cx| t.keep_focus(window, cx)))
            .on_action(cx.listener(move |t, _: &act::Next, _, cx| t.mv(|c| if reverse { c.prev() } else { c.next() }, cx)))
            .on_action(cx.listener(move |t, _: &act::Prev, _, cx| t.mv(|c| if reverse { c.next() } else { c.prev() }, cx)))
            .on_action(cx.listener(move |t, _: &act::PageDown, _, cx| {
                t.mv(|c| if reverse { c.page_up() } else { c.page_down() }, cx)
            }))
            .on_action(cx.listener(move |t, _: &act::PageUp, _, cx| {
                t.mv(|c| if reverse { c.page_down() } else { c.page_up() }, cx)
            }))
            .on_action(cx.listener(|t, _: &act::First, _, cx| t.mv(|c| c.first(), cx)))
            .on_action(cx.listener(|t, _: &act::Last, _, cx| t.mv(|c| c.last(), cx)))
            .on_action(cx.listener(|t, _: &act::Accept, window, cx| t.accept_selected(window, cx)))
            .on_action(cx.listener(|t, _: &act::AcceptInput, window, cx| t.accept_typed(window, cx)))
            .on_action(cx.listener(|t, _: &act::Quit, window, cx| {
                if t.embark.take().is_some() {
                    cx.notify();
                } else {
                    t.close(None, window, cx);
                }
            }))
            .on_action(cx.listener(|t, _: &act::EmbarkAct, _, cx| t.embark_act(cx)))
            .on_action(cx.listener(|t, _: &act::EmbarkCollect, window, cx| t.embark_collect(window, cx)))
            .capture_key_down(cx.listener(|t, ev: &KeyDownEvent, window, cx| t.embark_key(ev, window, cx)))
            .on_action(cx.listener(|t, _: &act::Insert, window, cx| t.insert(window, cx)))
            .on_action(cx.listener(|t, _: &act::HistoryPrev, window, cx| t.history_prev(window, cx)))
            .on_action(cx.listener(|t, _: &act::HistoryNext, window, cx| t.history_next(window, cx)))
            .on_action(cx.listener(|t, _: &act::Backspace, window, cx| t.backspace(window, cx)))
            .w_full()
            .flex()
            .flex_col()
            .bg(p.bg_alt)
            .text_color(p.fg)
            .children(above)
            .children(popup)
            .child(prompt)
            .children(below);
        let closing = self.closing.is_some() && level == Level::Full;
        let panel = if closing {
            panel
                .with_animation(("mb-fade-out", self.serial), Animation::new(Duration::from_millis(FAST)), |d, t| d.opacity(1.0 - t))
                .into_any_element()
        } else {
            panel.into_any_element()
        };
        if level != Level::Off {
            note(&mut self.fx_keys, format!("mb:{}", self.serial));
        }
        fx::drop_in(panel, SharedString::from(format!("mb:{}", self.serial)), DROP_PX, cx)
    }
}
