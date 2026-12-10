//! `org-refile` inside the file (plan 5, Task 9). The editor emits `EditorEvent::Refile`; the picker lists the
//! file's top and its headings (never the moved subtree's own); accepting moves the subtree through
//! `OrgEditor::apply_moved`, one undo step.
use crate::completing::{Accepted, Candidate, Payload, Request, Source};
use crate::outline_move::{Basis, DestRef, HeadingRef};
use crate::settings::RefileScope;
use crate::workspace::Workspace;
use en_editor::OrgEditor;
use en_search::completion::SYNC_MAX;
use gpui_kit::*;
use org_core::{outline_path, Dest};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

pub(crate) const STALE: &str = "The outline changed; nothing was moved";

/// Candidates for refiling heading `heading` of `doc` (the file named `name` at `path`).
pub(crate) fn candidates(doc: &org_core::Document, heading: usize, name: &str, path: &std::path::Path) -> Vec<Candidate> {
    let o = &doc.outline;
    let own = heading..o.headlines.get(heading).map_or(0, |h| h.subtree_end_idx);
    let mut out = vec![Candidate { text: name.to_string(), annotation: None, payload: Payload::Path(path.to_path_buf()) }];
    for (i, h) in o.headlines.iter().enumerate() {
        if own.contains(&i) {
            continue;
        }
        let mut parts = Vec::new();
        if let Some(k) = &h.keyword {
            parts.push(doc.text[k.clone()].to_string());
        }
        let tags = h.tag_list(&doc.text);
        if !tags.is_empty() {
            parts.push(format!(":{}:", tags.join(":")));
        }
        out.push(Candidate {
            text: format!("{name}/{}", outline_path(o, &doc.text, i).join("/")),
            annotation: (!parts.is_empty()).then(|| parts.join(" ")),
            payload: Payload::Heading { path: path.to_path_buf(), offset: h.line_start, id: None },
        });
    }
    out
}

/// What a folder-scope candidate stands for, keyed by the file and the heading's offset (None: the file's top).
pub(crate) type DestPick = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>, DestRef)>;

type Targets = HashMap<(PathBuf, Option<usize>), DestRef>;

/// An open file as the picker saw it at request time.
struct OpenSnap {
    path: PathBuf,
    doc: org_core::Document,
    version: u64,
}

fn annotation(todo: Option<&str>, tags: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(k) = todo {
        parts.push(k.to_string());
    }
    if !tags.is_empty() {
        parts.push(format!(":{}:", tags.join(":")));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The candidates of every indexed file but `current` (open ones from their live outline, closed ones from the index).
fn folder_candidates(files: &std::collections::BTreeMap<PathBuf, org_index::FileEntry>, root: &std::path::Path, open: &[OpenSnap], current: &std::path::Path) -> (Vec<Candidate>, Targets) {
    let mut out = Vec::new();
    let mut targets = Targets::new();
    for (rel, f) in files {
        let full = root.join(rel);
        if full == current {
            continue;
        }
        let name = rel.to_string_lossy().into_owned();
        let snap = open.iter().find(|o| o.path == full);
        let top_basis = match snap {
            Some(o) => Basis::Buffer(o.version),
            None => Basis::Disk { len: f.size, mtime: f.mtime },
        };
        out.push(Candidate { text: name.clone(), annotation: None, payload: Payload::Path(full.clone()) });
        targets.insert((full.clone(), None), DestRef::FileTop { path: full.clone(), basis: top_basis.clone() });
        let mut push = |offset: usize, olpath: Vec<String>, ann: Option<String>| {
            out.push(Candidate { text: format!("{name}/{}", olpath.join("/")), annotation: ann, payload: Payload::Heading { path: full.clone(), offset, id: None } });
            let h = HeadingRef { path: full.clone(), offset, olpath, basis: top_basis.clone() };
            targets.insert((full.clone(), Some(offset)), DestRef::Into(h));
        };
        match snap {
            Some(o) => {
                let (d, ol) = (&o.doc, &o.doc.outline);
                for (i, h) in ol.headlines.iter().enumerate() {
                    let olpath = outline_path(ol, &d.text, i).into_iter().map(String::from).collect();
                    let todo = h.keyword.as_ref().map(|k| d.text[k.clone()].to_string());
                    push(h.line_start, olpath, annotation(todo.as_deref(), &h.tag_list(&d.text).iter().map(|t| t.to_string()).collect::<Vec<_>>()));
                }
            }
            None => {
                for h in &f.headings {
                    push(h.offset, h.olpath.clone(), annotation(h.todo.as_deref(), &h.tags));
                }
            }
        }
    }
    (out, targets)
}

/// Every destination (indexed files' tops and headings) as `(label, DestRef)`, built off the UI thread: the
/// snapshot is taken here, the work is the returned closure. Candidates are listed in file order.
pub(crate) fn dest_job(ws: &mut Workspace, cx: &mut Context<Workspace>) -> Option<impl FnOnce() -> Vec<(String, DestRef)> + Send + 'static> {
    let files = ws.index().map(|i| i.files.clone())?;
    let root = ws.root().to_path_buf();
    let open: Vec<OpenSnap> = files
        .keys()
        .filter_map(|rel| {
            let full = root.join(rel);
            let ed = ws.find_tab_editor(&full, cx)?;
            let e = ed.read(cx);
            Some(OpenSnap { path: full, doc: e.document(cx).clone(), version: e.version(cx) })
        })
        .collect();
    Some(move || {
        let (cands, mut targets) = folder_candidates(&files, &root, &open, std::path::Path::new(""));
        cands
            .into_iter()
            .filter_map(|c| {
                let key = match &c.payload {
                    Payload::Path(p) => (p.clone(), None),
                    Payload::Heading { path, offset, .. } => (path.clone(), Some(*offset)),
                    _ => return None,
                };
                targets.remove(&key).map(|d| (c.text, d))
            })
            .collect()
    })
}

/// Opens the picker for heading `heading` of `editor`.
pub(crate) fn open(ws: &mut Workspace, editor: &Entity<OrgEditor>, heading: usize, cx: &mut Context<Workspace>) {
    let editor = editor.clone();
    ws.later(cx, move |w, window, cx| {
        let (doc, version, path) = editor.read_with(cx, |e, _| (e.document(cx).clone(), e.version(cx), e.path(cx).map(|p| p.to_path_buf())));
        let Some(path) = path else { return w.message("Not a file", cx) };
        let folder = w.settings().refile_scope == RefileScope::Folder;
        let name = if folder {
            path.strip_prefix(w.root()).ok().map(|r| r.to_string_lossy().into_owned())
        } else {
            None
        }
        .unwrap_or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        let title = doc.outline.headlines.get(heading).map(|h| doc.text[h.title.clone()].to_string()).unwrap_or_default();
        let mut cands = candidates(&doc, heading, &name, &path);
        let from = w.buffer_heading_ref(&path, heading, cx);
        let held = crate::todo_ui::Held::of(&editor, cx);
        let targets: Rc<std::cell::RefCell<Targets>> = Rc::default();
        let tg = targets.clone();
        let cur = path.clone();
        let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
            let Accepted::Candidate(c) = a else { return };
            let Some(ed) = held.view(w, cx) else { return w.message(STALE, cx) };
            if ed.read(cx).version(cx) != version {
                return w.message(STALE, cx);
            }
            let (cpath, key) = match &c.payload {
                Payload::Path(p) => (p.clone(), None),
                Payload::Heading { path, offset, .. } => (path.clone(), Some(*offset)),
                _ => return,
            };
            if cpath != cur {
                // Another file: the move machinery checks every basis and echoes the outcome.
                let (Some(from), Some(to)) = (from.clone(), tg.borrow().get(&(cpath, key)).cloned()) else { return w.message(STALE, cx) };
                w.move_heading(from, to, cx).detach();
                return;
            }
            let doc = ed.read(cx).document(cx).clone();
            let dest = match key {
                None => Dest::FileTop,
                Some(offset) => match doc.outline.headlines.iter().position(|h| h.line_start == offset) {
                    Some(t) => Dest::Into(t),
                    None => return w.message(STALE, cx),
                },
            };
            match org_core::move_to(&doc, heading, dest) {
                Ok(m) => {
                    // As `move_heading` does for the same buffer: no view's narrowing may be crossed.
                    if w.outside_narrowing(&cur, &m.op.splices, cx) {
                        return w.message("Cannot move past superior level or boundary", cx);
                    }
                    let moved = ed.update(cx, |e, cx| {
                        let moved = e.apply_moved(m, cx);
                        if moved {
                            e.announce_move(cx);
                        }
                        moved
                    });
                    if moved {
                        w.message(format!("Moved {title}"), cx);
                    }
                }
                Err(e) => w.message(e.message(), cx),
            }
        });
        let show = move |w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>, cands: Vec<Candidate>| {
            let src = Source { name: "Refile", narrow: None, candidates: cands };
            let mut req = Request::new("Refile to: ", "org-refile", vec![src], accept);
            req.sort = en_search::sort::SortMode::Keep; // file order: the top, then the headings as they stand
            w.completing_read(req, window, cx);
        };
        if !folder {
            return show(w, window, cx, cands);
        }
        let Some(files) = w.index().map(|i| i.files.clone()) else { return show(w, window, cx, cands) };
        let root = w.root().to_path_buf();
        let open: Vec<OpenSnap> = files
            .keys()
            .filter_map(|rel| {
                let full = root.join(rel);
                let ed = w.find_tab_editor(&full, cx)?;
                let e = ed.read(cx);
                Some(OpenSnap { path: full, doc: e.document(cx).clone(), version: e.version(cx) })
            })
            .collect();
        let big = files.values().map(|f| f.headings.len() + 1).sum::<usize>() > SYNC_MAX;
        if !big {
            let (more, t) = folder_candidates(&files, &root, &open, &path);
            *targets.borrow_mut() = t;
            cands.extend(more);
            return show(w, window, cx, cands);
        }
        // Over SYNC_MAX: build off the UI thread, then open the picker.
        cx.spawn_in(window, async move |this, cx| {
            let (more, t) = cx.background_spawn(async move { folder_candidates(&files, &root, &open, &path) }).await;
            this.update_in(cx, |w, window, cx| {
                *targets.borrow_mut() = t;
                cands.extend(more);
                show(w, window, cx, cands);
            })
            .ok();
        })
        .detach();
    });
}

/// The picker for refiling the open capture (plan 7, Task 11b): every indexed file's top and headings, from
/// the open buffer's live outline or the index, each carrying its `DestRef` basis. Accepting hands the
/// `DestRef` to `capture_refile_to`; quitting the picker leaves the panel as it was.
pub(crate) fn open_for_capture(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    open_dest_picker(ws, window, cx, Rc::new(|w, window, cx, dest| w.capture_refile_to(dest, window, cx)));
}

/// The destination picker over every indexed file (see `open_for_capture`); `pick` gets the chosen `DestRef`.
pub(crate) fn open_dest_picker(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>, pick: DestPick) {
    let Some(files) = ws.index().map(|i| i.files.clone()) else { return ws.message("The index is not ready", cx) };
    let root = ws.root().to_path_buf();
    let open: Vec<OpenSnap> = files
        .keys()
        .filter_map(|rel| {
            let full = root.join(rel);
            let ed = ws.find_tab_editor(&full, cx)?;
            let e = ed.read(cx);
            Some(OpenSnap { path: full, doc: e.document(cx).clone(), version: e.version(cx) })
        })
        .collect();
    let targets: Rc<std::cell::RefCell<Targets>> = Rc::default();
    let tg = targets.clone();
    let accept = Rc::new(move |a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
        let Accepted::Candidate(c) = a else { return };
        let key = match &c.payload {
            Payload::Path(p) => (p.clone(), None),
            Payload::Heading { path, offset, .. } => (path.clone(), Some(*offset)),
            _ => return,
        };
        let Some(dest) = tg.borrow().get(&key).cloned() else { return w.message("The outline changed; nothing was changed", cx) };
        pick(w, window, cx, dest);
    });
    let show = move |w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>, cands: Vec<Candidate>| {
        let src = Source { name: "Refile", narrow: None, candidates: cands };
        let mut req = Request::new("Refile to: ", "org-refile", vec![src], accept);
        req.sort = en_search::sort::SortMode::Keep;
        w.completing_read(req, window, cx);
    };
    let big = files.values().map(|f| f.headings.len() + 1).sum::<usize>() > SYNC_MAX;
    if !big {
        let (cands, t) = folder_candidates(&files, &root, &open, std::path::Path::new(""));
        *targets.borrow_mut() = t;
        return show(ws, window, cx, cands);
    }
    cx.spawn_in(window, async move |this, cx| {
        let (cands, t) = cx.background_spawn(async move { folder_candidates(&files, &root, &open, std::path::Path::new("")) }).await;
        this.update_in(cx, |w, window, cx| {
            *targets.borrow_mut() = t;
            show(w, window, cx, cands);
        })
        .ok();
    })
    .detach();
}
