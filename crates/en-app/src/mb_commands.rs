//! The commands that read from the minibuffer: M-x, describe-command, describe-key, customize-variable and
//! load-theme (plan 3, Task 13a). Each is a function of the Workspace, run through `run_command`.
use crate::completing::{Accepted, Candidate, Payload, Request, Source};
use crate::settings_page::{self, FieldKind};
use crate::workspace::Workspace;
use crate::doom;
use en_search::sort::SortMode;
use gpui_kit::*;
use std::rc::Rc;

/// One candidate per M-x command that is available now: text = name, annotation = key label and description.
fn command_candidates(w: &Workspace) -> Vec<Candidate> {
    let preset = w.preset();
    en_ext::commands()
        .iter()
        .filter(|c| c.in_mx && w.command_enabled(c.enabled))
        .map(|c| Candidate {
            text: c.name.to_string(),
            annotation: Some(match en_ext::key_label(preset, c.id) {
                Some(k) => format!("{k}  {}", c.description),
                None => c.description.to_string(),
            }),
            payload: Payload::Command(c.id),
        })
        .collect()
}

fn command_request(w: &Workspace, prompt: &str, history: &'static str, accept: crate::completing::Hook<Accepted>) -> Request {
    let source = Source { name: "", narrow: None, candidates: command_candidates(w) };
    let mut r = Request::new(prompt, history, vec![source], accept);
    r.sort = SortMode::History;
    r.require_match = true;
    r
}

fn command_id(a: &Accepted) -> Option<&'static str> {
    match a {
        Accepted::Candidate(Candidate { payload: Payload::Command(id), .. }) => Some(id),
        _ => None,
    }
}

/// M-x.
pub fn execute_command(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let accept = Rc::new(|a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        let Some(id) = command_id(&a) else { return };
        if let Err(e) = w.run_command(id, window, cx) {
            w.message(e, cx);
        }
    });
    let r = command_request(w, "M-x ", "M-x", accept);
    w.completing_read(r, window, cx);
}

/// describe-command: the same candidates; accepting echoes the command's key and description.
pub fn describe_command(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let accept = Rc::new(|a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let Some(c) = command_id(&a).and_then(en_ext::command) else { return };
        let key = en_ext::key_label(w.preset(), c.id).unwrap_or_else(|| "no key".to_string());
        w.message(format!("{} ({key}): {}", c.name, c.description), cx);
    });
    let r = command_request(w, "Describe command: ", "describe-command", accept);
    w.completing_read(r, window, cx);
}

/// describe-key: arms the keystroke interceptor; `describe_stroke` does the rest.
pub fn describe_key(w: &mut Workspace, cx: &mut Context<Workspace>) {
    w.describe = Some(String::new());
    w.message("Describe key: press a key\u{2026}", cx);
}

/// The stroke in the registry's notation (`ctrl-x`, `alt-shift-p`); `None` for a lone modifier.
fn stroke_text(k: &Keystroke) -> Option<String> {
    if matches!(k.key.as_str(), "alt" | "control" | "shift" | "platform" | "function") {
        return None;
    }
    let m = &k.modifiers;
    let mut s = String::new();
    for (on, p) in [(m.control, "ctrl-"), (m.alt, "alt-"), (m.shift, "shift-"), (m.platform, "cmd-")] {
        if on {
            s.push_str(p);
        }
    }
    s.push_str(&k.key);
    Some(s)
}

/// While describe-key is armed: collects the stroke and stops it from reaching anything else. Once the strokes
/// are a full binding of the active preset, or no row starts with them, echoes the answer and disarms.
/// Returns whether the keystroke was consumed.
pub(crate) fn describe_stroke(w: &mut Workspace, event: &KeystrokeEvent, cx: &mut Context<Workspace>) -> bool {
    let Some(stroke) = stroke_text(&event.keystroke) else { return false };
    cx.stop_propagation();
    let seq = match w.describe.take() {
        Some(prev) if !prev.is_empty() => format!("{prev} {stroke}"),
        _ => stroke,
    };
    let preset = w.preset();
    let rows: Vec<_> = en_ext::bindings(preset).into_iter().filter(|b| !b.command.starts_with("zed::")).collect();
    let prefix = format!("{seq} ");
    if let Some(b) = rows.iter().find(|b| b.keys == seq) {
        let keys = en_ext::format_keys(preset, &seq);
        let msg = match en_ext::command(b.command) {
            Some(c) => format!("{keys} runs {}: {}", c.name, c.description),
            None => format!("{keys} runs {}", b.command),
        };
        w.message(msg, cx);
    } else if rows.iter().any(|b| b.keys.starts_with(&prefix)) {
        w.describe = Some(seq);
    } else {
        let keys = en_ext::format_keys(preset, &seq);
        w.message(format!("{keys} is undefined"), cx);
    }
    true
}

/// The values the second prompt offers for a field, with their labels.
fn field_values(f: &settings_page::Field) -> Vec<(String, String)> {
    match f.kind {
        FieldKind::Bool => vec![("true".into(), "On".into()), ("false".into(), "Off".into())],
        FieldKind::Choice(cs) => cs.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect(),
        FieldKind::Theme => std::iter::once(("system".to_string(), "System".to_string()))
            .chain(doom::themes().iter().map(|t| (t.id.to_string(), t.display_name())))
            .collect(),
        FieldKind::Number { .. } | FieldKind::Path | FieldKind::Text | FieldKind::Font | FieldKind::ReadOnly => Vec::new(),
    }
}

/// The current value in the form `set_setting` takes (and the second prompt lists).
fn current_value(w: &Workspace, f: &settings_page::Field) -> String {
    let s = w.settings();
    match f.key {
        "theme" => s.theme.clone(),
        "theme_dark" => s.theme_dark.clone(),
        "theme_light" => s.theme_light.clone(),
        "show_markup" => s.show_markup.to_string(),
        "show_menu_bar" => s.show_menu_bar.to_string(),
        "fade" => s.fade.to_string(),
        "dim_inactive_panes" => s.dim_inactive_panes.to_string(),
        "minibuffer_reverse" => s.minibuffer_reverse.to_string(),
        "autosave" => s.autosave.to_string(),
        "stats_panel" => s.stats_panel.to_string(),
        "agenda_plain_timestamps" => s.agenda_plain_timestamps.to_string(),
        "follow_link_narrows" => s.follow_link_narrows.to_string(),
        "which_key" => s.which_key.to_string(),
        "which_key_delay_ms" => s.which_key_delay_ms.to_string(),
        "todo_log_into_drawer" => s.todo_log_into_drawer.to_string(),
        "todo_log_done" => s.todo_log_done.clone(),
        "cursor_style" => s.cursor_style.id().to_string(),
        "cursor_blink" => s.cursor_blink.id().to_string(),
        "tab_fold" => s.tab_fold.id().to_string(),
        "refile_scope" => s.refile_scope.id().to_string(),
        "motion" => s.motion_setting().id().to_string(),
        "cursor_smooth" => s.cursor_smooth.to_string(),
        "preset" => s.preset.id().to_string(),
        "font_text" => s.font_text.clone(),
        "font_mono" => s.font_mono.clone(),
        "font_ui" => s.font_ui.clone(),
        "sidebar_counts" | "default_fold" => {
            // The page's value text is the label; map it back to the id.
            let label = settings_page::value_text(s, f.key).unwrap_or_default();
            field_values(f).into_iter().find(|(_, l)| *l == label).map(|(v, _)| v).unwrap_or(label)
        }
        _ => settings_page::value_text(s, f.key).unwrap_or_default(),
    }
}

/// customize-variable: pick a setting, then its new value.
pub fn customize_variable(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let candidates = settings_page::fields()
        .iter()
        .map(|f| Candidate {
            text: f.key.to_string(),
            annotation: Some(format!("{}  {}", settings_page::value_text(w.settings(), f.key).unwrap_or_default(), f.label)),
            payload: Payload::Setting(f.key),
        })
        .collect();
    let accept = Rc::new(|a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        let Accepted::Candidate(Candidate { payload: Payload::Setting(key), .. }) = a else { return };
        let Some(f) = settings_page::field(key) else { return };
        if f.kind == FieldKind::Font {
            w.pick_font(f.key, window, cx);
            return;
        }
        let values = field_values(f);
        let free = values.is_empty();
        let source = Source {
            name: "",
            narrow: None,
            candidates: values
                .into_iter()
                .map(|(v, l)| Candidate { text: v, annotation: Some(l), payload: Payload::None })
                .collect(),
        };
        let accept = Rc::new(move |a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            let text = match a {
                Accepted::Candidate(c) => c.text,
                Accepted::Input(s) => s,
            };
            if let Err(e) = w.set_setting(key, &text, window, cx) {
                w.message(e, cx);
            }
        });
        let mut r = Request::new(&format!("{}: ", f.label), "customize-value", vec![source], accept);
        r.require_match = !free;
        r.sort = SortMode::Keep;
        r.initial = current_value(w, f);
        w.completing_read(r, window, cx);
    });
    let mut r = Request::new("Customize variable: ", "customize", vec![Source { name: "", narrow: None, candidates }], accept);
    r.sort = SortMode::Keep;
    w.completing_read(r, window, cx);
}

/// load-theme: `system` then the ten themes; previews while resting on one, restores on cancel.
pub fn load_theme(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let mut candidates = vec![Candidate {
        text: "system".into(),
        annotation: Some("follow the OS".into()),
        payload: Payload::Theme("system"),
    }];
    candidates.extend(doom::themes().iter().map(|t| Candidate {
        text: t.id.to_string(),
        annotation: Some(format!("{}  {}", if t.dark { "dark" } else { "light" }, t.display_name())),
        payload: Payload::Theme(t.id),
    }));
    let accept = Rc::new(|a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let text = match a {
            Accepted::Candidate(c) => c.text,
            Accepted::Input(s) => s,
        };
        if let Err(e) = w.set_theme(&text, cx) {
            w.message(e, cx);
        }
    });
    let mut r = Request::new("Load custom theme: ", "theme", vec![Source { name: "", narrow: None, candidates }], accept);
    r.sort = SortMode::Keep;
    r.preview = Some(Rc::new(|c: Option<Candidate>, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        match c.map(|c| c.text) {
            Some(id) if id != "system" => {
                let _ = w.preview_theme(&id, cx);
            }
            _ => w.restore_theme(cx),
        }
    }));
    r.restore = Some(Rc::new(|_, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| w.restore_theme(cx)));
    w.completing_read(r, window, cx);
}

/// `/home/me/x` shown as `~/x` when it is under `home`.
fn tilde(path: &str, home: &std::path::Path) -> String {
    let h = home.to_string_lossy();
    match path.strip_prefix(h.as_ref()) {
        Some(rest) if !h.is_empty() && h != "/" && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// A directory as a prompt start: ends with `/`.
fn dir_input(dir: &std::path::Path, home: &std::path::Path) -> String {
    let mut s = tilde(&dir.to_string_lossy(), home);
    if !s.ends_with('/') {
        s.push('/');
    }
    s
}

/// The candidates of the directory part `dir` (as typed): its entries, with the typed dir part in front.
fn dir_sources(dir: &str, home: &std::path::Path, folders_only: bool, with_self: bool) -> Vec<Source> {
    use crate::search_sources::{human_size, ymd};
    let full = crate::paths::expand(dir, home);
    let mut candidates = Vec::new();
    if with_self {
        candidates.push(Candidate {
            text: format!("{dir}./"),
            annotation: Some("this folder".into()),
            payload: Payload::Path(full.clone()),
        });
    }
    for (name, size, mtime) in crate::paths::list_dir(&full, folders_only) {
        let annotation = size.map(|s| {
            let secs = mtime.and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            format!("{}  {}", human_size(s), ymd(secs))
        });
        candidates.push(Candidate { payload: Payload::Path(full.join(name.trim_end_matches('/'))), text: format!("{dir}{name}"), annotation });
    }
    vec![Source { name: "", narrow: None, candidates }]
}

/// The shared shape of the two path prompts.
fn path_request(
    w: &Workspace,
    prompt: &str,
    history: &'static str,
    start: String,
    folders_only: bool,
    accept: crate::completing::Hook<Accepted>,
) -> Request {
    let home = w.home().to_path_buf();
    let first = crate::paths::split_dir(&start).0.to_string();
    let mut r = Request::new(prompt, history, dir_sources(&first, &home, folders_only, folders_only), accept);
    r.sort = SortMode::Keep;
    r.require_match = false;
    r.initial = start;
    r.dir_enter = true;
    r.backspace = Some(Rc::new(crate::paths::delete_component));
    let last = std::cell::RefCell::new(first);
    r.refresh = Some(Rc::new(move |text: &str| {
        let dir = crate::paths::split_dir(text).0;
        if *last.borrow() == dir {
            return None;
        }
        *last.borrow_mut() = dir.to_string();
        Some(dir_sources(dir, &home, folders_only, folders_only))
    }));
    r
}

/// find-file: complete a path; Enter on a folder enters it, on a file opens it. Nothing is created.
pub fn find_file(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    find_file_in(w, false, window, cx)
}

/// find-file-other-window: `find_file`, into the other pane.
pub fn find_file_other(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    find_file_in(w, true, window, cx)
}

/// Where a chosen file goes: the focused pane, or the other one.
fn show(w: &mut Workspace, path: &std::path::Path, other: bool, window: &mut Window, cx: &mut Context<Workspace>) {
    if other {
        w.show_in_other_pane(path, None, window, cx);
    } else {
        w.open_file(path, window, cx);
    }
}

fn find_file_in(w: &mut Workspace, other: bool, window: &mut Window, cx: &mut Context<Workspace>) {
    let dir = w.active_path(cx).and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| w.root().to_path_buf());
    let start = dir_input(&dir, w.home());
    let accept = Rc::new(move |a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        let path = match a {
            Accepted::Candidate(Candidate { payload: Payload::Path(p), .. }) => p,
            Accepted::Candidate(c) => crate::paths::expand(&c.text, w.home()),
            Accepted::Input(s) => crate::paths::expand(&s, w.home()),
        };
        if path.is_file() {
            show(w, &path, other, window, cx);
        } else if path.is_dir() {
            w.message(format!("{} is a folder", path.display()), cx);
        } else {
            w.message(format!("No such file: {}", path.display()), cx);
        }
    });
    let r = path_request(w, "Find file: ", "find-file", start, false, accept);
    w.completing_read(r, window, cx);
}

/// open-folder: complete a folder; accepting makes it the root.
pub fn open_folder(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let start = dir_input(w.root(), w.home());
    let accept = Rc::new(|a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let path = match a {
            Accepted::Candidate(Candidate { payload: Payload::Path(p), .. }) => p,
            Accepted::Candidate(c) => crate::paths::expand(&c.text, w.home()),
            Accepted::Input(s) => crate::paths::expand(&s, w.home()),
        };
        if path.is_dir() {
            w.open_folder_at(path, cx);
        } else {
            w.message(format!("No such folder: {}", path.display()), cx);
        }
    });
    let r = path_request(w, "Open folder: ", "open-folder", start, true, accept);
    w.completing_read(r, window, cx);
}

/// switch-to-buffer: open buffers and pages, recent files, then every indexed file not already listed.
pub fn switch_buffer(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    switch_buffer_in(w, false, window, cx)
}

/// switch-to-buffer-other-window: `switch_buffer` into the other pane; files only.
pub fn switch_buffer_other(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    switch_buffer_in(w, true, window, cx)
}

fn switch_buffer_in(w: &mut Workspace, other: bool, window: &mut Window, cx: &mut Context<Workspace>) {
    let root = w.root().to_path_buf();
    let rel = |p: &std::path::Path| p.strip_prefix(&root).unwrap_or(p).to_string_lossy().into_owned();
    let folder = |p: &std::path::Path| {
        p.parent().map(|d| rel(d)).filter(|d| !d.is_empty()).unwrap_or_else(|| ".".to_string())
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut tabs = Vec::new();
    // Each open file once (its candidate is the tab of the view `view_for` names), then the pages' tabs.
    let infos = w.tab_infos(cx);
    let live = w.live(cx);
    for (first, info) in infos.iter().enumerate() {
        let (ix, text, mut annotation) = match &info.path {
            Some(p) => {
                if !seen.insert(p.clone()) {
                    continue;
                }
                let ix = w.panel_for(p, cx).and_then(|v| live.iter().position(|l| *l == v)).unwrap_or(first);
                (ix, rel(p), p.to_string_lossy().into_owned())
            }
            None if other => continue,
            None => (first, info.title.clone(), String::new()),
        };
        if infos[ix].narrowed {
            annotation.push_str(" \u{b7} narrowed");
        }
        tabs.push(Candidate { text, annotation: Some(annotation), payload: Payload::Tab(ix) });
    }
    let mut recent = Vec::new();
    for s in w.histories().get("file").map(|h| h.recent.clone()).unwrap_or_default() {
        let p = std::path::PathBuf::from(&s);
        if p.is_file() && seen.insert(p.clone()) {
            recent.push(Candidate { text: rel(&p), annotation: Some(folder(&p)), payload: Payload::Path(p) });
        }
    }
    let mut files = Vec::new();
    if let Some(ix) = w.index() {
        for f in ix.files.values() {
            let p = ix.root.join(&f.rel_path);
            if seen.insert(p.clone()) {
                files.push(Candidate {
                    text: f.rel_path.to_string_lossy().into_owned(),
                    annotation: Some(folder(&p)),
                    payload: Payload::Path(p),
                });
            }
        }
    }
    let sources = vec![
        Source { name: "Tabs", narrow: Some('t'), candidates: tabs },
        Source { name: "Recent files", narrow: Some('r'), candidates: recent },
        Source { name: "Files", narrow: Some('f'), candidates: files },
    ];
    let accept = Rc::new(move |a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        match a {
            // A file's tab stands for its buffer: it opens in a pane like any file.
            Accepted::Candidate(Candidate { payload: Payload::Tab(ix), .. }) => match w.tab_infos(cx).get(ix).and_then(|t| t.path.clone()) {
                Some(p) if other => w.show_in_other_pane(&p, None, window, cx),
                _ => w.switch_to_tab(ix, window, cx),
            },
            Accepted::Candidate(Candidate { payload: Payload::Path(p), .. }) => show(w, &p, other, window, cx),
            _ => {}
        }
    });
    let mut r = Request::new("Switch to buffer: ", "switch-buffer", sources, accept);
    r.sort = SortMode::Keep;
    w.completing_read(r, window, cx);
}

/// The shared shape of consult-line and consult-outline: preview reveals the candidate's place (a third down) and
/// marks the matches in `marked`'s lines; cancel puts the saved view back; accepting keeps the place.
fn consult_request(
    ed: Entity<en_editor::OrgEditor>,
    prompt: &str,
    history: &'static str,
    candidates: Vec<Candidate>,
    start: usize,
    outline: bool,
    cx: &App,
) -> Request {
    let saved = ed.read(cx).view_state(cx);
    let origin = ed.read(cx).point();
    let select = candidates
        .iter()
        .rposition(|c| matches!(c.payload, Payload::Point(p) if p <= start))
        .unwrap_or(0);
    let accept = {
        let ed = ed.clone();
        Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
            let Accepted::Candidate(Candidate { payload: Payload::Point(at), .. }) = a else { return };
            ed.update(cx, |e, cx| {
                e.set_marks(Vec::new(), cx);
                e.reveal_point(at, 1. / 3., cx);
            });
            w.record_place(origin, cx);
            w.record_place(at, cx);
        })
    };
    let mut r = Request::new(prompt, history, vec![Source { name: "", narrow: None, candidates }], accept);
    r.sort = SortMode::Keep;
    r.require_match = !outline;
    r.select = Some(select);
    let pe = ed.clone();
    r.preview = Some(Rc::new(move |c: Option<Candidate>, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        let Some(Candidate { payload: Payload::Point(at), .. }) = c else {
            pe.update(cx, |e, cx| e.set_marks(Vec::new(), cx));
            return;
        };
        let marks: Vec<std::ops::Range<usize>> = if outline {
            Vec::new()
        } else {
            w.minibuffer()
                .map(|m| m.read(cx).drawn_rows())
                .unwrap_or_default()
                .into_iter()
                .find_map(|r| match r {
                    crate::minibuffer::MbRow::Cand { selected: true, marks, .. } => Some(marks),
                    _ => None,
                })
                .unwrap_or_default()
                .into_iter()
                .map(|m| at + m.range.start..at + m.range.end)
                .collect()
        };
        pe.update(cx, |e, cx| {
            e.reveal_point(at, 1. / 3., cx);
            e.set_marks(marks, cx);
        });
    }));
    let re = ed;
    r.restore = Some(Rc::new(move |_, _: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
        re.update(cx, |e, cx| {
            e.restore_view_state(saved.clone(), cx);
            e.set_marks(Vec::new(), cx);
        });
    }));
    r
}

/// The active editor, or the "No file" message.
fn active_editor(w: &mut Workspace, cx: &mut Context<Workspace>) -> Option<Entity<en_editor::OrgEditor>> {
    let ed = w.editor().cloned();
    if ed.is_none() {
        w.message("No file", cx);
    }
    ed
}

/// consult-line: every non-blank line of the buffer; starts on point's line.
pub fn consult_line(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(ed) = active_editor(w, cx) else { return };
    let (text, point) = {
        let e = ed.read(cx);
        (e.document(cx).text.clone(), e.point())
    };
    let mut candidates = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        if !body.trim().is_empty() {
            candidates.push(Candidate {
                text: body.replace('\t', " "),
                annotation: Some((text[..start].matches('\n').count() + 1).to_string()),
                payload: Payload::Point(start),
            });
        }
        start += line.len();
    }
    let r = consult_request(ed, "Go to line: ", "consult-line", candidates, point, false, cx);
    w.completing_read(r, window, cx);
}

/// consult-outline: the buffer's headings as `*** a/b/c`, with TODO and tags on the right.
pub fn consult_outline(w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(ed) = active_editor(w, cx) else { return };
    let (candidates, point) = {
        let e = ed.read(cx);
        let doc = e.document(cx);
        let o = &doc.outline;
        let candidates = o
            .headlines
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let mut ann = Vec::new();
                if let Some(k) = &h.keyword {
                    ann.push(doc.text[k.clone()].to_string());
                }
                let tags = h.tag_list(&doc.text);
                if !tags.is_empty() {
                    ann.push(format!(":{}:", tags.join(":")));
                }
                Candidate {
                    text: format!("{} {}", "*".repeat(h.level), org_core::outline_path(o, &doc.text, i).join("/")),
                    annotation: (!ann.is_empty()).then(|| ann.join(" ")),
                    payload: Payload::Point(h.line_start),
                }
            })
            .collect();
        (candidates, e.point())
    };
    let r = consult_request(ed, "Go to heading: ", "consult-outline", candidates, point, true, cx);
    w.completing_read(r, window, cx);
}
