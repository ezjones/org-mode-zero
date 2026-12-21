//! File and heading opening, navigation history, dock/tab orchestration, view subscriptions, and tab lifecycle.
use super::{JumpTo, PromptKind, Workspace};
use crate::dock::{TabContent, TabPanel};
use crate::nav::Place;
use crate::open::{read_document, OpenError, Opened};
use crate::settings_page::{Section, SettingsPage};
use crate::sidebar_rows;
use crate::theme;
use crate::view_memory;
use en_editor::{EditorEvent, OrgEditor};
use gpui_kit::component::dock::{panel_handle, DockPlacement, InsertTarget, NodeId, PaneRef, PanelId};
use gpui_kit::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

impl Workspace {
    /// `app::open_file`: asks for files and opens each as a tab (a file outside the root is not indexed).
    pub fn prompt_open_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let task = (self.prompt.clone())(PromptKind::Files, cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(paths) = task.await else { return };
            this.update_in(cx, |w, window, cx| {
                for p in paths {
                    w.open_file(&p, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// `app::open_folder`: asks for a folder and makes it the root.
    pub fn prompt_open_folder(&mut self, cx: &mut Context<Self>) {
        let task = (self.prompt.clone())(PromptKind::Folder, cx);
        cx.spawn(async move |this, cx| {
            let Some(dir) = task.await.and_then(|v| v.into_iter().next()) else { return };
            this.update(cx, |w, cx| w.open_folder_at(dir, cx)).ok();
        })
        .detach();
    }

    /// The icon and colour of the file at `path` (from its index entry), for its tab.
    pub fn tab_style(&self, path: &Path) -> Option<crate::item_style::ItemStyle> {
        let f = self.index.as_ref()?.files.get(path.strip_prefix(&self.root).ok()?)?;
        crate::item_style::style_of(f.icon.as_deref(), f.color.as_deref())
    }

    /// `tab_style` for the tab panel with this id.
    pub(crate) fn tab_style_of_panel(&self, id: PanelId, cx: &App) -> Option<crate::item_style::ItemStyle> {
        let p = self.panels.iter().find(|p| PanelId::from(p.entity_id()) == id)?;
        self.tab_style(p.read(cx).path()?)
    }

    pub(crate) fn active_rel(&self, cx: &App) -> Option<PathBuf> {
        let ed = self.editor.as_ref()?.read(cx);
        Some(ed.path(cx)?.strip_prefix(&self.root).ok()?.to_path_buf())
    }

    pub fn can_go_back(&self) -> bool {
        self.history.can_go_back()
    }

    pub fn can_go_forward(&self) -> bool {
        self.history.can_go_forward()
    }

    pub fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.history.back().cloned() {
            self.go_to(p, window, cx);
        }
    }

    pub fn go_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.history.forward().cloned() {
            self.go_to(p, window, cx);
        }
    }

    /// Re-opens a place's tab and jumps to its heading (through the pending jump while the file is still opening).
    fn go_to(&mut self, p: Place, window: &mut Window, cx: &mut Context<Self>) {
        let full = self.root.join(&p.rel);
        self.no_visit_if_new(&full, cx);
        if let Some(offset) = p.offset {
            self.jump = Some((full.clone(), JumpTo::Point(offset), false));
        }
        self.open_file(&full, window, cx);
        self.take_jump(&full, window, cx);
        cx.notify();
    }

    /// The tab `path` is about to get (none open) is not a visit of its own.
    pub(super) fn no_visit_if_new(&mut self, path: &Path, cx: &App) {
        if self.find_tab(path, cx).is_none() {
            self.no_visit.insert(path.to_path_buf());
        }
    }

    /// The file at `old` now lives at `new`: every table keyed by its path follows (tabs, editors, file state,
    /// timers, jumps, fold memory, history, the sidebar's open rows). The index and the corpus are `file_move`'s.
    pub(crate) fn retarget_path(&mut self, old: &Path, new: &Path, cx: &mut Context<Self>) {
        fn rekey<V>(m: &mut BTreeMap<PathBuf, V>, old: &Path, new: &Path) {
            if let Some(v) = m.remove(old) {
                m.insert(new.to_path_buf(), v);
            }
        }
        rekey(&mut self.files, old, new);
        rekey(&mut self.lossy, old, new);
        rekey(&mut self.indexed_version, old, new);
        if let Some(n) = self.idle.remove(old) {
            self.idle.insert(new.to_path_buf(), n);
        }
        if let Some(n) = self.live_ticks.remove(old) {
            self.live_ticks.insert(new.to_path_buf(), n);
        }
        if self.no_visit.remove(old) {
            self.no_visit.insert(new.to_path_buf());
        }
        if self.pending.remove(old) {
            self.pending.insert(new.to_path_buf());
        }
        if let Some((p, _, _)) = self.jump.as_mut().filter(|(p, _, _)| p == old) {
            *p = new.to_path_buf();
        }
        if let Some((p, _)) = self.other_after.as_mut().filter(|(p, _)| p == old) {
            *p = new.to_path_buf();
        }
        for panel in self.live(cx) {
            if panel.read(cx).path() != Some(old) {
                continue;
            }
            panel.update(cx, |p, _| p.path = Some(new.to_path_buf()));
            if let Some(ed) = panel.read(cx).editor().cloned() {
                if ed.read(cx).path(cx).map(PathBuf::as_path) == Some(old) {
                    ed.update(cx, |e, cx| e.set_path(new.to_path_buf(), cx));
                }
            }
        }
        if let (Ok(o), Ok(n)) = (old.strip_prefix(&self.root), new.strip_prefix(&self.root)) {
            view_memory::rekey(&mut self.memory, &self.root, o, n);
            self.history.retarget(o, n);
            sidebar_rows::retarget_open(&mut self.open, o, n);
        }
        self.sync_active(cx);
    }

    pub(super) fn visit(&mut self, full: &Path, offset: Option<usize>) {
        if let Ok(rel) = full.strip_prefix(&self.root) {
            self.history.visit(Place { rel: rel.to_path_buf(), offset });
        }
    }

    /// Records the place `raw` of the active editor's file in the back/forward history (the exact offset).
    pub(crate) fn record_place(&mut self, raw: usize, cx: &App) {
        let Some(ed) = self.editor.clone() else { return };
        let ed = ed.read(cx);
        let Some(path) = ed.path(cx).cloned() else { return };
        self.visit(&path, Some(raw));
    }

    /// Titles of the open tabs (files and pages), in open order.
    pub fn tab_titles(&self, cx: &App) -> Vec<String> {
        self.live(cx).iter().map(|p| p.read(cx).label(cx)).collect()
    }

    /// Whether the active tab is the Settings page.
    pub fn settings_active(&self, cx: &App) -> bool {
        self.focused_panel(cx).is_some_and(|p| matches!(p.read(cx).content, TabContent::Settings(_)))
    }

    /// The open Settings page, if any.
    pub fn settings_page(&self, cx: &App) -> Option<Entity<SettingsPage>> {
        self.live(cx).into_iter().find_map(|p| match &p.read(cx).content {
            TabContent::Settings(s) => Some(s.clone()),
            _ => None,
        })
    }

    /// Opens the Settings tab (at most one; focused when already open), optionally scrolled to `section`.
    pub fn open_settings(&mut self, section: Option<Section>, window: &mut Window, cx: &mut Context<Self>) {
        let existing = self
            .live(cx)
            .into_iter()
            .find(|p| matches!(p.read(cx).content, TabContent::Settings(_)));
        let panel = match existing {
            Some(p) => p,
            None => {
                let ws = cx.weak_entity();
                let page = cx.new(|cx| SettingsPage::new(ws.clone(), cx));
                let panel = cx.new(|cx| TabPanel::new(TabContent::Settings(page), None, ws, window, cx));
                self.panels.push(panel.clone());
                self.place(&panel, window, cx);
                panel
            }
        };
        if let TabContent::Settings(page) = panel.read(cx).content.clone() {
            page.update(cx, |p, cx| p.request(section, cx));
        }
        self.reveal(&panel, window, cx);
    }

    /// The active tab's Collect view, if it is one.
    pub fn collect_view(&self, cx: &App) -> Option<Entity<crate::collect_view::CollectView>> {
        match &self.focused_panel(cx)?.read(cx).content {
            TabContent::Collect(c) => Some(c.clone()),
            _ => None,
        }
    }

    /// Opens a `*Collect: <prompt>*` tab holding `rows`.
    pub fn open_collect(&mut self, prompt: &str, rows: Vec<crate::completing::Candidate>, window: &mut Window, cx: &mut Context<Self>) {
        let ws = cx.weak_entity();
        let view = cx.new(|cx| crate::collect_view::CollectView::new(ws.clone(), prompt, rows, cx));
        let panel = cx.new(|cx| TabPanel::new(TabContent::Collect(view), None, ws, window, cx));
        self.panels.push(panel.clone());
        self.place(&panel, window, cx);
        self.reveal(&panel, window, cx);
    }

    /// The offset of the heading the index knows at `offset` (in `full`) as it is in the open tab's live outline:
    /// found by outline path (the first equal one); the index offset itself when the file is not open or no
    /// live heading matches.
    pub(super) fn live_heading_offset(&self, full: &Path, offset: usize, cx: &App) -> usize {
        let Some(ed) = self.find_tab(full, cx).and_then(|p| p.read(cx).editor().cloned()) else { return offset };
        let Ok(rel) = full.strip_prefix(&self.root) else { return offset };
        let Some(h) = self.index.as_ref().and_then(|ix| ix.files.get(rel)).and_then(|f| f.headings.iter().find(|h| h.offset == offset)) else {
            return offset;
        };
        let ed = ed.read(cx);
        let doc = ed.document(cx);
        (0..doc.outline.headlines.len())
            .find(|&i| org_core::outline_path(&doc.outline, &doc.text, i) == h.olpath.iter().map(String::as_str).collect::<Vec<_>>())
            .map_or(offset, |i| doc.outline.headlines[i].line_start)
    }

    /// Opens `path` at heading `offset`, narrowed to it or not.
    pub fn open_heading(&mut self, path: &Path, offset: usize, narrow: bool, window: &mut Window, cx: &mut Context<Self>) {
        let full = if path.is_absolute() { path.to_path_buf() } else { self.root.join(path) };
        self.visit(&full, Some(offset));
        self.no_visit_if_new(&full, cx);
        let live = self.live_heading_offset(&full, offset, cx);
        self.open_file(&full, window, cx);
        self.jump = Some((full.clone(), JumpTo::Heading(live), narrow));
        self.take_jump(&full, window, cx);
    }

    /// Opens `path` at the heading an agenda row names: at landing the heading is the one at `offset` with this
    /// outline path, else the nearest one with an equal outline path, else the heading around `offset`.
    pub(crate) fn open_heading_checked(&mut self, path: &Path, offset: usize, olpath: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let full = if path.is_absolute() { path.to_path_buf() } else { self.root.join(path) };
        self.visit(&full, Some(offset));
        self.no_visit_if_new(&full, cx);
        self.open_file(&full, window, cx);
        self.jump = Some((full.clone(), JumpTo::Heading(offset), false));
        self.jump_olpath = Some((full.clone(), olpath));
        self.take_jump(&full, window, cx);
    }

    /// `open_heading_checked` in the other pane.
    pub(crate) fn open_heading_checked_other(&mut self, path: &Path, offset: usize, olpath: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let full = if path.is_absolute() { path.to_path_buf() } else { self.root.join(path) };
        self.jump_olpath = Some((full.clone(), olpath));
        self.show_in_other_pane(&full, Some(JumpTo::Heading(offset)), window, cx);
    }

    /// Shows the sidebar and opens `path` (at a heading) so the sidebar's row follows it.
    pub(crate) fn reveal_in_sidebar(&mut self, path: &Path, offset: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sidebar_visible() {
            self.toggle_sidebar(cx);
        }
        match offset {
            Some(o) => self.open_at(path, JumpTo::Heading(o), window, cx),
            None => self.open_file(path, window, cx),
        }
    }

    /// Opens `path` and jumps to `to`, recording the visit with the owning heading's offset.
    pub fn open_at(&mut self, path: &Path, to: JumpTo, window: &mut Window, cx: &mut Context<Self>) {
        let full = if path.is_absolute() { path.to_path_buf() } else { self.root.join(path) };
        self.visit_jump(&full, &to, cx);
        self.open_file(&full, window, cx);
        self.jump = Some((full.clone(), to, false));
        self.take_jump(&full, window, cx);
    }

    /// The jump `take_jump` makes once `full` has a tab.
    pub(crate) fn set_jump(&mut self, full: PathBuf, to: JumpTo) {
        self.jump = Some((full, to, false));
    }

    /// Records the visit a jump to `to` in `full` is about to make, with the owning heading's offset.
    pub(crate) fn visit_jump(&mut self, full: &Path, to: &JumpTo, cx: &App) {
        let owner = match to {
            JumpTo::Heading(o) => Some(*o),
            JumpTo::Search(_) | JumpTo::Line(_) | JumpTo::Open => None,
            JumpTo::Point(o) => full.strip_prefix(&self.root).ok().and_then(|rel| {
                let f = self.index()?.files.get(rel)?;
                f.headings.iter().rev().find(|h| h.offset <= *o).map(|h| h.offset)
            }),
        };
        self.visit(full, owner);
        self.no_visit_if_new(full, cx);
    }

    /// Applies the pending heading jump when `path`'s tab exists; otherwise it waits for `opened`.
    pub(crate) fn take_jump(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if !self.jump.as_ref().is_some_and(|(p, _, _)| p == path) {
            return;
        }
        let Some(panel) = self.find_tab(path, cx) else { return };
        let Some((_, to, narrow)) = self.jump.take() else { return };
        let check = self.jump_olpath.take().filter(|(p, _)| p == path).map(|(_, o)| o);
        let Some(ed) = panel.read(cx).editor().cloned() else { return };
        match to {
            JumpTo::Heading(offset) => {
                let doc = ed.read(cx).document(cx);
                let idx = match &check {
                    Some(olpath) => crate::agenda_actions::resolve_jump(doc, offset, olpath),
                    None => org_core::heading_index_at(&doc.outline, offset),
                };
                if let Some(idx) = idx {
                    ed.update(cx, |e, cx| if narrow { e.narrow_to_heading(idx, cx) } else { e.jump_to_heading(idx, cx) });
                }
            }
            JumpTo::Point(offset) => ed.update(cx, |e, cx| e.reveal_point(offset, 1.0 / 3.0, cx)),
            JumpTo::Line(n) => {
                let at = crate::links::line_start(ed.read(cx).text(cx), n);
                ed.update(cx, |e, cx| e.reveal_point(at, 1.0 / 3.0, cx));
            }
            JumpTo::Search(s) => self.jump_search(&ed, &s, cx),
            JumpTo::Open => {}
        }
        ed.read(cx).focus_handle().clone().focus(window, cx);
        cx.notify();
    }

    /// Moves `ed`'s point to where `search` lands in its document (`org_core::find_search`); a miss echoes Org's text.
    pub(crate) fn jump_search(&mut self, ed: &Entity<OrgEditor>, search: &str, cx: &mut Context<Self>) {
        match org_core::find_search(ed.read(cx).document(cx), search) {
            Ok(org_core::SearchHit::Heading(i)) => {
                let narrow = self.settings.follow_link_narrows;
                ed.update(cx, |e, cx| if narrow { e.narrow_to_heading(i, cx) } else { e.jump_to_heading(i, cx) })
            }
            Ok(org_core::SearchHit::Offset(o)) => ed.update(cx, |e, cx| e.reveal_point(o, 1.0 / 3.0, cx)),
            Err(m) => self.message(m, cx),
        }
    }

    /// Opens `path` (relative to the root unless absolute) in the focused pane: its tab there is selected, else
    /// a file open elsewhere gets a new view there. Otherwise the file is read and parsed off the UI thread; its
    /// tab appears when the parse is done.
    pub fn open_file(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let full = if path.is_absolute() { path.to_path_buf() } else { self.root.join(path) };
        self.other_after.take_if(|(p, _)| *p == full);
        if !self.show_here(&full, window, cx) {
            self.read_file(full, window, cx);
        }
    }

    /// Starts reading `full` (a file with no view), unless that read is under way.
    pub(crate) fn read_file(&mut self, full: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pending.insert(full.clone()) {
            return;
        }
        let read_path = full.clone();
        let defaults = self.defaults();
        let task = cx.background_spawn(async move { read_document(&read_path, &defaults) });
        cx.spawn_in(window, async move |this, cx| {
            let r = task.await;
            this.update_in(cx, |w, window, cx| w.opened(full, r, window, cx)).ok();
        })
        .detach();
    }

    pub(crate) fn opened(&mut self, path: PathBuf, r: Result<Opened, OpenError>, window: &mut Window, cx: &mut Context<Self>) {
        self.pending.remove(&path);
        let other = self.other_after.take_if(|(p, _)| *p == path).map(|(_, from)| from);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match r {
            Ok(o) => {
                if let Some(panel) = self.find_tab(&path, cx) {
                    self.reveal(&panel, window, cx);
                    return self.take_jump(&path, window, cx);
                }
                if o.lossy {
                    self.lossy.insert(
                        path.clone(),
                        format!("Not UTF-8: {name} (shown read-only; \u{FFFD} marks bad bytes)"),
                    );
                }
                self.files.insert(path.clone(), crate::saving::FileState::opened(o.disk.clone(), o.lossy));
                self.check_lock(&path, cx);
                let rel = path.strip_prefix(&self.root).unwrap_or(&path);
                let initial = view_memory::initial_for(
                    &self.memory,
                    &self.root,
                    rel,
                    &o.doc.text,
                    &o.doc.settings,
                    self.settings.default_fold.clone(),
                );
                let th = theme::editor_theme(&self.palette.get(), px(self.settings.text_size), &self.settings.todo_faces);
                let lossy = o.lossy;
                let disk = o.disk.clone();
                let defaults = self.defaults();
                let ed = cx.new(|cx| {
                    let mut e = OrgEditor::new(o.doc, Some(path.clone()), initial, th, cx);
                    e.set_defaults(defaults, cx);
                    e.set_read_only(lossy, cx);
                    self.setup_view(&mut e, cx);
                    e
                });
                let panel = self.editor_panel(&ed, path.clone(), window, cx);
                if !self.no_visit.remove(&path) {
                    self.visit(&path, None);
                }
                self.record_choice("file", &path.to_string_lossy(), cx);
                self.panels.push(panel.clone());
                match other.and_then(|from| self.other_pane_of(from, cx)) {
                    Some((node, split)) => self.place_in_pane(&panel, node, split, window, cx),
                    None => self.place(&panel, window, cx),
                }
                self.reveal(&panel, window, cx);
                self.take_jump(&path, window, cx);
                self.index_version_at_open(&path, &disk, &ed, cx);
            }
            Err(OpenError::Io(_, e)) => {
                self.no_visit.remove(&path);
                if self.jump.as_ref().is_some_and(|(p, _, _)| *p == path) {
                    self.jump = None;
                    self.jump_olpath = None;
                }
                self.file_note = Some(format!("Cannot open {name}: {e}"));
                cx.notify();
            }
        }
    }

    /// What every file view gets from the settings (buffer-level things are the opener's job).
    pub(crate) fn setup_view(&self, e: &mut OrgEditor, cx: &mut Context<OrgEditor>) {
        e.set_heading_marks(crate::item_style::heading_marks(self.palette.clone()), cx);
        e.set_display(self.display_options(), cx);
        e.set_measure(self.settings.measure_px, cx);
        e.set_caret_style(self.settings.cursor_style, cx);
        e.set_caret_blink(self.settings.cursor_blink, cx);
        e.set_caret_smooth(self.settings.cursor_smooth, cx);
        e.set_fade(self.zen && self.settings.fade, cx);
        e.set_tab_fold(self.settings.tab_fold);
        e.set_fold_fx(Some(crate::fold_motion::hook()));
        e.set_list_fx(Some(crate::list_motion::hook()));
        e.set_reveal_fx(Some(crate::reveal_motion::hook()));
        e.set_move_fx(Some(crate::move_motion::hook()));
    }

    /// The tab for a file view, with the workspace listening to it; the caller puts it in the dock.
    pub(crate) fn editor_panel(&mut self, ed: &Entity<OrgEditor>, path: impl Into<Option<PathBuf>>, window: &mut Window, cx: &mut Context<Self>) -> Entity<TabPanel> {
        cx.subscribe(ed, |w, _, ev: &en_editor::MotionEvent, cx| w.sidebar_moved(ev, cx)).detach();
        self.watch_view(ed, cx);
        let ws = cx.weak_entity();
        let panel = cx.new(|cx| TabPanel::new(TabContent::Editor(ed.clone()), path.into(), ws, window, cx));
        self.watch_tab_dot(&panel, ed, cx);
        panel
    }

    /// One subscription per view, for its lifetime: what the workspace must hear from a view whether or not it
    /// is the active one. The command events stay on `sync_active`'s subscription.
    fn watch_view(&mut self, ed: &Entity<OrgEditor>, cx: &mut Context<Self>) {
        cx.subscribe(ed, |w, ed, ev: &EditorEvent, cx| {
            if matches!(ev, EditorEvent::PointMoved { .. } | EditorEvent::ViewChanged) {
                if let Some(outline) = w.outline_pane(cx) {
                    outline.update(cx, |o, cx| o.heard(&ed, cx));
                }
            }
            match ev {
                EditorEvent::Edited { .. } => {
                    if let Some(p) = ed.read(cx).path(cx).cloned() {
                        w.restart_idle_for(p.clone(), cx);
                        if w.agenda_visible(cx) {
                            w.restart_live_for(p.clone(), cx);
                        }
                        w.sync_style_from_buffer(&p, &ed, cx); // undo or redo of a style pick
                        if matches!(ed.read(cx).last_edit_kind(), Some(en_editor::EditKind::Undo | en_editor::EditKind::Redo)) {
                            w.refresh_from_buffer(&p, cx); // a heading's icon or colour may have come or gone
                        }
                    }
                }
                EditorEvent::PointMoved { .. } => {}
                EditorEvent::LinkHover { target: Some(t), anchor } => w.link_hover(&ed, t.clone(), *anchor, cx),
                EditorEvent::LinkHover { target: None, .. } => w.link_leave(cx),
                // A drag between panes is heard from whichever view it is over, focused or not.
                EditorEvent::HeadingDragStart { heading, version } => {
                    w.pane_drag_cancel(cx);
                    if let Some(p) = w.panel_of_view(&ed, cx).filter(|_| ed.read(cx).version(cx) == *version) {
                        w.pane_drag_start(&p, *heading, cx);
                    }
                    return;
                }
                EditorEvent::HeadingHover { row, frac } => {
                    if let Some(p) = w.panel_of_view(&ed, cx) {
                        w.pane_hover(&p, *row, *frac, cx);
                    }
                    return;
                }
                EditorEvent::HeadingDrop { row } => {
                    if let Some(p) = w.panel_of_view(&ed, cx) {
                        w.pane_drop(&p, *row, cx).detach();
                    }
                    return;
                }
                _ => return,
            }
            w.refresh_selected(cx);
            cx.notify();
        })
        .detach();
    }

    /// The tab showing the view `ed`.
    fn panel_of_view(&self, ed: &Entity<OrgEditor>, cx: &App) -> Option<Entity<TabPanel>> {
        self.live(cx).into_iter().find(|p| p.read(cx).editor() == Some(ed))
    }

    /// The tab's dirty dot fades when its file turns dirty or clean.
    fn watch_tab_dot(&mut self, panel: &Entity<TabPanel>, ed: &Entity<OrgEditor>, cx: &mut Context<Self>) {
        let id = PanelId::from(panel.entity_id());
        self.tab_motion.watch_dot(id, ed.read(cx).is_dirty(cx));
        cx.observe(ed, move |w, ed, cx| w.flip_tab_dot(id, &ed, cx)).detach();
        // A save of another view's does not notify this one: the buffer says so.
        let buffer = ed.read(cx).buffer().clone();
        let view = ed.downgrade();
        cx.subscribe(&buffer, move |w, _, _: &en_editor::BufferEvent, cx| {
            if let Some(ed) = view.upgrade() {
                w.flip_tab_dot(id, &ed, cx);
            }
        })
        .detach();
    }

    fn flip_tab_dot(&mut self, id: PanelId, ed: &Entity<OrgEditor>, cx: &mut Context<Self>) {
        let ed = ed.read(cx);
        let dirty = ed.is_dirty(cx);
        if !self.tab_motion.dot_flipped(id, dirty) {
            return;
        }
        let name = ed.path(cx).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        self.tab_motion.dot_changed(id, &name, dirty, cx);
    }

    /// The panels the dock still holds, in open order (tests read titles and editors from them).
    pub fn panels_for_test(&self, cx: &App) -> Vec<Entity<TabPanel>> {
        self.live(cx)
    }

    /// The panels the dock still holds, in open order.
    pub(crate) fn live(&self, cx: &App) -> Vec<Entity<TabPanel>> {
        let dock = self.dock.read(cx);
        self.panels.iter().filter(|p| dock.panel(PanelId::from(p.entity_id())).is_some()).cloned().collect()
    }

    pub(crate) fn live_panels(&self, cx: &App) -> Vec<Entity<TabPanel>> {
        self.live(cx)
    }

    pub(crate) fn find_tab_editor(&self, path: &Path, cx: &App) -> Option<Entity<OrgEditor>> {
        self.view_for(path, cx)
    }

    pub(crate) fn find_tab(&self, path: &Path, cx: &App) -> Option<Entity<TabPanel>> {
        self.panel_for(path, cx)
    }

    /// The panel that last held focus, else any panel the dock holds.
    pub(crate) fn focused_panel(&self, cx: &App) -> Option<Entity<TabPanel>> {
        let live = self.live(cx);
        live.iter().find(|p| Some(p.entity_id()) == self.focused).cloned().or_else(|| live.into_iter().next())
    }

    /// Full paths of the open tabs, in open order.
    pub fn tab_paths(&self, cx: &App) -> Vec<PathBuf> {
        self.live(cx).iter().filter_map(|p| p.read(cx).path().map(Path::to_path_buf)).collect()
    }

    /// The file of the active tab.
    pub fn active_path(&self, cx: &App) -> Option<PathBuf> {
        self.focused_panel(cx).and_then(|p| p.read(cx).path().map(Path::to_path_buf))
    }

    /// (every group's node, the panels and active index of `node`).
    fn group_shape(&self, node: Option<NodeId>, cx: &App) -> (usize, Vec<PanelId>, usize) {
        let Some(tree) = self.dock.read(cx).layout(DockPlacement::Center) else { return (0, vec![], 0) };
        let (mut groups, mut mine, mut active) = (0, vec![], 0);
        tree.root().walk(&mut |n| {
            if let PaneRef::Tabs { panels, active_ix } = n.kind() {
                groups += 1;
                if Some(n.id()) == node {
                    mine = panels.to_vec();
                    active = active_ix;
                }
            }
        });
        (groups, mine, active)
    }

    pub(crate) fn group_node_of(&self, p: &Entity<TabPanel>, cx: &App) -> Option<NodeId> {
        self.group_of(p, cx)
    }

    pub(crate) fn reveal_panel(&mut self, p: &Entity<TabPanel>, window: &mut Window, cx: &mut Context<Self>) {
        self.reveal(p, window, cx)
    }

    fn group_of(&self, p: &Entity<TabPanel>, cx: &App) -> Option<NodeId> {
        self.dock.read(cx).layout(DockPlacement::Center)?.find_panel_node(PanelId::from(p.entity_id()))
    }

    /// How many tab groups (panes) the dock has.
    pub fn group_count(&self, cx: &App) -> usize {
        self.group_shape(None, cx).0
    }

    /// Puts a new panel in the dock: as a tab of the focused group; no group yet, the dock starts one.
    pub(crate) fn place(&mut self, panel: &Entity<TabPanel>, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.file_side_panel(cx).and_then(|f| {
            let node = self.group_of(&f, cx)?;
            // Only the outline is left: the new tab gets a pane of its own beside it.
            Some(match f.read(cx).content {
                TabContent::Outline(_) => InsertTarget::Split { node, placement: gpui_kit::base::Placement::Left, size: None },
                _ => InsertTarget::Tabs { node, ix: None, activate: true },
            })
        });
        self.add_to_dock(panel, target, window, cx);
    }

    /// Puts a new panel in the dock as the tab after `after`, in its pane.
    pub(crate) fn place_after(&mut self, panel: &Entity<TabPanel>, after: &Entity<TabPanel>, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.group_of(after, cx).and_then(|node| {
            let (_, mine, _) = self.group_shape(Some(node), cx);
            let at = mine.iter().position(|m| *m == PanelId::from(after.entity_id()))?;
            Some(InsertTarget::Tabs { node, ix: Some(at + 1), activate: true })
        });
        self.add_to_dock(panel, target, window, cx);
    }

    /// Adds a new panel to the dock and moves it to `target`.
    pub(crate) fn add_to_dock(&mut self, panel: &Entity<TabPanel>, target: Option<InsertTarget>, window: &mut Window, cx: &mut Context<Self>) {
        let id = PanelId::from(panel.entity_id());
        self.tab_motion.opened(id, panel.read(cx).label(cx), cx);
        let handle = panel_handle(panel.clone());
        self.dock.update(cx, |d, cx| {
            d.add_panel_view(handle, DockPlacement::Center, None, window, cx);
            if let Some(target) = target {
                d.move_panel(id, target, window, cx);
            }
        });
    }

    /// Shows a panel the dock holds and gives it focus.
    /// Brings tab number `ix` (in open order) to the front and focuses it.
    pub(crate) fn activate_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.live(cx).get(ix).cloned() {
            self.reveal(&panel, window, cx);
        }
    }

    /// A tab chosen by name (`C-x b`, search): a file's tab stands for its buffer and opens in the focused pane
    /// like any file; a page's tab is brought to the front where it is.
    pub(crate) fn switch_to_tab(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.live(cx).get(ix).and_then(|p| p.read(cx).path().map(Path::to_path_buf)) {
            Some(path) => self.open_file(&path, window, cx),
            None => self.activate_tab(ix, window, cx),
        }
    }

    fn reveal(&mut self, panel: &Entity<TabPanel>, window: &mut Window, cx: &mut Context<Self>) {
        let id = PanelId::from(panel.entity_id());
        self.dock.update(cx, |d, cx| d.select_panel(id, window, cx));
        panel.read(cx).focus.clone().focus(window, cx);
        self.focused = Some(panel.entity_id());
        self.note_focus(panel.entity_id());
        self.sync_active(cx);
    }

    /// Forgets the tabs the dock no longer has. Every removal passes here, so a reader that left lets
    /// go of its compiles and images at once, whoever still holds the entity.
    pub(crate) fn drop_panels(&mut self, cx: &mut Context<Self>) {
        let live = self.live(cx);
        for p in self.panels.iter().filter(|p| !live.contains(p)) {
            if let TabContent::Preview(r) = p.read(cx).content.clone() {
                r.update(cx, |r, cx| r.close(cx));
            }
        }
        self.panels = live;
    }

    /// Follows the active tab: the editor, the "Not UTF-8" bar and status, and the list of live panels.
    pub(crate) fn sync_active(&mut self, cx: &mut Context<Self>) {
        self.drop_panels(cx);
        self.focus_order.retain(|f| self.panels.iter().any(|p| p.entity_id() == *f));
        let active = self.focused_panel(cx);
        self.editor = active.as_ref().and_then(|p| p.read(cx).editor().cloned());
        let ed_id = self.editor.as_ref().map(|e| e.entity_id());
        if ed_id != self.sub_of {
            self.sub_of = ed_id;
            self.link_dismiss(cx);
            if let Some(bar) = self.find.take() {
                // The active tab changed under an open find: end it, keeping the place.
                let old = bar.read(cx).editor().clone();
                old.update(cx, |e, cx| e.find_end(true, cx));
            }
            self.editor_sub = self.editor.as_ref().map(|e| {
                cx.subscribe(e, |w, ed, ev: &EditorEvent, cx| {
                    match ev {
                        // Every view's own subscription handles these (`watch_view`).
                        EditorEvent::Edited { .. } | EditorEvent::PointMoved { .. } => return,
                        EditorEvent::HeadingDragStart { .. } | EditorEvent::HeadingHover { .. } | EditorEvent::HeadingDrop { .. } => return,
                        EditorEvent::Message(m) => w.message(m.clone(), cx),
                        EditorEvent::Todo { heading, how } => crate::todo_ui::run(w, &ed, *heading, how.clone(), cx),
                        EditorEvent::EditTodoKeywords => crate::todo_ui::edit_keywords(w, &ed, cx),
                        EditorEvent::Refile { heading } => crate::refile_ui::open(w, &ed, *heading, cx),
                        EditorEvent::FollowLink { target } => crate::links::follow(w, &ed, target.clone(), cx),
                        // Taken by the per-editor subscription (a split pane's editor hovers too).
                        EditorEvent::LinkHover { .. } => return,
                        EditorEvent::AskDate { purpose, version, at } => crate::date_prompt::ask_date(w, &ed, *purpose, *version, *at, cx),
                        EditorEvent::AskPriority { version, .. } => crate::date_prompt::ask_priority(w, &ed, *version, cx),
                        EditorEvent::AskTableSize { version, .. } => crate::date_prompt::ask_table_size(w, &ed, *version, cx),
                        EditorEvent::OutlineChanged => {
                            if let Some(p) = ed.read(cx).path(cx).cloned() {
                                w.refresh_from_buffer(&p, cx);
                            }
                        }
                        // `stats_watch.rs` has its own subscription; `Edited` already redraws.
                        EditorEvent::Reparsed { .. } => return,
                        _ => {}
                    }
                    w.refresh_selected(cx);
                    cx.notify()
                })
            });
        }
        self.drop_orphan_export(cx);
        self.sync_panes(cx);
        self.sync_outline(cx);
        self.refresh_selected(cx);
        crate::stats_watch::follow(self, cx);
        let path = active.and_then(|p| p.read(cx).path().map(Path::to_path_buf));
        self.lossy.retain(|k, _| self.panels.iter().any(|p| p.read(cx).path() == Some(k.as_path())));
        self.indexed_version.retain(|k, _| self.panels.iter().any(|p| p.read(cx).path() == Some(k.as_path())));
        self.lossy_bar = path.as_ref().and_then(|p| self.lossy.get(p).cloned());
        match (&self.lossy_bar, &path) {
            (Some(_), Some(p)) => {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.file_note = Some(format!("Not UTF-8: {name}"));
            }
            _ => {
                if self.file_note.as_deref().is_some_and(|n| n.starts_with("Not UTF-8")) {
                    self.file_note = None;
                }
            }
        }
        cx.notify();
    }

    /// A tab took focus (told by the panel, deferred).
    pub fn panel_focused(&mut self, id: EntityId, cx: &mut Context<Self>) {
        self.note_focus(id);
        if self.focused != Some(id) {
            self.focused = Some(id);
            self.sync_active(cx);
        }
    }

    fn note_focus(&mut self, id: EntityId) {
        self.focus_order.retain(|f| *f != id);
        self.focus_order.push(id);
    }

    /// Records the fold state of `panels` and saves the memory (called when a tab or the window closes).
    pub(crate) fn remember(&mut self, panels: &[Entity<TabPanel>], cx: &App) {
        self.save_reader_places(panels, cx);
        let Some(d) = &self.data else { return };
        for p in panels {
            let p = p.read(cx);
            let (Some(ed), Some(path)) = (p.editor(), p.path()) else { continue };
            let ed = ed.read(cx);
            let rel = path.strip_prefix(&self.root).unwrap_or(path);
            view_memory::record(&mut self.memory, &self.root, rel, &ed.document(cx).text, ed.view());
        }
        let _ = view_memory::save(d, &self.memory);
    }

    /// Ctrl-W: closes the active tab; focus goes to its neighbour in the group, else to any tab left.
    pub fn close_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cur) = self.focused_panel(cx) else { return };
        self.close_checked(cur, window, cx);
    }

    /// The tab's x button: closes the panel `id` the way Ctrl-W does.
    pub(crate) fn close_panel_by_id(&mut self, id: PanelId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.live(cx).into_iter().find(|p| PanelId::from(p.entity_id()) == id) {
            self.close_checked(p, window, cx);
        }
    }

    /// Closes `cur` now, with no question asked.
    pub(crate) fn close_panel(&mut self, cur: Entity<TabPanel>, window: &mut Window, cx: &mut Context<Self>) {
        let id = PanelId::from(cur.entity_id());
        let node = self.group_of(&cur, cx);
        let (_, mine, _) = self.group_shape(node, cx);
        let at = mine.iter().position(|m| *m == id);
        let neighbour = at.and_then(|i| mine.get(i + 1).or_else(|| i.checked_sub(1).and_then(|j| mine.get(j))).copied());
        self.remember(std::slice::from_ref(&cur), cx);
        // The model drops the tab now; only a painted ghost of it is left behind.
        if let (Some(node), Some(pos), false) = (node, at, self.zen) {
            let (label, style) = (cur.read(cx).label(cx), self.tab_style_of_panel(id, cx));
            self.tab_motion.closed(id, node.as_u64(), pos, label.into(), style, cx);
        }
        self.link_dismiss(cx);
        self.dock.update(cx, |d, cx| d.remove_panel(cur, window, cx));
        self.drop_panels(cx);
        self.focused = None;
        let next = neighbour
            .and_then(|n| self.panels.iter().find(|p| PanelId::from(p.entity_id()) == n).cloned())
            .or_else(|| self.panels.first().cloned());
        match next {
            Some(p) => self.reveal(&p, window, cx),
            None => {
                window.focus(&self.focus, cx);
                self.sync_active(cx);
            }
        }
    }

    /// Ctrl-Tab and Ctrl-Shift-Tab: the next or previous tab of the focused group, wrapping.
    fn step_tab(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cur) = self.focused_panel(cx) else { return };
        let (_, mine, _) = self.group_shape(self.group_of(&cur, cx), cx);
        let me = PanelId::from(cur.entity_id());
        let Some(at) = mine.iter().position(|m| *m == me) else { return };
        let n = mine.len();
        let to = mine[if forward { (at + 1) % n } else { (at + n - 1) % n }];
        if let Some(p) = self.panels.iter().find(|p| PanelId::from(p.entity_id()) == to).cloned() {
            self.reveal(&p, window, cx);
        }
    }

    pub fn next_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.step_tab(true, window, cx);
    }

    pub fn prev_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.step_tab(false, window, cx);
    }
}
