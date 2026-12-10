//! The TODOs view's bulk bar: one operation over every ticked row (issue #422).
//!
//! Rows are grouped by file. Each file is one change: an open file gets one buffer edit (one undo step, nothing
//! written, narrowing refused as `C-c C-t` from the agenda is); a closed file is loaded once and saved through
//! the door with `Expect::File(that load's disk)`. Every heading is computed against the same text with its own
//! `Basis` checked, so earlier edits cannot move later ones (the splices are applied together, never re-found).
//! Mark DONE is `set_todo`; Schedule is `set_planning`; Priority is `set_priority`; Tag is one splice here (no
//! org-core op exists). Refile picks the destination once, then moves each
//! ticked heading through `move_heading`, one at a time, re-resolving each heading and the destination from the index.
use crate::outline_move::{before_door, log_write, mtime_of, name_of, Basis, DestRef, HeadingRef, MoveOutcome, Via};
use crate::workspace::Workspace;
use gpui_kit::*;
use org_core::{set_planning, set_priority, set_todo, DateAnswer, Document, OpResult, PlanKind, Splice, Stamp, TodoHow};
use org_store::{Expect, SaveError, SaveRequest};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// What the bulk bar does to the ticked rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulkOp {
    Done,
    Schedule(DateAnswer),
    Priority(Option<char>),
    Tag(String),
}

/// What a bulk run did: headings changed, files changed, and one message per refused file.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BulkSummary {
    pub changed: usize,
    pub files: usize,
    pub refused: Vec<String>,
}

fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

impl BulkOp {
    fn what(&self, n: usize) -> String {
        match self {
            BulkOp::Done => format!("Marked {n} DONE"),
            BulkOp::Schedule(_) => format!("Scheduled {n} heading{}", s(n)),
            BulkOp::Priority(_) => format!("Set the priority of {n} heading{}", s(n)),
            BulkOp::Tag(t) => format!("Tagged {n} heading{} :{t}:", s(n)),
        }
    }

    /// The splices for heading `idx` of `doc`; empty when it already is as asked.
    fn splices(&self, doc: &Document, idx: usize, now: &Stamp) -> Result<Vec<Splice>, String> {
        let h = &doc.outline.headlines[idx];
        let e = |e: org_core::OpError| e.text();
        Ok(match self {
            BulkOp::Done => {
                if h.keyword.as_ref().is_some_and(|k| doc.settings.is_done(&doc.text[k.clone()])) {
                    return Ok(Vec::new());
                }
                let done = doc.settings.todo.iter().find_map(|q| q.done.first().cloned()).ok_or("The file defines no DONE keyword")?;
                set_todo(doc, idx, Some(&done), &TodoHow::To(Some(done.clone())), now, None).map_err(e)?.splices
            }
            BulkOp::Schedule(a) => set_planning(doc, Some(idx), h.line_start, PlanKind::Scheduled, Some(a)).map_err(e)?.splices,
            BulkOp::Priority(c) => set_priority(doc, idx, *c).map_err(e)?.splices,
            BulkOp::Tag(t) => {
                let mut all = h.tag_list(&doc.text);
                if all.contains(&t.as_str()) {
                    return Ok(Vec::new());
                }
                all.push(t);
                let joined = format!(":{}:", all.join(":"));
                match &h.tags {
                    Some(r) => vec![Splice { from: r.start, to: r.end, insert: joined }],
                    None => vec![Splice { from: h.title.end, to: h.title.end, insert: format!(" {joined}") }],
                }
            }
        })
    }
}

/// The splices of every heading of one file, or the reason the file is refused. Headings already as asked
/// contribute nothing; a heading whose op fails is skipped; splices that overlap refuse the file.
fn plan(doc: &Document, idxs: &[usize], op: &BulkOp, now: &Stamp) -> Result<(Vec<Splice>, usize), String> {
    let mut all = Vec::new();
    let mut n = 0;
    for &i in idxs {
        let sp = match op.splices(doc, i, now) {
            Ok(sp) => sp,
            Err(_) => continue,
        };
        if !sp.is_empty() {
            n += 1;
            all.extend(sp);
        }
    }
    all.sort_by_key(|s| (s.from, s.to));
    if all.windows(2).any(|w| w[0].to > w[1].from) {
        return Err("overlapping changes".into());
    }
    Ok((all, n))
}

impl Workspace {
    /// Runs `op` over the ticked rows of the TODOs view; echoes the summary and unticks the rows.
    pub fn todo_bulk(&mut self, op: BulkOp, cx: &mut Context<Self>) -> Task<BulkSummary> {
        let mut early = BulkSummary::default();
        let checked = self.todo_checked(cx);
        let rows = self.todo_model(cx).map(|m| m.flat()).unwrap_or_default();
        let stale = self.agenda_pending(cx);
        let mut hrefs: BTreeMap<PathBuf, Vec<HeadingRef>> = BTreeMap::new();
        for k in &checked {
            let Some(r) = rows.iter().find(|r| r.key == *k) else { continue };
            let href = if stale { None } else { self.indexed_heading_ref(&r.rel, r.offset, cx) };
            match href.filter(|h| h.olpath == r.olpath) {
                Some(h) => hrefs.entry(h.path.clone()).or_default().push(h),
                None => early.refused.push(format!("{}: the outline changed; nothing was changed", name_of(&self.root().join(&r.rel)))),
            }
        }
        if checked.is_empty() {
            self.message("No rows ticked", cx);
        }
        cx.spawn(async move |this, cx| {
            let mut sum = early;
            for (path, refs) in hrefs {
                let r = match this.update(cx, |w, cx| w.bulk_open_file(&path, &refs, &op, cx)) {
                    Ok(Some(r)) => r,
                    Ok(None) => bulk_closed(&this, cx, path, refs, op.clone()).await,
                    Err(_) => return sum,
                };
                match r {
                    Ok(0) => {}
                    Ok(n) => {
                        sum.changed += n;
                        sum.files += 1;
                    }
                    Err(m) => sum.refused.push(m),
                }
            }
            let done = sum.clone();
            this.update(cx, |w, cx| w.bulk_finish(&op, &done, cx)).ok();
            sum
        })
    }

    /// Refiles every ticked heading into `dest`, one `move_heading` at a time. Offsets shift and bases change
    /// with each move, so before each one the heading and the destination are looked up again in the index
    /// (by outline path; an ambiguous or missing one is refused) and carry its current basis. A refusal for one
    /// heading never stops the others.
    pub fn todo_bulk_refile(&mut self, dest: DestRef, cx: &mut Context<Self>) -> Task<BulkSummary> {
        let checked = self.todo_checked(cx);
        let rows = self.todo_model(cx).map(|m| m.flat()).unwrap_or_default();
        let stale = self.agenda_pending(cx);
        if checked.is_empty() {
            self.message("No rows ticked", cx);
        }
        let items: Vec<(PathBuf, usize, Vec<String>)> = checked.iter().filter_map(|k| rows.iter().find(|r| r.key == *k)).map(|r| (r.rel.clone(), r.offset, r.olpath.clone())).collect();
        cx.spawn(async move |this, cx| {
            let (mut refiled, mut refused) = (0usize, Vec::<String>::new());
            for (rel, offset, olpath) in items {
                let title = olpath.last().cloned().unwrap_or_default();
                let task = this.update(cx, |w, cx| {
                    if stale {
                        return Err("the outline changed".to_string());
                    }
                    let from = w.bulk_resolve(&rel, offset, &olpath, cx).ok_or("the heading moved or is ambiguous")?;
                    let to = w.bulk_resolve_dest(&dest, cx).ok_or("the destination moved or is ambiguous")?;
                    Ok(w.move_heading(from, to, cx))
                });
                let outcome = match task {
                    Ok(Ok(t)) => t.await,
                    Ok(Err(m)) => MoveOutcome::Refused(m),
                    Err(_) => return BulkSummary { changed: refiled, files: 0, refused },
                };
                match outcome {
                    MoveOutcome::Moved | MoveOutcome::Duplicated(_) => refiled += 1,
                    MoveOutcome::Unchanged => refused.push(format!("{title} (already there)")),
                    MoveOutcome::Refused(m) => refused.push(format!("{title} ({m})")),
                }
            }
            let sum = BulkSummary { changed: refiled, files: 0, refused };
            let done = sum.clone();
            this.update(cx, |w, cx| {
                let mut m = format!("Refiled {}, refused {}", done.changed, done.refused.len());
                if !done.refused.is_empty() {
                    m = format!("{m}: {}", done.refused.join("; "));
                }
                w.message(m, cx);
                if let Some((_, a)) = w.agenda_panel(cx) {
                    a.update(cx, |a, cx| {
                        a.todo.checked.clear();
                        cx.notify();
                    });
                }
                w.agenda_request(cx);
            })
            .ok();
            sum
        })
    }

    /// The heading of `rel` now at `offset` (or, once offsets have shifted, the only one with this outline path),
    /// with the basis of the entry as it stands.
    fn bulk_resolve(&self, rel: &std::path::Path, offset: usize, olpath: &[String], cx: &App) -> Option<HeadingRef> {
        let f = self.index().and_then(|i| i.files.get(rel))?;
        let same: Vec<_> = f.headings.iter().filter(|h| h.olpath == olpath).collect();
        let off = match same.as_slice() {
            [h] => h.offset,
            many => many.iter().find(|h| h.offset == offset)?.offset,
        };
        self.indexed_heading_ref(rel, off, cx)
    }

    fn bulk_resolve_dest(&self, dest: &DestRef, cx: &App) -> Option<DestRef> {
        let rel = |p: &std::path::Path| p.strip_prefix(self.root()).ok().map(|r| r.to_path_buf());
        match dest {
            DestRef::Into(h) => Some(DestRef::Into(self.bulk_resolve(&rel(&h.path)?, h.offset, &h.olpath, cx)?)),
            DestRef::FileTop { path, .. } => {
                let r = rel(path)?;
                let f = self.index().and_then(|i| i.files.get(&r))?;
                let basis = if self.find_tab(path, cx).is_some() { Basis::Buffer(*self.indexed_version.get(path)?) } else { Basis::Disk { len: f.size, mtime: f.mtime } };
                Some(DestRef::FileTop { path: path.clone(), basis })
            }
            other => Some(other.clone()),
        }
    }

    /// The Refile button: pick the destination once, then refile every ticked heading there.
    pub(crate) fn todo_bulk_refile_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::refile_ui::open_dest_picker(self, window, cx, std::rc::Rc::new(|w, _, cx, dest| w.todo_bulk_refile(dest, cx).detach()));
    }

    fn bulk_finish(&mut self, op: &BulkOp, sum: &BulkSummary, cx: &mut Context<Self>) {
        let mut m = if sum.changed > 0 { format!("{} in {} file{}", op.what(sum.changed), sum.files, s(sum.files)) } else { "Nothing changed".to_string() };
        if !sum.refused.is_empty() {
            m = format!("{m}; refused: {}", sum.refused.join("; "));
        }
        self.message(m, cx);
        if let Some((_, a)) = self.agenda_panel(cx) {
            a.update(cx, |a, cx| {
                a.todo.checked.clear();
                cx.notify();
            });
        }
        self.agenda_request(cx);
    }

    /// An open file: `None` when it is not open. One buffer edit for all its headings.
    fn bulk_open_file(&mut self, path: &std::path::Path, refs: &[HeadingRef], op: &BulkOp, cx: &mut Context<Self>) -> Option<Result<usize, String>> {
        let ed = self.find_tab_editor(path, cx)?;
        let name = name_of(path);
        let mut idxs = Vec::new();
        for h in refs {
            match self.open_checks(&ed, h, cx) {
                Ok(i) => idxs.push(i),
                Err(m) => return Some(Err(m)),
            }
        }
        let doc = ed.read(cx).document(cx).clone();
        let now = self.now();
        let (splices, n) = match plan(&doc, &idxs, op, &now) {
            Ok(p) => p,
            Err(m) => return Some(Err(format!("{name}: {m}"))),
        };
        if splices.is_empty() {
            return Some(Ok(0));
        }
        if self.outside_narrowing(path, &splices, cx) {
            return Some(Err(format!("{name} is narrowed; widen it first; nothing was changed")));
        }
        let events = match op {
            BulkOp::Done => {
                let file = path.to_path_buf();
                let done = doc.settings.todo.iter().find_map(|q| q.done.first().cloned());
                idxs.iter().flat_map(|&i| en_editor::todo_events(&doc, i, done.as_deref(), &splices, file.clone())).collect()
            }
            _ => Vec::new(),
        };
        let caret = splices[0].from;
        if !ed.update(cx, |e, cx| e.apply_op(OpResult { splices, caret }, events, cx)) {
            return Some(Err(format!("{name}: nothing was changed")));
        }
        self.refresh_from_buffer(path, cx);
        self.restart_idle_for(path.to_path_buf(), cx);
        Some(Ok(n))
    }

    /// A closed file's checks and plan from one load: the new text and what to expect on disk.
    fn bulk_plan_closed(&mut self, refs: &[HeadingRef], op: &BulkOp, read: Result<crate::agenda_actions::Read, String>, cx: &mut Context<Self>) -> Result<Option<(String, Expect, usize)>, String> {
        let path = refs[0].path.clone();
        let name = name_of(&path);
        let read = read?;
        if read.lock.is_some() {
            return Err(format!("{name} is being edited in Emacs; nothing was changed"));
        }
        if read.loaded.lossy {
            return Err(format!("{name} is not UTF-8 and is read-only; nothing was changed"));
        }
        let d = read.loaded.disk.clone();
        if refs.iter().any(|h| !matches!(&h.basis, Basis::Disk { len, mtime } if d.len == *len && mtime_of(&d) == *mtime)) {
            self.entry_after_write(&path, read.loaded.text.as_str().into(), &d, cx);
            return Err(format!("{name} changed on disk; nothing was changed"));
        }
        if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
            org_index::protect::check_not_protected(&path, &[])?;
        }
        let doc = read.doc;
        let mut idxs = Vec::new();
        for h in refs {
            idxs.push(org_core::heading_matching(&doc.outline, &doc.text, h.offset, &h.olpath).ok_or("The outline changed; nothing was changed")?);
        }
        let now = self.now();
        let (splices, n) = plan(&doc, &idxs, op, &now).map_err(|m| format!("{name}: {m}"))?;
        if splices.is_empty() {
            return Ok(None);
        }
        let text = org_core::apply_splices(&doc.text, &splices);
        before_door(&path);
        if let Some(m) = self.door_begin(&[&path], cx) {
            return Err(m);
        }
        Ok(Some((text, Expect::File(d), n)))
    }
}

async fn bulk_closed(this: &WeakEntity<Workspace>, cx: &mut AsyncApp, path: PathBuf, refs: Vec<HeadingRef>, op: BulkOp) -> Result<usize, String> {
    let name = name_of(&path);
    let busy = this
        .update(cx, |w, _| {
            if w.pending.contains(&path) {
                Some(format!("{name} is being opened; try again"))
            } else if w.files.get(&path).is_some_and(|s| s.saving || s.moving) || w.door_writes.contains(&path) {
                Some(format!("{name} is being saved; try again"))
            } else {
                None
            }
        })
        .map_err(|_| "Quit".to_string())?;
    if let Some(m) = busy {
        return Err(m);
    }
    let defaults = this.update(cx, |w, _| w.defaults()).map_err(|_| "Quit".to_string())?;
    let p = path.clone();
    let read = cx.background_spawn(async move { crate::agenda_actions::read_file(&p, &defaults) }).await;
    let planned = this.update(cx, |w, cx| w.bulk_plan_closed(&refs, &op, read, cx)).map_err(|_| "Quit".to_string())??;
    let Some((text, expect, n)) = planned else { return Ok(0) };
    let (p, t) = (path.clone(), text.clone());
    let result = cx
        .background_spawn(async move { org_store::save(&SaveRequest { path: &p, text: &t, expect: &expect, lossy: false, ignore_lock: false }) })
        .await;
    this.update(cx, |w, cx| {
        w.door_end(&[path.as_path()]);
        match result {
            Ok(disk) => {
                log_write(&path, Via::Door);
                w.entry_after_write(&path, text.as_str().into(), &disk, cx);
                Ok(n)
            }
            Err(SaveError::Conflict(_)) => Err(format!("{name} changed on disk; nothing was changed")),
            Err(SaveError::Locked(_)) => Err(format!("{name} is being edited in Emacs; nothing was changed")),
            Err(SaveError::Lossy) => Err(format!("{name} is not UTF-8 and is read-only; nothing was changed")),
            Err(SaveError::Protected(m)) => Err(m),
            Err(SaveError::Io(e)) => Err(format!("Could not save {name}: {e}; nothing was changed")),
        }
    })
    .map_err(|_| "Quit".to_string())?
}
