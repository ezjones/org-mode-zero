//! The date, priority and table-size prompts (plan 6, Task 11). The editor asks with `AskDate`,
//! `AskPriority` or `AskTableSize`; the answer goes back to the asking editor with the version of the ask.
//! Nothing here writes a file: the answer changes the buffer, bytes reach disk only through `save_file`.
use crate::completing::{Accepted, Request};
use crate::workspace::Workspace;
use en_editor::{DatePurpose, OrgEditor};
use gpui_kit::*;
use org_core::{parse_date, timestamp_at, weekday, DateAnswer, Stamp, Timestamp};
use std::rc::Rc;

pub const DATE_HISTORY: &str = "org-date";
pub const DEFAULT_SIZE: &str = "5x2";
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// What the user typed as a date answer; an empty answer means today (`.`), or the stamp's own date when
/// `default` (the stamp under the caret) is given. Missing parts come from `default`.
pub fn read_date(input: &str, now: Stamp, default: Option<&Timestamp>) -> Result<DateAnswer, String> {
    let s = input.trim();
    let s = match (s.is_empty(), default) {
        (true, Some(_)) => "++0",
        (true, None) => ".",
        _ => s,
    };
    parse_date(s, now, default).map_err(|_| "Invalid date".to_string())
}

/// The prompt's initial input for a stamp with a time: `HH:MM` or `HH:MM-HH:MM` (Org's `org-get-compact-tod`).
fn initial_time(t: &Timestamp) -> String {
    match (t.time, t.end_time) {
        (Some((h, m)), Some((h2, m2))) => format!("{h:02}:{m:02}-{h2:02}:{m2:02}"),
        (Some((h, m)), None) => format!("{h:02}:{m:02}"),
        _ => String::new(),
    }
}

/// `2026-11-20 Fri 09:30` (with `-HH:MM` for a range): the live preview of an answer.
pub fn preview(a: &DateAnswer) -> String {
    let (y, m, d) = a.date;
    let mut s = format!("{y:04}-{m:02}-{d:02} {}", DAYS[weekday(y, m, d) as usize % 7]);
    if let Some((h, mi)) = a.time {
        s.push_str(&format!(" {h:02}:{mi:02}"));
        if let Some((h2, m2)) = a.end_time {
            s.push_str(&format!("-{h2:02}:{m2:02}"));
        }
    }
    s
}

/// `CxR` (also `C X R`, upper or lower case x): columns and rows, both at least 1.
pub fn read_size(input: &str) -> Result<(usize, usize), String> {
    let bad = || "Invalid size".to_string();
    let (c, r) = input.trim().split_once(['x', 'X']).ok_or_else(bad)?;
    match (c.trim().parse::<usize>(), r.trim().parse::<usize>()) {
        (Ok(c), Ok(r)) if c >= 1 && r >= 1 => Ok((c, r)),
        _ => Err(bad()),
    }
}

/// A priority answer: a letter (upcased) or a space (remove the cookie).
pub fn read_priority(input: &str) -> Result<char, String> {
    let mut it = input.chars();
    match (it.next(), it.next()) {
        (Some(' '), None) => Ok(' '),
        (Some(c), None) if c.is_ascii_alphabetic() => Ok(c.to_ascii_uppercase()),
        _ => Err("Invalid priority".to_string()),
    }
}

fn open(ws: &mut Workspace, mut req: Request, cx: &mut Context<Workspace>) {
    req.require_match = false;
    ws.later(cx, move |w, window, cx| w.completing_read(req, window, cx));
}

/// The answer goes to the asking view, never `view_for`: where it lands (`ask_at`, the point) is that view's
/// own. The prompt holds it weakly; a view closed meanwhile takes nothing, and says so.
fn still_shown(ws: &mut Workspace, editor: &WeakEntity<OrgEditor>, cx: &mut Context<Workspace>) -> Option<Entity<OrgEditor>> {
    let shown = editor.upgrade().filter(|e| ws.live_panels(cx).iter().any(|p| p.read(cx).editor() == Some(e)));
    if shown.is_none() {
        ws.message("The outline changed; nothing was changed", cx);
    }
    shown
}

pub(crate) fn ask_date(ws: &mut Workspace, editor: &Entity<OrgEditor>, purpose: DatePurpose, version: u64, at: usize, cx: &mut Context<Workspace>) {
    let ed = editor.downgrade();
    // `C-c .` on a stamp edits it: its date and time are the defaults.
    let default: Option<Rc<Timestamp>> = match purpose {
        DatePurpose::Insert { .. } => timestamp_at(editor.read(cx).document(cx), at).map(Rc::new),
        _ => None,
    };
    let (d1, d2, d3) = (default.clone(), default.clone(), default.clone());
    let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let Accepted::Input(text) = a else { return };
        match read_date(&text, w.now(), d1.as_deref()) {
            Ok(ans) => {
                let Some(ed) = still_shown(w, &ed, cx) else { return };
                ed.update(cx, |e, cx| e.apply_date(ans, purpose, version, cx));
            }
            Err(m) => w.message(m, cx),
        }
    });
    let mut req = Request::new("Date+time: ", DATE_HISTORY, Vec::new(), accept);
    if let Some(t) = &default {
        req.initial = initial_time(t);
    }
    req.hint = Some(Rc::new(move |t, w| Some(read_date(t, w.now(), d2.as_deref()).map_or_else(|e| e, |a| preview(&a)))));
    req.validate = Some(Rc::new(move |t, w| read_date(t, w.now(), d3.as_deref()).map(|_| ())));
    open(ws, req, cx);
}

pub(crate) fn ask_priority(ws: &mut Workspace, editor: &Entity<OrgEditor>, version: u64, cx: &mut Context<Workspace>) {
    let ed = editor.downgrade();
    let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let Accepted::Input(text) = a else { return };
        match read_priority(&text) {
            Ok(c) => {
                let Some(ed) = still_shown(w, &ed, cx) else { return };
                ed.update(cx, |e, cx| e.apply_priority(c, version, cx));
            }
            Err(m) => w.message(m, cx),
        }
    });
    let mut req = Request::new("Priority A-C, SPC to remove: ", "org-priority", Vec::new(), accept);
    req.validate = Some(Rc::new(|t, _| read_priority(t).map(|_| ())));
    open(ws, req, cx);
}

pub(crate) fn ask_table_size(ws: &mut Workspace, editor: &Entity<OrgEditor>, version: u64, cx: &mut Context<Workspace>) {
    let ed = editor.downgrade();
    let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let Accepted::Input(text) = a else { return };
        match read_size(&text) {
            Ok((c, r)) => {
                let Some(ed) = still_shown(w, &ed, cx) else { return };
                ed.update(cx, |e, cx| e.apply_table_size(c, r, version, cx));
            }
            Err(m) => w.message(m, cx),
        }
    });
    let mut req = Request::new("Table size CxR: ", "org-table-size", Vec::new(), accept);
    req.initial = DEFAULT_SIZE.to_string();
    req.hint = Some(Rc::new(|t, _| read_size(t).err()));
    req.validate = Some(Rc::new(|t, _| read_size(t).map(|_| ())));
    open(ws, req, cx);
}
