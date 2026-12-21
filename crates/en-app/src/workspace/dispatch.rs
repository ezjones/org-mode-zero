//! Command dispatch, keystroke interception, minibuffer stack, find bar, TODO select, menus, and reveal.
use super::{RowMenu, Workspace};
use crate::theme;
use en_editor::OrgEditor;
use en_ext::Preset;
use gpui_kit::*;
use std::path::{Path, PathBuf};

impl Workspace {
    /// Runs a registry command through GPUI's action dispatch, so a menu, M-x and a key do the same thing. Ignores
    /// `enabled`: every handler guards itself.
    pub fn run_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let action = cx.build_action(id, None).map_err(|e| e.to_string())?;
        if id.starts_with("editor::") {
            let ed = self.editor.as_ref().ok_or_else(|| "no editor".to_string())?;
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        } else if !self.focus.contains_focused(window, cx) {
            self.focus.focus(window, cx);
        }
        window.dispatch_action(action, cx);
        Ok(())
    }

    /// Opens the minibuffer on `req`: remembers what had focus, builds the view and focuses its Input.
    pub fn completing_read(&mut self, req: crate::completing::Request, window: &mut Window, cx: &mut Context<Self>) {
        let prior = window.focused(cx);
        let depth = self.minibuffers.len() + 1;
        let history = self.histories.get(req.history).cloned().unwrap_or_default();
        let (rows, reverse) = (self.settings.minibuffer_rows, self.settings.minibuffer_reverse);
        let ws = cx.weak_entity();
        self.mb_serial += 1;
        let serial = self.mb_serial;
        self.closing_mb = None;
        let mb = cx.new(|cx| crate::minibuffer::Minibuffer::new(ws, req, history, rows, reverse, depth, serial, window, cx));
        self.minibuffers.push((mb, prior));
        self.echo = None;
        cx.notify();
    }

    /// Closes the minibuffer. `Some(a)`: records the choice, refocuses and runs the request's accept hook;
    /// `None`: runs the restore hook and refocuses, nothing else.
    pub(crate) fn finish_minibuffer(
        &mut self,
        key: &'static str,
        accept: crate::completing::Hook<crate::completing::Accepted>,
        restore: Option<crate::completing::Hook<()>>,
        accepted: Option<crate::completing::Accepted>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((mb, prior)) = self.minibuffers.pop() else {
            return;
        };
        self.keep_closing(mb, cx);
        if let Some(a) = &accepted {
            let text = match a {
                crate::completing::Accepted::Candidate(c) => c.text.clone(),
                crate::completing::Accepted::Input(s) => s.clone(),
            };
            if !text.is_empty() {
                self.record_choice(key, &text, cx);
            }
        }
        if let Some(outer) = self.minibuffer().cloned() {
            outer.update(cx, |m, cx| m.focus_input(window, cx));
        } else {
            match prior {
                Some(h) => h.focus(window, cx),
                None => self.focus_workspace(window, cx),
            }
        }
        cx.notify();
        match accepted {
            Some(a) => accept(a, self, window, cx),
            None => {
                if let Some(r) = restore {
                    r((), self, window, cx);
                }
            }
        }
    }

    /// Cancels every open minibuffer (runs each one's `restore` hook) and restores focus.
    pub(crate) fn abort_minibuffers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.minibuffers.is_empty() {
            return;
        }
        let mut last_prior = None;
        while let Some((mb, prior)) = self.minibuffers.pop() {
            let restore = mb.update(cx, |m, cx| m.take_abort(cx));
            last_prior = prior;
            if let Some(r) = restore {
                r((), self, window, cx);
            }
        }
        self.closing_mb = None;
        match last_prior {
            Some(h) => h.focus(window, cx),
            None => match self.editor.as_ref().map(|e| e.read(cx).focus_handle().clone()) {
                Some(h) => h.focus(window, cx),
                None => self.focus_workspace(window, cx),
            },
        }
        cx.notify();
    }

    /// Cancels the innermost minibuffer when its history key matches `key`, so re-invoking the same
    /// picker replaces it instead of stacking a duplicate.
    pub(crate) fn abort_minibuffer_if(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.minibuffer().is_some_and(|m| m.read(cx).history_key() == key) {
            if let Some((mb, prior)) = self.minibuffers.pop() {
                let restore = mb.update(cx, |m, cx| m.take_abort(cx));
                self.closing_mb = None;
                if let Some(outer) = self.minibuffer().cloned() {
                    outer.update(cx, |m, cx| m.focus_input(window, cx));
                } else {
                    match prior {
                        Some(h) => h.focus(window, cx),
                        None => self.focus_workspace(window, cx),
                    }
                }
                if let Some(r) = restore {
                    r((), self, window, cx);
                }
                cx.notify();
            }
        }
    }

    /// The minibuffer kept painting for `FAST` after it closed (its fade-out and the chosen row's flash).
    pub fn closing_minibuffer(&self) -> Option<&Entity<crate::minibuffer::Minibuffer>> {
        self.closing_mb.as_ref()
    }

    /// Keeps a just-closed minibuffer on screen for `FAST` (`REDUCED_FADE` when reduced); with motion
    /// off it is gone at once. The action has already run: this is drawing only.
    fn keep_closing(&mut self, mb: Entity<crate::minibuffer::Minibuffer>, cx: &mut Context<Self>) {
        use crate::motion::{tokens, Level, Motion};
        let ms = match Motion::level(cx) {
            Level::Off => return,
            Level::Reduced => tokens::REDUCED_FADE,
            Level::Full => tokens::FAST,
        };
        self.closing_gen += 1;
        let gen_ = self.closing_gen;
        self.closing_mb = Some(mb);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(ms)).await;
            this.update(cx, |w, cx| {
                if w.closing_gen == gen_ && w.closing_mb.take().is_some() {
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The innermost minibuffer.
    pub fn minibuffer(&self) -> Option<&Entity<crate::minibuffer::Minibuffer>> {
        self.minibuffers.last().map(|(m, _)| m)
    }

    /// How many minibuffers are open (recursive ones stack).
    /// The open find bar of the active editor.
    pub fn find_bar(&self) -> Option<&Entity<crate::find_bar::FindBar>> {
        self.find.as_ref()
    }

    /// The open TODO fast-selection popup.
    pub fn todo_select(&self) -> Option<&Entity<crate::todo_select::TodoSelect>> {
        self.todo_select.as_ref()
    }

    /// Opens the fast-selection popup for heading `heading` of `editor`.
    pub(crate) fn open_todo_select(&mut self, editor: Entity<OrgEditor>, heading: usize, window: &mut Window, cx: &mut Context<Self>) {
        let doc = editor.read(cx).document(cx).clone();
        let ws = cx.weak_entity();
        let sel = cx.new(|cx| crate::todo_select::TodoSelect::new(ws, editor, heading, &doc.settings, cx));
        let h = sel.read(cx).focus_handle().clone();
        h.focus(window, cx);
        self.todo_select = Some(sel);
        cx.notify();
    }

    /// Closes the popup and gives the focus back to its editor `ed`; false when it was not open.
    pub(crate) fn close_todo_select(&mut self, ed: &Entity<OrgEditor>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.todo_select.take().is_none() {
            return false;
        }
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
        cx.notify();
        true
    }

    /// The last query a find bar closed with (`C-s C-s` repeats it).
    pub fn last_find(&self) -> &str {
        &self.last_find
    }

    /// Opens the find bar on the active editor (a second call while open steps to the next match). Outside the
    /// Emacs preset a one-line selection seeds the query.
    pub fn open_find(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = self.find.clone() {
            bar.update(cx, |b, cx| b.step_from_outside(forward, window, cx));
            return;
        }
        let Some(ed) = self.editor.clone() else { return };
        let seed = (self.settings.preset != Preset::Emacs)
            .then(|| {
                let e = ed.read(cx);
                e.selection().and_then(|r| crate::find_bar::seed(e.text(cx).get(r).unwrap_or("")))
            })
            .flatten();
        ed.update(cx, |e, cx| e.find_begin(forward, cx));
        let ws = cx.weak_entity();
        self.find = Some(cx.new(|cx| crate::find_bar::FindBar::new(ws, ed, forward, seed, window, cx)));
        cx.notify();
    }

    /// Closes the find bar: accepts the match (keeps the point, sets the mark) or cancels (restores point and folds),
    /// remembers the query, and gives focus back to the editor.
    pub fn close_find(&mut self, ed: &Entity<OrgEditor>, query: &str, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_none() {
            return;
        }
        ed.update(cx, |e, cx| e.find_end(accept, cx));
        if !query.is_empty() {
            self.last_find = query.to_string();
        }
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
        cx.notify();
    }

    /// The keystroke interceptor (runs before key matching): clears the echo area, and in the Emacs preset turns
    /// `Escape` + key into Meta + key.
    pub(super) fn on_keystroke(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.echo.take().is_some() {
            cx.notify();
        }
        let k = &event.keystroke;
        let m = &k.modifiers;
        if !matches!(k.key.as_str(), "alt" | "control" | "shift" | "platform" | "function") {
            self.alt_tap.key();
        }
        let bare = !m.control && !m.alt && !m.platform && !m.shift && !m.function;
        if self.menu.is_some() && k.key == "escape" && bare {
            self.open_menu(None, window, cx);
            self.meta_armed = false;
            cx.stop_propagation();
            return;
        }
        if self.describe.is_some() && crate::mb_commands::describe_stroke(self, event, cx) {
            self.meta_armed = false;
            return;
        }
        let armed = std::mem::take(&mut self.meta_armed);
        if self.settings.preset != Preset::Emacs {
            return;
        }
        let letter = k.key.chars().count() == 1 && k.key.chars().all(char::is_alphabetic);
        if armed && !m.control && !m.alt && !m.platform && !(m.shift && letter) {
            if let Some(id) = en_ext::meta_command(Preset::Emacs, &k.key) {
                let _ = self.run_command(id, window, cx);
                cx.stop_propagation();
                return;
            }
        }
        let plain = !m.control && !m.alt && !m.platform && !m.shift && !m.function;
        if k.key == "escape" && plain && !event.context_stack.iter().any(|c| c.contains("Input")) {
            self.meta_armed = true;
        }
    }

    /// The rows of menu `m` for the active preset and the current state.
    /// Whether a command with enabled rule `w` is available now.
    pub(crate) fn command_enabled(&self, w: en_ext::When) -> bool {
        use en_ext::When;
        match w {
            When::Always => true,
            When::HasTab => !self.panels.is_empty(),
            When::CanGoBack => self.can_go_back(),
            When::CanGoForward => self.can_go_forward(),
            When::CaptureOpen => false,
            When::Never => false,
        }
    }

    pub fn menu_rows(&self, m: en_ext::Menu, cx: &App) -> Vec<crate::menu_bar::MenuRow> {
        use en_ext::Check;
        let preset = self.settings.preset;
        en_ext::menu_items(m)
            .into_iter()
            .filter_map(|c| {
                let place = c.menu.as_ref()?;
                let enabled = self.command_enabled(c.enabled);
                let checked = match place.check {
                    Check::None => false,
                    Check::Sidebar => self.settings.sidebar_visible,
                    Check::Properties => self.settings.panel_open,
                    Check::Stats => self.settings.stats_panel,
                    Check::Markup => self.settings.show_markup,
                    Check::Zen => self.zen,
                };
                let _ = cx;
                Some(crate::menu_bar::MenuRow {
                    label: place.label.to_string(),
                    key: en_ext::key_label(preset, c.id),
                    enabled,
                    checked,
                    separator_before: place.separator_before,
                    command: c.id,
                })
            })
            .collect()
    }

    /// Opens menu `m`, or closes the open one with `None`. The popup is built by the next render.
    pub fn open_menu(&mut self, m: Option<en_ext::Menu>, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu == m {
            return;
        }
        self.menu = m;
        if let Some((popup, _)) = self.menu_popup.take() {
            // Dismissed by Escape or a click elsewhere: focus goes back to an open minibuffer,
            // else the editor, else the workspace.
            if popup.focus_handle(cx).contains_focused(window, cx) {
                if let Some(mb) = self.minibuffer().cloned() {
                    mb.update(cx, |m, cx| m.focus_input(window, cx));
                } else {
                    match self.editor.as_ref().map(|e| e.read(cx).focus_handle().clone()) {
                        Some(h) => h.focus(window, cx),
                        None => self.focus.focus(window, cx),
                    }
                }
            }
        }
        cx.notify();
    }

    /// Builds the popup of the open menu if there is none yet.
    pub(super) fn ensure_menu_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.menu else { return };
        if self.menu_popup.is_some() {
            return;
        }
        let rows = self.menu_rows(m, cx);
        let context = match self.editor.as_ref() {
            Some(e) => e.read(cx).focus_handle().clone(),
            None => self.focus.clone(),
        };
        let popup = crate::menu_bar::build_popup(
            m,
            rows,
            self.settings.theme.clone(),
            self.palette.get(),
            cx.weak_entity(),
            context,
            window,
            cx,
        );
        popup.focus_handle(cx).focus(window, cx);
        let sub = cx.subscribe_in(&popup, window, |w, _, _: &DismissEvent, window, cx| w.open_menu(None, window, cx));
        self.menu_popup = Some((popup, sub));
    }

    /// Right click on sidebar row `ix`: a context menu at `pos` listing the platform's reveal item and the
    /// row's Embark actions (folders: reveal and copy path).
    pub fn open_row_menu(&mut self, ix: usize, pos: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        use crate::embark::{self, ActionId};
        use crate::sidebar_rows::RowKind;
        let row_kind = self.rows.get(ix).map(|r| r.kind.clone());
        let (full, folder) = match row_kind.clone() {
            Some(RowKind::Folder { rel, .. }) => (self.root.join(rel), true),
            Some(RowKind::File { rel } | RowKind::Heading { rel, .. }) => (self.root.join(rel), false),
            None => return,
        };
        let payload = crate::completing::Payload::Path(full.clone());
        let mut acts = embark::actions(&payload);
        let heading_payload = match &row_kind {
            Some(RowKind::Heading { rel, offset, .. }) => {
                let id = self.index.as_ref().and_then(|ix| ix.files.get(rel)).and_then(|f| f.headings.iter().find(|h| h.offset == *offset)).and_then(|h| h.id.clone());
                Some(crate::completing::Payload::Heading { path: full.clone(), offset: *offset, id })
            }
            _ => None,
        };
        self.style_pos = pos;
        if heading_payload.is_some() {
            acts.retain(|a| a.id != ActionId::IconAndColour);
        }
        if folder {
            acts.retain(|a| matches!(a.id, ActionId::RevealInFileManager | ActionId::CopyPath | ActionId::IconAndColour));
            acts.sort_by_key(|a| a.id != ActionId::RevealInFileManager);
        } else {
            acts.sort_by_key(|a| a.id != ActionId::RevealInFileManager);
        }
        let cand = crate::completing::Candidate { text: full.to_string_lossy().into_owned(), annotation: None, payload };
        let mut items: Vec<(embark::Action, crate::completing::Candidate)> = acts.into_iter().map(|a| (a, cand.clone())).collect();
        if let Some(hp) = heading_payload {
            let hc = crate::completing::Candidate { text: cand.text.clone(), annotation: None, payload: hp };
            if let Some(a) = embark::actions(&hc.payload).into_iter().find(|a| a.id == ActionId::IconAndColour) {
                items.push((a, hc));
            }
        }
        let labels: Vec<String> = items.iter().map(|(a, _)| a.label.to_string()).collect();
        let swatch_target = match &row_kind {
            Some(k) if !row_has_swatches(k) => None,
            Some(RowKind::Folder { rel, .. }) => Some(crate::file_style::StyleTarget::Folder(rel.clone())),
            Some(RowKind::File { .. }) => Some(crate::file_style::StyleTarget::File(full.clone())),
            Some(RowKind::Heading { rel, offset, .. }) => self.indexed_heading_ref(rel, *offset, cx).map(crate::file_style::StyleTarget::Heading),
            None => None,
        };
        let swatch = swatch_target.as_ref().map(|t| match self.current_style_choice(t, cx).color.as_deref().and_then(crate::item_style::parse_color) {
            Some(crate::item_style::ItemColor::Swatch(s)) => Some(s),
            _ => None,
        });
        let (p, ws, context) = (self.palette.get(), cx.weak_entity(), self.focus.clone());
        let popup = gpui_kit::component::menu::PopupMenu::build(window, cx, move |mut m, _, _| {
            m = m.action_context(context).min_w(px(220.));
            if let Some(target) = swatch_target.clone() {
                let ws = ws.clone();
                m = m.item(gpui_kit::component::menu::PopupMenuItem::element(move |_, _| swatch_row(&target, swatch, &p, ws.clone())));
            }
            for (a, cand) in &items {
                let (label, id, ws, cand, fg) = (a.label, a.id, ws.clone(), cand.clone(), p.fg);
                m = m.item(
                    gpui_kit::component::menu::PopupMenuItem::element(move |_, _| {
                        div().debug_selector(move || format!("menu-item-{label}")).text_color(fg).child(label)
                    })
                    .on_click(move |_, window, cx| {
                        if let Some(ws) = ws.upgrade() {
                            ws.update(cx, |w, cx| {
                                w.close_row_menu(window, cx);
                                if let Err(e) = embark::run_action(id, &cand, w, window, cx) {
                                    w.message(e, cx);
                                }
                            });
                        }
                    }),
                );
            }
            m
        });
        let focus = popup.focus_handle(cx);
        focus.focus(window, cx);
        let sub = cx.subscribe_in(&popup, window, |w, _, _: &DismissEvent, window, cx| w.close_row_menu(window, cx));
        self.row_menu = Some(RowMenu { popup, focus, _sub: sub, labels, path: full, pos, swatch });
        cx.notify();
    }

    pub(crate) fn close_row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(m) = self.row_menu.take() {
            if m.focus.contains_focused(window, cx) {
                self.focus.focus(window, cx);
            }
            cx.notify();
        }
    }

    /// The labels of the open sidebar context menu.
    pub fn row_menu_labels(&self, _cx: &App) -> Option<Vec<String>> {
        self.row_menu.as_ref().map(|m| m.labels.clone())
    }

    /// Test accessor: the open row menu's current swatch (outer `None`: no menu).
    pub fn row_menu_swatch(&self) -> Option<Option<crate::item_style::Swatch>> {
        self.row_menu.as_ref().and_then(|m| m.swatch)
    }

    /// The path the open sidebar context menu acts on.
    pub fn row_menu_path(&self) -> Option<PathBuf> {
        self.row_menu.as_ref().map(|m| m.path.clone())
    }

    /// Reveals `path` in the system file manager; a failure shows in the echo area.
    pub fn reveal_path(&mut self, path: &Path, cx: &mut Context<Self>) {
        let argv = crate::reveal::argv(crate::reveal::current_os(), path);
        self.reveal_spawned(crate::reveal::run(&argv), cx);
    }

    /// `app::reveal_in_file_manager`: the current tab's file.
    pub fn reveal_active(&mut self, cx: &mut Context<Self>) {
        match self.active_path(cx) {
            Some(p) => {
                let full = if p.is_absolute() { p } else { self.root.join(p) };
                self.reveal_path(&full, cx)
            }
            None => self.message("No file to reveal", cx),
        }
    }

    /// Reports the outcome of spawning the file manager.
    pub fn reveal_spawned(&mut self, r: Result<(), String>, cx: &mut Context<Self>) {
        if let Err(e) = r {
            self.message(format!("Could not open the file manager: {e}"), cx);
        }
    }

    pub fn opened_menu(&self) -> Option<en_ext::Menu> {
        self.menu
    }

    /// Closes the innermost minibuffer without accept, restore or history (embark actions).
    pub(crate) fn pop_minibuffer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((mb, prior)) = self.minibuffers.pop() else { return };
        self.keep_closing(mb, cx);
        if let Some(outer) = self.minibuffer().cloned() {
            outer.update(cx, |m, cx| m.focus_input(window, cx));
        } else {
            match prior {
                Some(h) => h.focus(window, cx),
                None => self.focus_workspace(window, cx),
            }
        }
        cx.notify();
    }

}

/// Whether a sidebar row's right-click menu starts with the colour dots: every file, heading and folder except
/// the root itself (an empty folder path).
pub fn row_has_swatches(kind: &crate::sidebar_rows::RowKind) -> bool {
    use crate::sidebar_rows::RowKind;
    !matches!(kind, RowKind::Folder { rel, .. } if rel.as_os_str().is_empty())
}

/// The menu's colour dots: nine swatches in `SWATCHES` order, then a hollow "no colour" dot. A click closes the
/// menu and sets only the colour; the handler never reads the popup (#232).
fn swatch_row(target: &crate::file_style::StyleTarget, current: Option<Option<crate::item_style::Swatch>>, p: &theme::Palette, ws: WeakEntity<Workspace>) -> gpui_kit::Div {
    use crate::item_style::{resolve_color, ItemColor, SWATCHES};
    let dot = |name: &'static str, colour: Option<crate::item_style::Swatch>| {
        let (target, ws) = (target.clone(), ws.clone());
        let marked = current.flatten() == colour && colour.is_some();
        let mut d = div()
            .id(SharedString::from(format!("menu-swatch-{name}")))
            .debug_selector(move || format!("menu-swatch-{name}"))
            .size(px(14.))
            .rounded_full()
            .cursor_pointer();
        d = match colour {
            Some(s) => d.bg(resolve_color(ItemColor::Swatch(s), p)),
            None => d.border_1().border_color(p.muted),
        };
        if marked {
            d = d.border_2().border_color(p.accent);
        }
        d.on_click(move |_, window, cx| {
            cx.stop_propagation();
            if let Some(ws) = ws.upgrade() {
                ws.update(cx, |w, cx| {
                    w.close_row_menu(window, cx);
                    w.set_row_colour(target.clone(), colour, cx).detach();
                });
            }
        })
    };
    let mut row = div().flex().flex_row().items_center().gap_2();
    for s in SWATCHES {
        row = row.child(dot(s.name(), Some(s)));
    }
    row.child(dot("none", None))
}

