//! The find bar (plan 4, Task 13b): our own isearch at the bottom of the editor pane.
//!
//! The bar's element is a sibling of the editor's, never inside its `OrgEditor` key context, so an editor key the
//! `Input` does not bind cannot edit the document while a query is typed.
use crate::commands::find as act;
use crate::workspace::Workspace;
use en_editor::{FindStatus, OrgEditor};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;

/// The count as `isearch-lazy-count` shows it: `3/17`; `0/0` when nothing matches; empty for an empty query.
pub fn count_label(query: &str, st: &FindStatus) -> String {
    if query.is_empty() {
        return String::new();
    }
    match st.current {
        Some(c) => format!("{c}/{}", st.total),
        None => format!("0/{}", st.total),
    }
}

/// The query a selection seeds: a non-empty selection inside one line.
pub fn seed(selected: &str) -> Option<String> {
    (!selected.is_empty() && !selected.contains(['\n', '\r'])).then(|| selected.to_string())
}

pub struct FindBar {
    ws: WeakEntity<Workspace>,
    editor: Entity<OrgEditor>,
    input: Entity<InputState>,
    forward: bool,
    query: String,
    status: FindStatus,
    wrapped: bool,
    _sub: Subscription,
}

impl FindBar {
    pub(crate) fn new(
        ws: WeakEntity<Workspace>,
        editor: Entity<OrgEditor>,
        forward: bool,
        seed: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                this.changed(cx);
            }
        });
        let mut bar = FindBar {
            ws,
            editor,
            input,
            forward,
            query: String::new(),
            status: FindStatus { current: None, total: 0, wrapped: false, failing: false },
            wrapped: false,
            _sub: sub,
        };
        if let Some(s) = seed {
            bar.set_query(s, window, cx);
        }
        bar.input.update(cx, |s, cx| s.focus(window, cx));
        bar
    }

    /// The editor this bar searches.
    pub fn editor(&self) -> &Entity<OrgEditor> {
        &self.editor
    }

    /// The query typed so far.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The prompt: `I-search: `, with `Failing ` or `Wrapped ` in front.
    pub fn label(&self) -> String {
        let state = if self.status.failing {
            "Failing "
        } else if self.wrapped {
            "Wrapped "
        } else {
            ""
        };
        format!("{state}I-search{}: ", if self.forward { "" } else { " backward" })
    }

    /// The lazy count, `3/17`.
    pub fn count_text(&self) -> String {
        count_label(&self.query, &self.status)
    }

    fn set_query(&mut self, q: String, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.set_value(q, window, cx));
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        let q = self.input.read(cx).value().to_string();
        if q == self.query {
            return;
        }
        self.query = q.clone();
        self.wrapped = false;
        self.status = self.editor.update(cx, |e, cx| e.find_update(&q, cx));
        cx.notify();
    }

    pub(crate) fn step_from_outside(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.focus(window, cx));
        self.step(forward, window, cx);
    }

    fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.forward = forward;
        if self.query.is_empty() {
            let last = self.ws.upgrade().map(|w| w.read(cx).last_find().to_string()).unwrap_or_default();
            if !last.is_empty() {
                self.set_query(last, window, cx);
                return;
            }
        }
        self.status = self.editor.update(cx, |e, cx| e.find_step(forward, cx));
        self.wrapped = self.status.wrapped;
        cx.notify();
    }

    fn close(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (q, ed) = (self.query.clone(), self.editor.clone());
        if let Some(ws) = self.ws.upgrade() {
            ws.update(cx, |w, cx| w.close_find(&ed, &q, accept, window, cx));
        }
    }
}

/// The bar's look, shared with its ghost.
fn frame(p: crate::theme::Palette) -> Div {
    div().w_full().flex_none().px_3().flex().items_center().bg(p.bg_alt).text_color(p.fg).border_t_1().border_color(p.border)
}

/// A closed find bar as it fades: its prompt and count only (never the query, which may be file text).
pub(crate) fn ghost_el(label: SharedString, count: Vec<SharedString>, p: crate::theme::Palette) -> Div {
    frame(p).text_color(p.muted).child(div().flex_1().child(label)).children(count)
}

impl Render for FindBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(p) = self.ws.upgrade().map(|w| w.read(cx).palette()) else { return div().into_any_element() };
        frame(p)
            .debug_selector(|| "find-bar".to_string())
            .key_context("FindBar")
            .on_action(cx.listener(|t, _: &act::Next, window, cx| t.step(true, window, cx)))
            .on_action(cx.listener(|t, _: &act::Prev, window, cx| t.step(false, window, cx)))
            .on_action(cx.listener(|t, _: &act::Accept, window, cx| t.close(true, window, cx)))
            .on_action(cx.listener(|t, _: &act::Cancel, window, cx| t.close(false, window, cx)))
            .child(div().flex_none().text_color(if self.status.failing { p.org.priority.fg } else { p.muted }).child(self.label()))
            .child(div().flex_1().child(Input::new(&self.input).appearance(false).bordered(false).focus_bordered(false)))
            .child(div().flex_none().text_color(p.muted).child(self.count_text()))
            .into_any_element()
    }
}
