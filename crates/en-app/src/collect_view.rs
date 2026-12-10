//! The `*Collect: <prompt>*` tab (Task 12c-2): the minibuffer's matches as a list; a click or Enter on a row
//! runs its first embark action.
use crate::completing::Candidate;
use crate::embark;
use crate::workspace::Workspace;
use gpui_kit::*;

pub struct CollectView {
    ws: WeakEntity<Workspace>,
    title: SharedString,
    rows: Vec<Candidate>,
    selected: usize,
    pub focus: FocusHandle,
}

impl CollectView {
    pub fn new(ws: WeakEntity<Workspace>, prompt: &str, rows: Vec<Candidate>, cx: &mut Context<Self>) -> Self {
        CollectView {
            ws,
            title: format!("*Collect: {}*", prompt.trim()).into(),
            rows,
            selected: 0,
            focus: cx.focus_handle(),
        }
    }

    pub fn rows(&self) -> &[Candidate] {
        &self.rows
    }

    pub fn title(&self) -> SharedString {
        self.title.clone()
    }

    /// Runs the first action of row `ix`.
    pub fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = self.rows.get(ix).cloned() else { return };
        self.selected = ix;
        let Some(first) = embark::actions(&c.payload).first().map(|a| a.id) else { return };
        if let Some(ws) = self.ws.upgrade() {
            // Deferred: the workspace may be mid-update when a key reaches us.
            window.defer(cx, move |window, cx| {
                ws.update(cx, |w, cx| {
                    if let Err(e) = embark::run_action(first, &c, w, window, cx) {
                        w.message(e, cx);
                    }
                });
            });
        }
        cx.notify();
    }
}

impl Render for CollectView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = match self.ws.upgrade() {
            Some(w) => w.read(cx).palette(),
            None => return div().into_any_element(),
        };
        let rows: Vec<AnyElement> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, c)| {
                div()
                    .id(("collect-row", i))
                    .px_3()
                    .py_1()
                    .flex()
                    .gap_3()
                    .bg(if i == self.selected { p.selection } else { p.bg })
                    .text_color(p.fg)
                    .on_click(cx.listener(move |t, _, window, cx| t.activate(i, window, cx)))
                    .child(div().flex_1().child(c.text.clone()))
                    .children(c.annotation.clone().map(|a| div().text_color(p.muted).child(a)))
                    .into_any_element()
            })
            .collect();
        let n = self.rows.len();
        div()
            .id("collect-view")
            .size_full()
            .bg(p.bg)
            .track_focus(&self.focus)
            .key_context("CollectView")
            .on_key_down(cx.listener(move |t, ev: &KeyDownEvent, window, cx| {
                match ev.keystroke.key.as_str() {
                    "down" if t.selected + 1 < n => t.selected += 1,
                    "up" if t.selected > 0 => t.selected -= 1,
                    "enter" => t.activate(t.selected, window, cx),
                    _ => return,
                }
                cx.notify();
            }))
            .overflow_y_scroll()
            .children(rows)
            .into_any_element()
    }
}
