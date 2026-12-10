//! Writing an item's icon and colour. An open file changes only its buffer (`OrgEditor::apply`, one undo step) and
//! reaches disk through `save_file`; a closed file is loaded, changed and saved through the one door
//! (`org_store::save`, hash-checked); a folder's style goes to app data (`folder-styles.json`).

use crate::folder_styles::{FOLDER_STYLES_FILE, Stored};
use crate::saving::Pause;
use crate::workspace::Workspace;
use en_editor::{EditKind, OrgEditor};
use gpui_kit::*;
use org_core::{Document, Splice};
use org_store::{Expect, SaveError, SaveRequest};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleTarget {
    /// Absolute path.
    File(PathBuf),
    /// Relative to the root, never empty.
    Folder(PathBuf),
    /// A heading; its path is absolute.
    Heading(crate::outline_move::HeadingRef),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleChoice {
    /// `None` removes that key.
    pub icon: Option<String>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleOutcome {
    Changed,
    Unchanged,
    Refused(String),
}

thread_local! {
    static BEFORE_DOOR: RefCell<Option<Rc<dyn Fn(&Path)>>> = const { RefCell::new(None) };
}

/// Test hook: called between a closed file's load and its `save`.
pub fn set_before_door_write(hook: Rc<dyn Fn(&Path)>) {
    BEFORE_DOOR.with(|h| *h.borrow_mut() = Some(hook));
}

fn before_door(path: &Path) {
    let hook = BEFORE_DOOR.with(|h| h.borrow().clone());
    if let Some(f) = hook {
        f(path);
    }
}

/// The drawer changes a choice stands for: `ICON` then `COLOR`.
pub fn style_changes(c: &StyleChoice) -> [(&'static str, Option<&str>); 2] {
    [("ICON", c.icon.as_deref()), ("COLOR", c.color.as_deref())]
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn locked(name: &str) -> String {
    format!("{name} is being edited in Emacs; nothing was changed")
}

fn lossy(name: &str) -> String {
    format!("{name} is not UTF-8; nothing was changed")
}

/// Why a door write refused, as the echo (the Messages table).
pub fn refusal_text(e: &SaveError, name: &str) -> String {
    match e {
        SaveError::Conflict(_) => format!("{name} changed on disk; nothing was changed"),
        SaveError::Locked(_) => locked(name),
        SaveError::Lossy => lossy(name),
        SaveError::Protected(m) => m.clone(),
        SaveError::Io(e) => format!("Could not change {name}: {e}"),
    }
}

fn guard(path: &Path) -> Result<(), String> {
    if std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1") {
        org_index::protect::check_not_protected(path, &[])?;
    }
    Ok(())
}

/// Where `offset` lands after `splices` (over the text it is an offset into).
fn map_caret(offset: usize, splices: &[Splice]) -> usize {
    let mut pos = offset as isize;
    for s in splices {
        if s.to <= offset && s.from < offset {
            pos += s.insert.len() as isize - (s.to - s.from) as isize;
        } else if s.from < offset && offset < s.to {
            pos += (s.from as isize + s.insert.len() as isize) - offset as isize;
        }
    }
    pos as usize
}

const OUTLINE_CHANGED: &str = "The outline changed; nothing was changed";

fn gone() -> StyleOutcome {
    StyleOutcome::Refused("The window was closed".into())
}

/// A closed file as loaded, with its checks passed and the change computed.
struct ClosedPlan {
    text: String,
    expect: Expect,
}

impl Workspace {
    /// Sets (or, with `None`s, removes) the icon and colour of a file or folder. Refusals are echoed.
    pub fn set_item_style(
        &mut self,
        target: StyleTarget,
        choice: StyleChoice,
        cx: &mut Context<Self>,
    ) -> Task<StyleOutcome> {
        match target {
            StyleTarget::Folder(rel) => {
                let o = self.style_folder(&rel, &choice, cx);
                self.echo_style(o, cx)
            }
            StyleTarget::Heading(r) => {
                let path = r.path.clone();
                match self.note_check(&path) {
                    Err(m) => self.echo_style(StyleOutcome::Refused(m), cx),
                    Ok(()) => match self.find_tab_editor(&path, cx) {
                        Some(ed) => {
                            let o = self.style_open_heading(&path, &ed, &r, &choice, cx);
                            self.echo_style(o, cx)
                        }
                        None => self.style_closed(path, choice, Some(r), cx),
                    },
                }
            }
            StyleTarget::File(path) => match self.note_check(&path) {
                Err(m) => self.echo_style(StyleOutcome::Refused(m), cx),
                Ok(()) => match self.find_tab_editor(&path, cx) {
                    Some(ed) => {
                        let o = self.style_open(&path, &ed, &choice, cx);
                        self.echo_style(o, cx)
                    }
                    None => self.style_closed(path, choice, None, cx),
                },
            },
        }
    }

    /// Sets only the colour (`None` removes it), keeping the live icon. A heading's reference is re-taken now.
    pub fn set_row_colour(
        &mut self,
        target: StyleTarget,
        colour: Option<crate::item_style::Swatch>,
        cx: &mut Context<Self>,
    ) -> Task<StyleOutcome> {
        let target = match target {
            StyleTarget::Heading(r) => match self.retake_heading(&r, cx) {
                Some(n) => StyleTarget::Heading(n),
                None => return self.echo_style(StyleOutcome::Refused(OUTLINE_CHANGED.into()), cx),
            },
            t => t,
        };
        let mut choice = self.current_style_choice(&target, cx);
        choice.color = colour.map(|s| s.name().to_string());
        self.set_item_style(target, choice, cx)
    }

    /// Only an Org note under the root gets a drawer: anything else is refused.
    fn note_check(&self, path: &Path) -> Result<(), String> {
        match path.strip_prefix(&self.root) {
            Ok(rel) if org_index::is_indexed_path(rel) => Ok(()),
            _ => Err(format!(
                "{} is not an Org file in the folder; nothing was changed",
                name_of(path)
            )),
        }
    }

    /// What the picker starts from: the stored values (raw, unknown ones included).
    /// An open file reads its live buffer's file-level drawer, not the index entry.
    pub fn current_style_choice(&self, target: &StyleTarget, cx: &App) -> StyleChoice {
        match target {
            StyleTarget::Folder(rel) => {
                let s = self.folder_styles.get(&self.root, rel);
                StyleChoice {
                    icon: s.and_then(|s| s.icon.clone()),
                    color: s.and_then(|s| s.color.clone()),
                }
            }
            StyleTarget::Heading(r) => {
                let get = |doc: &Document, idx: usize, k: &str| {
                    doc.property(Some(idx), k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
                };
                if let Some(ed) = self.find_tab_editor(&r.path, cx) {
                    let doc = ed.read(cx).document(cx);
                    if let Some(idx) = org_core::heading_matching(&doc.outline, &doc.text, r.offset, &r.olpath) {
                        return StyleChoice { icon: get(doc, idx, "ICON"), color: get(doc, idx, "COLOR") };
                    }
                    return StyleChoice { icon: None, color: None };
                }
                let h = r
                    .path
                    .strip_prefix(&self.root)
                    .ok()
                    .and_then(|rel| self.index.as_ref()?.files.get(rel))
                    .and_then(|f| f.headings.iter().find(|h| h.offset == r.offset));
                StyleChoice { icon: h.and_then(|h| h.icon.clone()), color: h.and_then(|h| h.color.clone()) }
            }
            StyleTarget::File(path) => {
                if let Some(ed) = self.find_tab_editor(path, cx) {
                    let doc = ed.read(cx).document(cx);
                    let get = |k| {
                        doc.property(None, k)
                            .map(|v| v.trim().to_string())
                            .filter(|v| !v.is_empty())
                    };
                    return StyleChoice {
                        icon: get("ICON"),
                        color: get("COLOR"),
                    };
                }
                let f = path
                    .strip_prefix(&self.root)
                    .ok()
                    .and_then(|rel| self.index.as_ref()?.files.get(rel));
                StyleChoice {
                    icon: f.and_then(|f| f.icon.clone()),
                    color: f.and_then(|f| f.color.clone()),
                }
            }
        }
    }

    /// While a file is open its buffer is the truth: copies the file drawer's icon and colour into the index
    /// entry (no re-index), then redraws rows and tabs. Does nothing when they already agree.
    pub(crate) fn sync_style_from_buffer(&mut self, path: &Path, ed: &Entity<OrgEditor>, cx: &mut Context<Self>) {
        let Ok(rel) = path.strip_prefix(&self.root) else { return };
        let (icon, color) = {
            let doc = ed.read(cx).document(cx);
            let get = |k| doc.property(None, k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
            (get("ICON"), get("COLOR"))
        };
        let Some(entry) = self.index.as_mut().and_then(|ix| ix.files.get_mut(rel)) else { return };
        if entry.icon == icon && entry.color == color {
            return;
        }
        entry.icon = icon;
        entry.color = color;
        self.rebuild_rows(cx);
        cx.notify();
    }

    fn echo_style(&mut self, o: StyleOutcome, cx: &mut Context<Self>) -> Task<StyleOutcome> {
        if let StyleOutcome::Refused(m) = &o {
            self.message(m.clone(), cx);
        }
        Task::ready(o)
    }

    fn style_folder(
        &mut self,
        rel: &Path,
        c: &StyleChoice,
        cx: &mut Context<Self>,
    ) -> StyleOutcome {
        let was = self.folder_styles.get(&self.root, rel).cloned();
        let now = (c.icon.is_some() || c.color.is_some()).then(|| Stored {
            icon: c.icon.clone(),
            color: c.color.clone(),
        });
        if was == now {
            return StyleOutcome::Unchanged;
        }
        let root = self.root.clone();
        self.folder_styles.set(&root, rel, now);
        self.rebuild_rows(cx);
        cx.notify();
        let json = self.folder_styles.to_json();
        match self.app_data() {
            Some(d) => match d.write(FOLDER_STYLES_FILE, &json) {
                Ok(()) => StyleOutcome::Changed,
                Err(e) => StyleOutcome::Refused(format!("Could not save the folder icon: {e}")),
            },
            None => StyleOutcome::Refused(
                "Could not save the folder icon: there is no app data folder".into(),
            ),
        }
    }

    /// An open file: only its buffer changes, computed from the live text in this turn.
    fn style_open(
        &mut self,
        path: &Path,
        ed: &Entity<OrgEditor>,
        c: &StyleChoice,
        cx: &mut Context<Self>,
    ) -> StyleOutcome {
        let name = name_of(path);
        let refuse = |m: String| StyleOutcome::Refused(m);
        let Some(st) = self.files.get(path) else {
            return refuse(format!("{name} has no file state"));
        };
        if st.lossy {
            return refuse(lossy(&name));
        }
        match &st.pause {
            Some(Pause::Conflict(_)) => {
                return refuse(format!(
                    "{name} has unresolved changes on disk; nothing was changed"
                ));
            }
            Some(Pause::Locked) => return refuse(locked(&name)),
            None => {}
        }
        if org_store::emacs_lock(path).is_some() {
            return refuse(locked(&name));
        }
        if ed.read(cx).view().narrowed().is_some() {
            return refuse(format!("Widen first to change {name}'s icon"));
        }
        if let Err(m) = guard(path) {
            return refuse(m);
        }
        if ed.read(cx).read_only(cx) {
            return refuse(format!("{name} is read-only; nothing was changed"));
        }
        let (splices, point) = {
            let e = ed.read(cx);
            match org_core::update_file_properties(e.document(cx), &style_changes(c)) {
                Ok(s) => (s, e.point()),
                Err(_) => {
                    return refuse(format!(
                        "Could not change {name}: not a valid icon or colour"
                    ));
                }
            }
        };
        if splices.is_empty() {
            return StyleOutcome::Unchanged;
        }
        let caret = map_caret(point, &splices);
        if ed.update(cx, |e, cx| e.apply(splices, caret, EditKind::Op, cx)) {
            self.sync_style_from_buffer(path, ed, cx);
            StyleOutcome::Changed
        } else {
            refuse(format!("{name} is read-only; nothing was changed"))
        }
    }

    /// A heading of an open file: only the buffer changes, computed from the live text in this turn.
    fn style_open_heading(
        &mut self,
        path: &Path,
        ed: &Entity<OrgEditor>,
        r: &crate::outline_move::HeadingRef,
        c: &StyleChoice,
        cx: &mut Context<Self>,
    ) -> StyleOutcome {
        let name = name_of(path);
        let refuse = |m: String| StyleOutcome::Refused(m);
        let Some(st) = self.files.get(path) else {
            return refuse(format!("{name} has no file state"));
        };
        if st.lossy {
            return refuse(lossy(&name));
        }
        match &st.pause {
            Some(Pause::Conflict(_)) => {
                return refuse(format!("{name} has unresolved changes on disk; nothing was changed"));
            }
            Some(Pause::Locked) => return refuse(locked(&name)),
            None => {}
        }
        if org_store::emacs_lock(path).is_some() {
            return refuse(locked(&name));
        }
        if let Err(m) = guard(path) {
            return refuse(m);
        }
        if ed.read(cx).read_only(cx) {
            return refuse(format!("{name} is read-only; nothing was changed"));
        }
        let (splices, point) = {
            let e = ed.read(cx);
            let doc = e.document(cx);
            let Some(idx) = org_core::heading_matching(&doc.outline, &doc.text, r.offset, &r.olpath) else {
                return refuse(OUTLINE_CHANGED.into());
            };
            let h = &doc.outline.headlines[idx];
            if let Some(range) = e.view().narrowed() {
                if h.line_start < range.start || h.line_start >= range.end {
                    let title = doc.text[h.title.clone()].trim();
                    return refuse(format!("Widen first to change {title}'s icon"));
                }
            }
            match org_core::update_properties(doc, idx, &style_changes(c)) {
                Ok(o) => (o.splices, e.point()),
                Err(_) => {
                    return refuse(format!("Could not change {name}: not a valid icon or colour"));
                }
            }
        };
        if splices.is_empty() {
            return StyleOutcome::Unchanged;
        }
        let caret = map_caret(point, &splices);
        if ed.update(cx, |e, cx| e.apply(splices, caret, EditKind::Op, cx)) {
            self.refresh_from_buffer(path, cx);
            StyleOutcome::Changed
        } else {
            refuse(format!("{name} is read-only; nothing was changed"))
        }
    }

    /// A closed file: load, check, change, save with the load's disk state as the expectation.
    fn style_closed(
        &mut self,
        path: PathBuf,
        c: StyleChoice,
        heading: Option<crate::outline_move::HeadingRef>,
        cx: &mut Context<Self>,
    ) -> Task<StyleOutcome> {
        let name = name_of(&path);
        if !self.pending.insert(path.clone()) {
            return self.echo_style(
                StyleOutcome::Refused(format!("{name} is busy; try again")),
                cx,
            );
        }
        let defaults = self.defaults();
        let load_path = path.clone();
        let job = cx.background_spawn(async move { org_store::load(&load_path) });
        cx.spawn(async move |this, cx| {
            let loaded = job.await;
            let planned = this.update(cx, |w, cx| {
                w.plan_style_closed(&path, &c, heading.as_ref(), loaded, &defaults, cx)
            });
            let plan = match planned {
                Ok(Ok(p)) => p,
                Ok(Err(o)) => {
                    return this
                        .update(cx, |w, cx| w.finish_style(&path, o, None, cx))
                        .unwrap_or_else(|_| gone());
                }
                Err(_) => return gone(),
            };
            let save_path = path.clone();
            let job = cx.background_spawn(async move {
                let r = org_store::save(&SaveRequest {
                    path: &save_path,
                    text: &plan.text,
                    expect: &plan.expect,
                    lossy: false,
                    ignore_lock: false,
                });
                (r, plan.text)
            });
            let (r, text) = job.await;
            this.update(cx, |w, cx| match r {
                Ok(disk) => w.finish_style(&path, StyleOutcome::Changed, Some((text, disk)), cx),
                Err(e) => {
                    let m = refusal_text(&e, &name_of(&path));
                    w.finish_style(&path, StyleOutcome::Refused(m), None, cx)
                }
            })
            .unwrap_or_else(|_| gone())
        })
    }

    fn plan_style_closed(
        &mut self,
        path: &Path,
        c: &StyleChoice,
        heading: Option<&crate::outline_move::HeadingRef>,
        loaded: std::io::Result<org_store::Loaded>,
        defaults: &org_core::Defaults,
        cx: &mut Context<Self>,
    ) -> Result<ClosedPlan, StyleOutcome> {
        let name = name_of(path);
        let refuse = |m: String| Err(StyleOutcome::Refused(m));
        let loaded = match loaded {
            Ok(l) => l,
            Err(e) => return refuse(format!("Could not change {name}: {e}")),
        };
        if loaded.lossy {
            return refuse(lossy(&name));
        }
        if org_store::emacs_lock(path).is_some() {
            return refuse(locked(&name));
        }
        if let Err(m) = guard(path) {
            return refuse(m);
        }
        let doc = Document::parse(loaded.text.clone(), defaults);
        let result = match heading {
            Some(r) => {
                // The heading must still be where the reference says, else the outline changed; then the
                // basis, as `preflight_disk` does for moves. A refusal refreshes the entry from this load.
                let stale = |w: &mut Self, m: String, cx: &mut Context<Self>| {
                    w.entry_after_write(path, Arc::from(loaded.text.as_str()), &loaded.disk, cx);
                    refuse(m)
                };
                let Some(idx) = org_core::heading_matching(&doc.outline, &doc.text, r.offset, &r.olpath) else {
                    return stale(self, OUTLINE_CHANGED.into(), cx);
                };
                match &r.basis {
                    crate::outline_move::Basis::Disk { len, mtime }
                        if loaded.disk.len == *len && crate::outline_move::mtime_of(&loaded.disk) == *mtime => {}
                    crate::outline_move::Basis::Disk { .. } => {
                        return stale(self, format!("{name} changed on disk; nothing was changed"), cx);
                    }
                    _ => return stale(self, OUTLINE_CHANGED.into(), cx),
                }
                org_core::update_properties(&doc, idx, &style_changes(c)).map(|o| o.splices).map_err(|_| ())
            }
            None => org_core::update_file_properties(&doc, &style_changes(c)).map_err(|_| ()),
        };
        let splices = match result {
            Ok(s) => s,
            Err(()) => {
                return refuse(format!(
                    "Could not change {name}: not a valid icon or colour"
                ));
            }
        };
        if splices.is_empty() {
            return Err(StyleOutcome::Unchanged);
        }
        let text = org_core::apply_splices(&doc.text, &splices);
        before_door(path);
        if self.find_tab(path, cx).is_some() {
            return refuse(format!("{name} is being opened; try again"));
        }
        Ok(ClosedPlan {
            text,
            expect: Expect::File(loaded.disk),
        })
    }

    fn finish_style(
        &mut self,
        path: &Path,
        o: StyleOutcome,
        wrote: Option<(String, org_store::Disk)>,
        cx: &mut Context<Self>,
    ) -> StyleOutcome {
        self.pending.remove(path);
        if let Some((text, disk)) = wrote {
            self.entry_after_write(path, Arc::from(text.as_str()), &disk, cx);
        }
        if let StyleOutcome::Refused(m) = &o {
            self.message(m.clone(), cx);
        }
        o
    }
}

impl Workspace {
    /// Opens the picker for `target` at the last row menu's position (or under the tab bar).
    pub fn open_style_picker(
        &mut self,
        target: StyleTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choice = self.current_style_choice(&target, cx);
        let (ws, palette) = (cx.weak_entity(), self.palette.clone());
        let picker =
            cx.new(|cx| crate::icon_picker::IconPicker::new(target, choice, ws, palette, cx));
        picker.focus_handle(cx).focus(window, cx);
        let sub = cx.subscribe_in(&picker, window, |w, _, _: &DismissEvent, window, cx| {
            w.close_style_picker(window, cx)
        });
        self.style_picker = Some((picker, sub, self.style_pos));
        cx.notify();
    }

    pub fn style_picker(&self) -> Option<Entity<crate::icon_picker::IconPicker>> {
        self.style_picker.as_ref().map(|(p, _, _)| p.clone())
    }

    pub(crate) fn close_style_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((p, _, _)) = self.style_picker.take() {
            if p.focus_handle(cx).contains_focused(window, cx) {
                self.focus.focus(window, cx);
            }
            cx.notify();
        }
    }

    /// The picker for a path from a row menu or Embark: a folder under the root is a folder target.
    pub fn open_style_picker_for_path(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = if path.is_dir() {
            match path.strip_prefix(&self.root) {
                Ok(rel) if !rel.as_os_str().is_empty() => StyleTarget::Folder(rel.to_path_buf()),
                _ => return,
            }
        } else {
            if let Err(m) = self.note_check(path) {
                self.message(m, cx);
                return;
            }
            StyleTarget::File(path.to_path_buf())
        };
        self.open_style_picker(target, window, cx);
    }

    /// `app::icon_and_colour`: the picker for the active tab's file.
    pub fn icon_and_colour_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.active_path(cx) {
            Some(p) => {
                let full = if p.is_absolute() {
                    p
                } else {
                    self.root.join(p)
                };
                self.style_pos = point(px(self.side_width() + 24.), px(80.));
                self.open_style_picker(StyleTarget::File(full), window, cx);
            }
            None => self.message("No file", cx),
        }
    }

    /// The target's reference as of now: an open file resolves offset and outline path in the live buffer; a
    /// closed one re-reads the index and keeps the entry only if its outline path still matches. `None` means
    /// the heading is gone.
    pub fn retake_heading(&self, r: &crate::outline_move::HeadingRef, cx: &App) -> Option<crate::outline_move::HeadingRef> {
        if let Some(ed) = self.find_tab_editor(&r.path, cx) {
            let idx = {
                let doc = ed.read(cx).document(cx);
                org_core::heading_matching(&doc.outline, &doc.text, r.offset, &r.olpath)?
            };
            return self.buffer_heading_ref(&r.path, idx, cx);
        }
        let rel = r.path.strip_prefix(&self.root).ok()?;
        let n = self.indexed_heading_ref(rel, r.offset, cx)?;
        (n.olpath == r.olpath).then_some(n)
    }

    /// `app::heading_icon_and_colour`: the picker for the heading at the caret of the active tab.
    pub fn heading_icon_and_colour_at_point(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.active_path(cx) else {
            self.message("No file", cx);
            return;
        };
        let full = if p.is_absolute() { p } else { self.root.join(p) };
        let Some(ed) = self.find_tab_editor(&full, cx) else {
            self.message("No file", cx);
            return;
        };
        let idx = {
            let e = ed.read(cx);
            org_core::heading_index_at(&e.document(cx).outline, e.point())
        };
        let Some(r) = idx.and_then(|i| self.buffer_heading_ref(&full, i, cx)) else {
            self.message("No heading at point", cx);
            return;
        };
        self.style_pos = point(px(self.side_width() + 24.), px(80.));
        self.open_style_picker(StyleTarget::Heading(r), window, cx);
    }
}
