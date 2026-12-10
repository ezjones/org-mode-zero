//! TODO commands (plan 4, Task 18a): `org-todo`, the Shift arrows and the Ctrl+Shift arrows run here.
//! The editor emits `EditorEvent::Todo`; the text change is an op applied with `EditKind::Op`, so one
//! command is one undo step.
use crate::workspace::Workspace;
use chrono::{Datelike, Timelike};
use en_editor::{EditKind, OrgEditor};
use gpui_kit::*;
use crate::completing::{Accepted, Request};
use org_core::{log_plan, repeat_message, next_todo, parse_todo_spec, set_todo, set_todo_line, LogWhat, SeqKind, Stamp, TodoHow};
use std::rc::Rc;

/// The local time as a `Stamp` (the default clock).
pub fn now() -> Stamp {
    let t = chrono::Local::now();
    Stamp {
        year: t.year(),
        month: t.month() as u8,
        day: t.day() as u8,
        weekday: t.weekday().num_days_from_monday() as u8,
        hour: t.hour() as u8,
        minute: t.minute() as u8,
    }
}

const GONE: &str = "The outline changed; nothing was changed";

/// What a prompt keeps of its editor: the file and its buffer, never the view (focus may move, a view may close).
pub(crate) struct Held {
    path: Option<std::path::PathBuf>,
    buffer: WeakEntity<en_editor::Buffer>,
}

impl Held {
    pub(crate) fn of(editor: &Entity<OrgEditor>, cx: &App) -> Self {
        let e = editor.read(cx);
        Held { path: e.path(cx).cloned(), buffer: e.buffer().downgrade() }
    }

    /// The view to apply through now; `None` when the file no longer shows that buffer.
    pub(crate) fn view(&self, ws: &Workspace, cx: &App) -> Option<Entity<OrgEditor>> {
        ws.view_of_buffer(self.path.as_ref()?, &self.buffer, cx)
    }
}

/// Change the TODO state of heading `heading` of `editor` as `how` says. A plain cycle in a file with fast keys
/// opens the selection popup instead; its pick continues through `apply` as `To(..)`.
pub(crate) fn run(ws: &mut Workspace, editor: &Entity<OrgEditor>, heading: usize, how: TodoHow, cx: &mut Context<Workspace>) {
    let doc = editor.read(cx).document(cx).clone();
    let editor = editor.clone();
    if matches!(how, TodoHow::Cycle { .. }) && doc.settings.has_fast_keys() {
        return ws.later(cx, move |w, window, cx| w.open_todo_select(editor, heading, window, cx));
    }
    let needs_note = next_todo(&doc, heading, &how)
        .map(|to| matches!(log_plan(&doc, heading, to.as_deref(), &how).entry, Some((_, LogWhat::Note))))
        .unwrap_or(false);
    if needs_note {
        return ws.later(cx, move |w, window, cx| apply(w, &editor, heading, how, window, cx));
    }
    finish(ws, &editor, heading, how, None, cx);
}

/// Like `run` for a state already chosen (`how` is `To(..)`, `Right`, ...): asks for the note when the log entry
/// needs one, then changes the state.
pub(crate) fn apply(ws: &mut Workspace, editor: &Entity<OrgEditor>, heading: usize, how: TodoHow, window: &mut Window, cx: &mut Context<Workspace>) {
    let doc = editor.read(cx).document(cx).clone();
    let to = match next_todo(&doc, heading, &how) {
        Ok(to) => to,
        Err(e) => return ws.message(e.text(), cx),
    };
    if !matches!(log_plan(&doc, heading, to.as_deref(), &how).entry, Some((_, LogWhat::Note))) {
        { finish(ws, editor, heading, how, None, cx); return; }
    }
    // Nothing changes before the note is given; `C-g` applies the change without the entry.
    let (held, held2, how2) = (Held::of(editor, cx), Held::of(editor, cx), how.clone());
    let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let Accepted::Input(text) = a else { return };
        let Some(ed) = held.view(w, cx) else { return w.message(GONE, cx) };
        finish(w, &ed, heading, how.clone(), Some(text), cx);
    });
    let mut req = Request::new("Note: ", "todo-note", Vec::new(), accept);
    req.require_match = false;
    req.restore = Some(Rc::new(move |_, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let Some(ed) = held2.view(w, cx) else { return w.message(GONE, cx) };
        finish(w, &ed, heading, how2.clone(), None, cx);
    }));
    ws.completing_read(req, window, cx);
}

/// Steps 4 to 6: `set_todo`, applied as one undoable op, then the messages.
pub(crate) fn finish(ws: &mut Workspace, editor: &Entity<OrgEditor>, heading: usize, how: TodoHow, note: Option<String>, cx: &mut Context<Workspace>) -> bool {
    let now = ws.now();
    let doc = editor.read(cx).document(cx).clone();
    let to = match next_todo(&doc, heading, &how) {
        Ok(to) => to,
        Err(e) => { ws.message(e.text(), cx); return false; }
    };
    let r = match set_todo(&doc, heading, to.as_deref(), &how, &now, note.as_deref()) {
        Ok(r) => r,
        Err(e) => { ws.message(e.text(), cx); return false; }
    };
    let was_done = doc.outline.headlines[heading].keyword.as_ref().is_some_and(|k| doc.settings.is_done(&doc.text[k.clone()]));
    let file = editor.read(cx).path(cx).cloned().unwrap_or_default();
    let events = en_editor::todo_events(&doc, heading, to.as_deref(), &r.splices, file);
    if !editor.update(cx, |e, cx| e.apply_op(r, events, cx)) {
        return false;
    }
    echo_after(ws, &doc, heading, &how, to.as_deref(), was_done, &now, cx);
    true
}

/// Org's echoes after a state change: `Keyword-Set` for the set cycles, `Entry repeats: ...` for a task that
/// repeats. `doc` is the document the change was computed from; `set_todo` applied the repeater shift.
#[allow(clippy::too_many_arguments)]
pub(crate) fn echo_after(ws: &mut Workspace, doc: &org_core::Document, heading: usize, how: &TodoHow, to: Option<&str>, was_done: bool, now: &Stamp, cx: &mut Context<Workspace>) {
    let settings = &doc.settings;
    if let Some(w) = to {
        if matches!(how, TodoHow::NextSet | TodoHow::PrevSet) {
            if let Some(i) = settings.todo.iter().position(|s| s.keywords.iter().any(|k| k.name == w)) {
                let names: Vec<&str> = settings.todo[i].keywords.iter().map(|k| k.name.as_str()).collect();
                ws.message(format!("Keyword-Set {}/{}: {}", i + 1, settings.todo.len(), names.join(" ")), cx);
            }
        } else if settings.is_done(w) {
            // Org's echo for a task that repeats (`Entry repeats: SCHEDULED: <...> `); set_todo applied the shift.
            if let Some(m) = repeat_message(doc, heading, now).filter(|_| !was_done) {
                ws.message(m, cx);
            }
        }
    }
}

/// The value of the first `#+TODO:`, `#+SEQ_TODO:` or `#+TYP_TODO:` line outside blocks.
fn first_todo_value(text: &str) -> Option<String> {
    let mut in_block = false;
    for line in text.trim_start_matches('\u{FEFF}').lines() {
        let t = line.trim_start_matches([' ', '\t']);
        let lower = t.to_ascii_lowercase();
        if in_block {
            in_block = !lower.starts_with("#+end_");
        } else if lower.starts_with("#+begin_") {
            in_block = true;
        } else if let Some((key, value)) = t.strip_prefix("#+").and_then(|r| r.split_once(':')) {
            if matches!(key.to_ascii_uppercase().as_str(), "TODO" | "SEQ_TODO" | "TYP_TODO") {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

/// `set-file-todo-keywords`: prompts for the file's `#+TODO` value and applies it as one undoable op.
pub(crate) fn edit_keywords(ws: &mut Workspace, editor: &Entity<OrgEditor>, cx: &mut Context<Workspace>) {
    let editor = editor.clone();
    ws.later(cx, move |w, window, cx| {
        let initial = first_todo_value(editor.read(cx).text(cx)).unwrap_or_else(|| w.settings().todo_keywords.clone());
        let held = Held::of(&editor, cx);
        let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
            let Accepted::Input(text) = a else { return };
            let Some(ed) = held.view(w, cx) else { return w.message(GONE, cx) };
            if let Err(e) = parse_todo_spec(text.trim(), SeqKind::Sequence) {
                return w.message(format!("Invalid TODO keywords: {e}"), cx);
            }
            let doc = ed.read(cx).document(cx).clone();
            match set_todo_line(&doc, &text) {
                Ok(r) => {
                    ed.update(cx, |e, cx| e.apply(r.splices, r.caret, EditKind::Op, cx));
                }
                Err(e) => w.message(format!("Invalid TODO keywords: {e:?}"), cx),
            }
        });
        let mut req = Request::new("File TODO keywords: ", "todo-keywords", Vec::new(), accept);
        req.require_match = false;
        req.initial = initial;
        w.completing_read(req, window, cx);
    });
}
