//! Sidebar tree rows, library/cards view, filters, fold animations, row clicks, and column resize.
use super::{JumpTo, ResizeHandle, Workspace};
use crate::filter::Filter;
use crate::fold_anim;
use crate::library::{self, LibRow, Place as LibPlace};
use crate::settings::{self, SidebarView};
use crate::sidebar::{self, ROW_H};
use crate::sidebar_rows::{self, Counts, Open, Row, RowKind};
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use std::collections::BTreeSet;
use std::path::PathBuf;

impl Workspace {
    /// Rebuilds the rows (pure; only when the index or the folds change) and splices the list.
    pub(crate) fn rebuild_rows(&mut self, cx: &mut Context<Self>) {
        self.agenda_refresh(cx);
        let Some(index) = &self.index else { return };
        let now = self.anim.now_ms(cx);
        let mut open = self.open.clone();
        open.extend(self.anim.closing(now).cloned());
        let new = sidebar_rows::rows_styled(index, &open, &self.filter(cx), self.settings.sidebar_counts, &self.folder_styles, &self.root);
        if !self.list_loaded {
            self.list.reset(new.len());
            self.list_loaded = true;
        } else {
            let (range, count) = sidebar_rows::diff(&self.rows, &new);
            if !range.is_empty() || count > 0 {
                self.list.splice(range, count);
            }
        }
        self.slide_moved_rows(&new, now, cx);
        self.rows = new;
        self.rows_gen += 1;
        self.refresh_library(cx);
        self.refresh_selected(cx);
    }

    /// The library's rows and the selected place's files, from the index (cards view only). A selected folder
    /// that no longer holds a file gives way to "All".
    fn refresh_library(&mut self, cx: &App) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.refresh_library_at(now, cx);
    }

    fn refresh_library_at(&mut self, now: u64, cx: &App) {
        let needle = self.filter(cx).text.to_lowercase();
        let (Some(index), SidebarView::Cards) = (&self.index, self.settings.sidebar_view) else { return };
        if let LibPlace::Folder(dir) = &self.library_place {
            if !index.files.keys().any(|f| f.starts_with(dir)) {
                self.library_place = LibPlace::All;
            }
        }
        self.library = library::library_rows(index.files.values(), &self.open, &self.folder_styles, &self.root);
        let files = library::place_files(index.files.values(), &self.library_place, now);
        self.place_files = files.into_iter().filter(|f| library::card_matches(f, &needle)).map(|f| f.rel_path.clone()).collect();
    }

    /// The clock moved on (`now`, Unix seconds): recomputes the selected place and notifies only when its files
    /// changed, so "Last 7 days" drops a file as it ages with no other event. Returns whether it changed.
    pub fn tick_library(&mut self, now: u64, cx: &mut Context<Self>) -> bool {
        if self.index.is_none() || self.settings.sidebar_view != SidebarView::Cards {
            return false;
        }
        let before = self.place_files.clone();
        self.refresh_library_at(now, cx);
        let changed = self.place_files != before;
        if changed {
            cx.notify();
        }
        changed
    }

    pub fn sidebar_view(&self) -> SidebarView {
        self.settings.sidebar_view
    }

    pub fn library_rows(&self) -> &[LibRow] {
        &self.library
    }

    pub fn library_place(&self) -> &LibPlace {
        &self.library_place
    }

    /// The selected place's files that pass the filter box (relative to the root), newest first.
    pub fn place_files(&self) -> &[PathBuf] {
        &self.place_files
    }

    /// The card at `ix` of the cards column.
    pub fn card(&self, ix: usize) -> Option<library::Card> {
        self.index.as_ref()?.files.get(self.place_files.get(ix)?).map(library::card)
    }

    /// The card of the focused pane's file.
    pub fn selected_card(&self, cx: &App) -> Option<usize> {
        let active = self.active_rel(cx)?;
        self.place_files.iter().position(|f| *f == active)
    }

    /// A click on library row `ix`: its place is selected.
    pub fn select_place(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(place) = self.library.get(ix).map(|r| r.place.clone()) else { return };
        self.library_place = place;
        self.refresh_library(cx);
        cx.notify();
    }

    /// The chevron of library row `ix`: opens or closes the folder in the tree's own open keys, with no motion.
    pub fn toggle_library_folder(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(LibPlace::Folder(dir)) = self.library.get(ix).map(|r| r.place.clone()) else { return };
        sidebar_rows::toggle(&mut self.open, &sidebar_rows::dir_key(&dir));
        self.rebuild_rows(cx);
        cx.notify();
    }

    /// `app::toggle_sidebar_view`: the tree, or the library and files columns. Saved.
    pub fn toggle_sidebar_view(&mut self, cx: &mut Context<Self>) {
        self.cancel_resize(cx);
        self.sidebar_drag_cancel(cx);
        self.drop_sidebar_slide();
        self.anim.tweens.clear();
        self.anim.slides.clear();
        self.settings.sidebar_view = match self.settings.sidebar_view {
            SidebarView::Tree => SidebarView::Cards,
            SidebarView::Cards => SidebarView::Tree,
        };
        self.rebuild_rows(cx);
        // Rows closed by the dropped tweens need their heights measured again.
        self.list.remeasure_items(0..self.rows.len());
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        cx.notify();
    }

    /// A heading moved: its rows slide when the sidebar next shows the change (full motion only).
    pub(super) fn sidebar_moved(&mut self, ev: &en_editor::MotionEvent, cx: &mut Context<Self>) {
        let en_editor::MotionEvent::HeadingMoved { file, .. } = ev else { return };
        if crate::motion::Motion::level(cx) != crate::motion::Level::Full {
            return;
        }
        if let Ok(rel) = file.strip_prefix(&self.root) {
            self.moved_rows = Some((rel.to_path_buf(), cx.background_executor().now()));
        }
    }

    fn slide_moved_rows(&mut self, new: &[Row], now: u64, cx: &mut Context<Self>) {
        let Some((rel, at)) = &self.moved_rows else { return };
        if cx.background_executor().now().saturating_duration_since(*at).as_millis() as u64 > crate::motion::tokens::MOVE_WAIT {
            self.moved_rows = None;
            return;
        }
        let keys = sidebar::moved_span(&self.rows, new, rel);
        if keys.is_empty() {
            return;
        }
        self.moved_rows = None;
        self.anim.slides.clear();
        if !fold_anim::snaps(keys.len()) {
            let tween = fold_anim::Tween::new(true, now);
            self.anim.slides.extend(keys.into_iter().map(|k| (k, tween)));
            self.notify_after_tween(cx);
        }
    }

    /// Frames drive the motion; this timer guarantees it is ended even if none come.
    fn notify_after_tween(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(fold_anim::DURATION_MS + 20)).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// The row for the active tab's caret: its heading, else the nearest visible ancestor row.
    pub(super) fn refresh_selected(&mut self, cx: &mut Context<Self>) {
        // This runs on every caret move. The answer depends only on the file, the heading holding the caret and
        // the rows, so while those are the same the scan over the rows and the file's headings is skipped.
        let key = (|| {
            let ed = self.editor.as_ref()?.read(cx);
            let rel = ed.path(cx)?.strip_prefix(&self.root).ok()?;
            Some((rel, sidebar_rows::heading_offset_at(self.index.as_ref()?, rel, ed.point()), self.rows_gen))
        })();
        if let (Some((rel, head, rows_gen)), Some((r, h, g))) = (&key, &self.selected_for) {
            if (*rel, head, rows_gen) == (r.as_path(), h, g) {
                return;
            }
        }
        let key = key.map(|(rel, head, rows_gen)| (rel.to_path_buf(), head, rows_gen));
        let sel = (|| {
            let ed = self.editor.as_ref()?.read(cx);
            let rel = ed.path(cx)?.strip_prefix(&self.root).ok()?;
            sidebar_rows::selected(&self.rows, self.index.as_ref()?, rel, ed.point())
        })();
        self.selected_for = key;
        if sel != self.selected {
            self.selected = sel;
            cx.notify();
        }
    }

    /// The tree sidebar's width in px.
    pub fn sidebar_w(&self) -> f32 {
        self.settings.sidebar_w
    }

    pub fn library_w(&self) -> f32 {
        self.settings.library_w
    }

    pub fn cards_w(&self) -> f32 {
        self.settings.cards_w
    }

    /// The whole sidebar's width in the current view.
    pub(crate) fn side_width(&self) -> f32 {
        match self.settings.sidebar_view {
            SidebarView::Tree => self.settings.sidebar_w,
            SidebarView::Cards => self.settings.library_w + self.settings.cards_w,
        }
    }

    fn column_w(&mut self, which: ResizeHandle) -> &mut f32 {
        match which {
            ResizeHandle::Sidebar => &mut self.settings.sidebar_w,
            ResizeHandle::Library => &mut self.settings.library_w,
            ResizeHandle::Cards => &mut self.settings.cards_w,
        }
    }

    /// Mouse-down on a handle: a double-click resets that width, a single press starts a drag.
    pub(crate) fn resize_down(&mut self, which: ResizeHandle, x: f32, clicks: usize, cx: &mut Context<Self>) {
        if clicks >= 2 {
            self.resizing = None;
            *self.column_w(which) = match which {
                ResizeHandle::Sidebar => settings::DEFAULT_SIDEBAR_W,
                ResizeHandle::Library => settings::DEFAULT_LIBRARY_W,
                ResizeHandle::Cards => settings::DEFAULT_CARDS_W,
            };
            self.save_resize(cx);
        } else {
            let w = *self.column_w(which);
            self.resizing = Some((which, w, x));
        }
    }

    /// Mouse move during a drag: the width follows live, clamped, nothing saved.
    pub(super) fn resize_move(&mut self, x: f32, cx: &mut Context<Self>) {
        let Some((which, w0, x0)) = self.resizing else { return };
        let w = w0 + (x - x0);
        *self.column_w(which) = match which {
            ResizeHandle::Sidebar => settings::clamp_sidebar_w(w),
            ResizeHandle::Library => settings::clamp_library_w(w),
            ResizeHandle::Cards => settings::clamp_cards_w(w),
        };
        cx.notify();
    }

    /// Mouse-up: ends the drag and saves the settings once.
    pub(super) fn resize_up(&mut self, cx: &mut Context<Self>) {
        if self.resizing.take().is_some() {
            self.save_resize(cx);
        }
    }

    /// Escape during a drag: back to the width it began with, no save. True if one was in flight.
    pub fn cancel_resize(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((which, w0, _)) = self.resizing.take() else { return false };
        *self.column_w(which) = w0;
        cx.notify();
        true
    }

    fn save_resize(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
            self.resize_saves += 1;
        }
        cx.notify();
    }

    /// How many times a sidebar resize saved the settings.
    pub fn resize_saves(&self) -> usize {
        self.resize_saves
    }

    /// The open sidebar rows' keys.
    pub fn sidebar_open(&self) -> &Open {
        &self.open
    }

    /// Tooltip of the title-bar sidebar button: the action and the current preset's key from the registry.
    pub fn sidebar_toggle_tip(&self) -> String {
        let what = if self.settings.sidebar_visible { "Hide sidebar" } else { "Show sidebar" };
        match en_ext::key_label(self.settings.preset, "app::toggle_sidebar") {
            Some(k) => format!("{what} ({k})"),
            None => what.to_string(),
        }
    }

    pub fn sidebar_visible(&self) -> bool {
        self.settings.sidebar_visible
    }

    /// `app::toggle_sidebar`: shows or hides the sidebar and saves the setting.
    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let was = self.sidebar_width_now(cx);
        self.settings.sidebar_visible = !self.settings.sidebar_visible;
        self.slide_sidebar(was, cx);
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        cx.notify();
    }

    pub fn sidebar_rows(&self) -> &[Row] {
        &self.rows
    }

    /// The sidebar's rows as its scrollbar sees them.
    pub(crate) fn sidebar_scroll(&self) -> en_editor::scroll::RowScroll {
        en_editor::scroll::RowScroll::new(&self.list, px(sidebar::ROW_H))
    }

    pub fn sidebar_list(&self) -> &ListState {
        &self.list
    }

    /// Index of the selected sidebar row (the one holding the active tab's caret).
    pub fn selected_row(&self) -> Option<usize> {
        self.selected
    }

    /// Flips row `ix` open or closed (the chevron).
    pub fn toggle_row(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(key) = self.rows.get(ix).map(|r| r.key.clone()) else { return };
        let mut open = self.open.clone();
        sidebar_rows::toggle(&mut open, &key);
        self.fold_to(open, cx);
    }

    pub fn filter_input(&self) -> &Entity<InputState> {
        &self.filter_input
    }

    pub fn chips(&self) -> &[crate::filter::Chip] {
        &self.chip_list
    }

    pub fn filter_chips_on(&self) -> &BTreeSet<String> {
        &self.chips_on
    }

    pub fn toggle_chip(&mut self, keyword: &str, cx: &mut Context<Self>) {
        if !self.chips_on.remove(keyword) {
            self.chips_on.insert(keyword.to_string());
        }
        self.rebuild_rows(cx);
        cx.notify();
    }

    /// The sidebar filter: the box's text and the chips that are on. Not saved.
    pub fn filter(&self, cx: &App) -> Filter {
        Filter { text: self.filter_input.read(cx).value().to_string(), chips: self.chips_on.clone() }
    }

    /// Escape in the filter box: clears the text and the chips. The box's own `escape` binding (`clean_on_escape`)
    /// is shadowed by `app::clear_filter`, bound later in the same context, so this does both.
    pub fn clear_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.chips_on.clear();
        self.filter_input.update(cx, |i, cx| i.set_value("", window, cx));
        self.rebuild_rows(cx);
        cx.notify();
    }

    pub fn expand_all(&mut self, cx: &mut Context<Self>) {
        let Some(index) = &self.index else { return };
        let open = sidebar_rows::expand_all(index);
        self.fold_to(open, cx);
    }

    pub fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.fold_to(sidebar_rows::collapse_all(), cx);
    }

    /// Fold state changes at once here (it is what is saved); the motion that follows is only drawing.
    fn fold_to(&mut self, open: Open, cx: &mut Context<Self>) {
        let Some(index) = &self.index else { return };
        let before = sidebar_rows::rows_styled(index, &self.open, &self.filter(cx), self.settings.sidebar_counts, &self.folder_styles, &self.root);
        let after = sidebar_rows::rows_styled(index, &open, &self.filter(cx), self.settings.sidebar_counts, &self.folder_styles, &self.root);
        let flips: Vec<(String, bool)> = after
            .iter()
            .filter(|a| a.has_children)
            .filter_map(|a| before.iter().find(|b| b.key == a.key).filter(|b| b.open != a.open).map(|_| (a.key.clone(), a.open)))
            .collect();
        let keys = |v: &[Row]| v.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
        // A height tween is movement: off and reduced snap, as a change too big to animate does.
        // The tree is not drawn in the cards view: nothing there to move.
        let changed = match crate::motion::Motion::level(cx) {
            crate::motion::Level::Full if self.settings.sidebar_view == SidebarView::Tree => fold_anim::changed_rows(&keys(&before), &keys(&after)),
            _ => usize::MAX,
        };
        let now = self.anim.now_ms(cx);
        fold_anim::apply(&mut self.anim.tweens, now, &flips, changed);
        self.open = open;
        self.rebuild_rows(cx);
        if fold_anim::running(&self.anim.tweens, now) {
            self.notify_after_tween(cx); // so the closing rows are dropped
        }
        cx.notify();
    }

    /// Heights of the rows at this moment (24 at rest; less while a fold moves them).
    pub fn sidebar_row_heights(&self, cx: &App) -> Vec<f32> {
        let f = self.anim.factors_of(&self.rows, self.anim.now_ms(cx));
        (0..self.rows.len()).map(|i| fold_anim::row_px(ROW_H, f.get(i).copied().unwrap_or(1.))).collect()
    }

    /// Once per frame, before the list is built: ends finished folds (the rows of a closed fold go, by
    /// splice), reads the factors off the clock, and remeasures the rows whose height moved.
    pub(super) fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.anim.tweens.is_empty() && self.anim.slides.is_empty() && self.anim.touched.is_empty() {
            return;
        }
        let now = self.anim.now_ms(cx);
        let running = fold_anim::running(&self.anim.tweens, now) || fold_anim::running(&self.anim.slides, now);
        if !running && !(self.anim.tweens.is_empty() && self.anim.slides.is_empty()) {
            self.anim.tweens.clear();
            self.anim.slides.clear();
            self.rebuild_rows(cx);
        }
        self.anim.factors = self.anim.factors_of(&self.rows, now);
        let moving = |i: usize, r: &Row| self.anim.factor(i) < 1. || self.anim.touched.contains(&r.key);
        let ixs: Vec<usize> = self.rows.iter().enumerate().filter(|(i, r)| moving(*i, r)).map(|(i, _)| i).collect();
        for r in sidebar::runs(ixs) {
            self.list.remeasure_items(r);
        }
        if running {
            let moved: Vec<String> =
                self.rows.iter().enumerate().filter(|(i, _)| self.anim.factor(*i) < 1.).map(|(_, r)| r.key.clone()).collect();
            self.anim.touched.extend(moved);
            window.request_animation_frame();
        } else {
            self.anim.touched.clear();
        }
    }

    /// The sidebar header's counts button: off, headings, words; saved.
    pub fn cycle_counts(&mut self, cx: &mut Context<Self>) {
        self.settings.sidebar_counts = match self.settings.sidebar_counts {
            Counts::Off => Counts::Headings,
            Counts::Headings => Counts::Words,
            Counts::Words => Counts::Off,
        };
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        self.rebuild_rows(cx);
        cx.notify();
    }

    pub fn counts(&self) -> Counts {
        self.settings.sidebar_counts
    }

    /// A click on sidebar row `ix`: a folder toggles, a file opens, a heading opens its file and jumps there.
    pub fn click_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.rows.get(ix).map(|r| r.kind.clone()) {
            Some(RowKind::Folder { .. }) => self.toggle_row(ix, cx),
            Some(RowKind::File { rel }) => self.open_file(&rel, window, cx),
            Some(RowKind::Heading { rel, offset, .. }) => {
                let full = self.root.join(&rel);
                self.visit(&full, Some(offset));
                self.no_visit_if_new(&full, cx);
                let live = self.live_heading_offset(&full, offset, cx);
                self.open_file(&full, window, cx);
                self.jump = Some((full.clone(), JumpTo::Heading(live), false));
                self.take_jump(&full, window, cx);
            }
            None => {}
        }
    }

    /// The narrow icon of sidebar row `ix`: a heading narrows its file to that subtree, a file widens.
    pub fn narrow_row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.rows.get(ix).map(|r| r.kind.clone()) {
            Some(RowKind::File { rel }) => {
                let full = self.root.join(&rel);
                self.open_file(&full, window, cx);
                if let Some(panel) = self.find_tab(&full, cx) {
                    if let Some(ed) = panel.read(cx).editor().cloned() {
                        ed.update(cx, |e, cx| e.widen_view(cx));
                    }
                    cx.notify();
                }
            }
            Some(RowKind::Heading { rel, offset, .. }) => {
                let full = self.root.join(&rel);
                self.visit(&full, Some(offset));
                self.no_visit_if_new(&full, cx);
                let live = self.live_heading_offset(&full, offset, cx);
                self.open_file(&full, window, cx);
                self.jump = Some((full.clone(), JumpTo::Heading(live), true));
                self.take_jump(&full, window, cx);
            }
            _ => {}
        }
    }

}
