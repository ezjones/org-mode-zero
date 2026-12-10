//! Moving a file on disk (plan 5, Task 15a): `org_store::move_file` does the rename; everything keyed by the
//! file's path (tab, editor, file state, timers, index, corpus, fold memory, history, sidebar) follows.
use crate::completing::{Accepted, Candidate, Payload, Request, Source};
use crate::sidebar_rows::rel_str;
use crate::workspace::{file_title, JumpTo, Workspace};
use gpui_kit::*;
use org_store::MoveError;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// `sub/` for a folder, `the top folder` for the root.
fn folder_label(rel: &Path) -> String {
    if rel.as_os_str().is_empty() {
        "the top folder".to_string()
    } else {
        format!("{}/", rel_str(rel))
    }
}

/// The text of a refused or failed move.
fn error_text(e: &MoveError, name: &str, root: &Path, dir: &Path) -> String {
    let folder = folder_label(dir.strip_prefix(root).unwrap_or(dir));
    match e {
        MoveError::Exists(p) => {
            let rel = p.strip_prefix(root).ok().or_else(|| p.strip_prefix(std::fs::canonicalize(root).unwrap_or_default()).ok());
            let shown = rel.map(rel_str).unwrap_or_else(|| p.to_string_lossy().into_owned());
            format!("{shown} already exists; nothing was moved")
        }
        MoveError::OtherVolume => format!("{name} is on another drive than {folder}; nothing was moved"),
        MoveError::Locked(_) => format!("{name} is being edited in Emacs; nothing was moved"),
        MoveError::Protected(m) => m.clone(),
        MoveError::OutsideRoot => format!("{name} can only move to a folder inside the root; nothing was moved"),
        MoveError::NotFound => format!("{name} is gone from disk; nothing was moved"),
        MoveError::Io(m) => format!("Could not move {name}: {m}"),
    }
}

impl Workspace {
    /// `app::move_file`: asks for a folder of the index (or the root), then moves the active tab's file there.
    pub(crate) fn prompt_move_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_path(cx) {
            Some(path) => self.prompt_move_file_of(path, window, cx),
            None => self.message("No file", cx),
        }
    }

    /// Asks for a folder, then moves the file `path` there (the Embark `m` action and `app::move_file`).
    pub fn prompt_move_file_of(&mut self, path: PathBuf, _window: &mut Window, cx: &mut Context<Self>) {
        self.later(cx, move |w, window, cx| {
            if !path.is_file() {
                return w.message("Only a file can be moved", cx);
            }
            let Some(index) = w.index() else { return w.message("The folder is still being indexed", cx) };
            let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
            for f in index.files.values() {
                let mut d = f.rel_path.parent();
                while let Some(p) = d.filter(|p| !p.as_os_str().is_empty()) {
                    dirs.insert(p.to_path_buf());
                    d = p.parent();
                }
            }
            let root = w.root().to_path_buf();
            let mut candidates = vec![Candidate { text: "./".into(), annotation: Some("top folder".into()), payload: Payload::Path(root.clone()) }];
            candidates.extend(dirs.iter().map(|d| Candidate { text: format!("{}/", rel_str(d)), annotation: None, payload: Payload::Path(root.join(d)) }));
            let name = name_of(&path);
            let accept = Rc::new(move |a: Accepted, w: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>| {
                if let Accepted::Candidate(Candidate { payload: Payload::Path(dir), .. }) = a {
                    w.move_file_to(&path, &dir, cx);
                }
            });
            let mut req = Request::new(&format!("Move {name} to: "), "move-file", vec![Source { name: "Folders", narrow: None, candidates }], accept);
            req.sort = en_search::sort::SortMode::Keep;
            w.completing_read(req, window, cx);
        });
    }

    /// Moves the file at `path` (open or not) into the folder `to_dir` (both full paths). The same folder does
    /// nothing. A refused move says why in the echo area. While the rename runs the file is `moving`: saves
    /// queue, checks and watcher events leave it alone.
    pub fn move_file_to(&mut self, path: &Path, to_dir: &Path, cx: &mut Context<Self>) {
        let name = name_of(path);
        if path.parent() == Some(to_dir) {
            return;
        }
        if self.pending.contains(path) {
            return self.message(format!("{name} is being opened; try again"), cx);
        }
        if let Some(st) = self.files.get_mut(path) {
            if st.saving || st.moving {
                return self.message(format!("{name} is being saved; try again"), cx);
            }
            match st.pause {
                Some(crate::saving::Pause::Locked) => return self.message(format!("{name} is being edited in Emacs; nothing was moved"), cx),
                Some(crate::saving::Pause::Conflict(_)) => return self.message(format!("{name} has unresolved changes on disk; nothing was moved"), cx),
                None => st.moving = true,
            }
        } else {
            // A closed file: nobody may start opening it from the old path while it is renamed.
            self.pending.insert(path.to_path_buf());
        }
        let (from, dir, root) = (path.to_path_buf(), to_dir.to_path_buf(), self.root.clone());
        let job = cx.background_spawn({
            let (from, dir) = (from.clone(), dir.clone());
            async move { org_store::move_file(&from, &dir, &root) }
        });
        cx.spawn(async move |this, cx| {
            let r = job.await;
            this.update(cx, |w, cx| w.move_landed(&from, &dir, r, cx)).ok();
        })
        .detach();
    }

    /// Back on the main thread: the rename's outcome.
    fn move_landed(&mut self, old: &Path, dir: &Path, r: Result<PathBuf, MoveError>, cx: &mut Context<Self>) {
        let name = name_of(old);
        let mut queued = None;
        match self.files.get_mut(old) {
            Some(st) => {
                st.moving = false;
                queued = st.again.take();
            }
            None => {
                self.pending.remove(old);
            }
        }
        match r {
            Err(e) => {
                let text = error_text(&e, &name, &self.root, dir);
                self.message(text, cx);
                if let Some(why) = queued {
                    self.save_file(old, why, cx).detach(); // the old path is still the file's
                }
            }
            Ok(_) => {
                let new = dir.join(&name);
                self.retarget_path(old, &new, cx);
                self.retarget_index(old, &new, cx);
                let folder = folder_label(dir.strip_prefix(&self.root).unwrap_or(dir));
                self.message(format!("Moved {name} to {folder}"), cx);
                self.moved_links.clear();
                self.find_links_to(old, name.clone(), cx);
                if let Some(why) = queued {
                    self.save_file(&new, why, cx).detach();
                }
            }
        }
        cx.notify();
    }

    /// After a move: counts, off the UI thread over a snapshot of the corpus, the `file:` links that still resolve
    /// to `old`. Any are listed by `list-links-to-moved-file` and counted in the echo.
    fn find_links_to(&mut self, old: &Path, name: String, cx: &mut Context<Self>) {
        let Some(corpus) = self.corpus.clone() else { return };
        let (root, old) = (self.root.clone(), old.to_path_buf());
        let home = crate::links::link_home(&root.to_string_lossy()).map(PathBuf::from).unwrap_or_else(|| self.home().to_path_buf());
        let job = cx.background_spawn(async move { links_to(&corpus, &root, &home, &old) });
        cx.spawn(async move |this, cx| {
            let hits = job.await;
            this.update(cx, |w, cx| {
                if hits.is_empty() {
                    return;
                }
                let n = hits.len();
                w.moved_links = hits;
                w.message(format!("{n} file: links still point to the old place of {name} (M-x list-links-to-moved-file)"), cx);
            })
            .ok();
        })
        .detach();
    }

    /// `app::links_to_moved`: the links found after the last move, accepting one opens its place.
    pub(crate) fn list_links_to_moved(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.moved_links.is_empty() {
            return self.message("No file: links point to a moved file", cx);
        }
        let candidates: Vec<Candidate> = self
            .moved_links
            .iter()
            .map(|h| Candidate {
                text: format!("{}:{}  {}", rel_str(&h.rel), h.line, h.text),
                annotation: None,
                payload: Payload::Line { path: self.root.join(&h.rel), offset: h.offset },
            })
            .collect();
        let accept = Rc::new(|a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            if let Accepted::Candidate(Candidate { payload: Payload::Line { path, offset }, .. }) = a {
                w.open_at(&path, JumpTo::Point(offset), window, cx);
            }
        });
        let mut req = Request::new("Link to moved file: ", "list-links-to-moved-file", vec![Source { name: "Links", narrow: None, candidates }], accept);
        req.sort = en_search::sort::SortMode::Keep;
        self.later(cx, move |w, window, cx| w.completing_read(req, window, cx));
    }

    /// The index entry and the corpus text of the moved file follow it, with no read: the bytes are the same.
    fn retarget_index(&mut self, old: &Path, new: &Path, cx: &mut Context<Self>) {
        let (Ok(o), Ok(n)) = (old.strip_prefix(&self.root).map(Path::to_path_buf), new.strip_prefix(&self.root).map(Path::to_path_buf)) else { return };
        let mut title = None;
        if let Some(index) = self.index.as_mut() {
            let entry = index.files.get(&o).cloned();
            index.update_file(&o); // the old path is gone: this only removes its entry
            self.agenda = self.agenda.without(&o);
            if let (Some(mut e), true) = (entry, org_index::is_indexed_path(&n)) {
                title = Some(file_title(&e));
                e.rel_path = n.clone();
                self.agenda = self.agenda.with_file(&e);
                index.set_entry(e);
            }
        }
        if let Some(corpus) = self.corpus.as_mut() {
            let c = Arc::make_mut(corpus);
            let text = c.text(&o).map(str::to_string);
            c.remove_file(&o); // gate: allowed (in-memory Corpus::remove_file, no fs)
            if let (Some(text), Some(title)) = (text, title) {
                c.set_file(&n, &title, text);
            }
            self.corpus_status = format!("Search: {} files", self.corpus.as_ref().map_or(0, |c| c.len()));
        }
        // An open buffer that differs from what the entry was built from refreshes it.
        if let Some(ed) = self.find_tab_editor(new, cx) {
            if self.indexed_version.get(new) != Some(&ed.read(cx).version(cx)) {
                self.refresh_from_buffer(new, cx);
            }
        }
        self.rebuild_rows(cx);
    }
}

/// A `file:` link that resolves to a given file: where it is and the line it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkHit {
    pub rel: PathBuf,
    /// 1-based line of the link.
    pub line: usize,
    /// Byte offset of the link's `[[`.
    pub offset: usize,
    /// The line, without its newline.
    pub text: String,
}

/// Every `[[file:...]]` (or `[[./x]]`, `[[/x]]`, `[[~/x]]`, `[[../x]]`) link in the corpus that resolves to `old`
/// (a full path), as `links::follow` resolves it: relative to the linking file's folder, `~/` under `home`.
/// Hits come in path order, then text order.
pub fn links_to(corpus: &en_search::text::Corpus, root: &Path, home: &Path, old: &Path) -> Vec<LinkHit> {
    use crate::links::{percent_decode, resolve};
    let want = resolve(&old.to_string_lossy(), Path::new(""), home);
    let mut out = Vec::new();
    for (rel, text) in corpus.files() {
        let base = root.join(rel).parent().map(Path::to_path_buf).unwrap_or_default();
        let mut line = 1;
        let mut line_start = 0;
        let mut at = 0;
        while let Some(i) = text[at..].find("[[") {
            let start = at + i;
            let body = &text[start + 2..];
            let end = body.find([']', '\n']).filter(|&e| body.as_bytes()[e] == b']');
            at = start + 2;
            let Some(end) = end else { continue };
            let org_core::LinkTarget::File { path, .. } = org_core::parse_link(&body[..end]) else { continue };
            let hit = resolve(&path, &base, home) == want || percent_decode(&path).is_some_and(|d| resolve(&d, &base, home) == want);
            if !hit {
                continue;
            }
            line += text[line_start..start].matches('\n').count();
            line_start = text[..start].rfind('\n').map_or(0, |p| p + 1);
            let line_end = text[start..].find('\n').map_or(text.len(), |p| start + p);
            out.push(LinkHit { rel: rel.to_path_buf(), line, offset: start, text: text[line_start..line_end].trim_end_matches('\r').to_string() });
        }
    }
    out
}
