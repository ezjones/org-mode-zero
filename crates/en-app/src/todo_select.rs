//! The TODO fast-selection popup (plan 4, Task 18b): Org's `org-fast-todo-selection`. It sits below the editor
//! like the find bar; a typed key picks its keyword, `todo::clear` (Space) clears and `todo::cancel` closes.
use crate::commands::todo as act;
use crate::workspace::Workspace;
use en_editor::OrgEditor;
use gpui_kit::*;
use org_core::{FileSettings, TodoHow};

pub struct TodoSelect {
    ws: WeakEntity<Workspace>,
    editor: Entity<OrgEditor>,
    heading: usize,
    /// `(key, keyword)` of the active keywords, then of the done ones.
    active: Vec<(Option<char>, String)>,
    done: Vec<(Option<char>, String)>,
    focus: FocusHandle,
}

fn cell((k, name): &(Option<char>, String)) -> String {
    format!("[{}] {name}", k.unwrap_or(' '))
}

impl TodoSelect {
    pub(crate) fn new(
        ws: WeakEntity<Workspace>,
        editor: Entity<OrgEditor>,
        heading: usize,
        settings: &FileSettings,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mut active, mut done) = (Vec::new(), Vec::new());
        for seq in &settings.todo {
            for k in &seq.keywords {
                let item = (k.key, k.name.clone());
                if seq.done.contains(&k.name) { done.push(item) } else { active.push(item) }
            }
        }
        TodoSelect { ws, editor, heading, active, done, focus: cx.focus_handle() }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The popup's lines: the active keywords, the done ones, then `[SPC] none`.
    pub fn lines(&self) -> Vec<String> {
        let join = |v: &[(Option<char>, String)]| v.iter().map(cell).collect::<Vec<_>>().join("  ");
        let mut out: Vec<String> = [&self.active, &self.done].into_iter().filter(|v| !v.is_empty()).map(|v| join(v)).collect();
        out.push("[SPC] none".to_string());
        out
    }

    fn pick(&mut self, to: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ws) = self.ws.upgrade() else { return };
        let (ed, heading) = (self.editor.clone(), self.heading);
        ws.update(cx, |w, cx| {
            if w.close_todo_select(&ed, window, cx) {
                crate::todo_ui::apply(w, &ed, heading, TodoHow::To(to), window, cx);
            }
        });
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ed = self.editor.clone();
        if let Some(ws) = self.ws.upgrade() {
            ws.update(cx, |w, cx| {
                w.close_todo_select(&ed, window, cx);
            });
        }
    }

    fn key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = ev.keystroke.modifiers;
        if m.control || m.alt || m.platform || m.function {
            return;
        }
        let Some(c) = ev.keystroke.key_char.as_deref().and_then(|s| s.chars().next()) else { return };
        let hit = self.active.iter().chain(&self.done).find(|(k, _)| *k == Some(c)).map(|(_, n)| n.clone());
        if let Some(name) = hit {
            cx.stop_propagation();
            self.pick(Some(name), window, cx);
        }
    }
}

impl Render for TodoSelect {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(p) = self.ws.upgrade().map(|w| w.read(cx).palette()) else { return div().into_any_element() };
        div()
            .debug_selector(|| "todo-select".to_string())
            .key_context("TodoSelect")
            .track_focus(&self.focus)
            .on_action(cx.listener(|t, _: &act::Clear, window, cx| t.pick(None, window, cx)))
            .on_action(cx.listener(|t, _: &act::Cancel, window, cx| t.cancel(window, cx)))
            .on_key_down(cx.listener(|t, ev: &KeyDownEvent, window, cx| t.key(ev, window, cx)))
            .w_full()
            .flex_none()
            .px_3()
            .py_1()
            .bg(p.bg_alt)
            .text_color(p.fg)
            .border_t_1()
            .border_color(p.border)
            .children(self.lines().into_iter().map(|l| div().child(l)))
            .into_any_element()
    }
}
