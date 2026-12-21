//! Presets, themes, settings mutation, zen mode, display options, and chrome panel toggles.
use super::Workspace;
use crate::doom;
use crate::properties::panel_info;
use crate::settings;
use crate::sidebar_rows::Counts;
use crate::theme;
use crate::zen;
use en_ext::Preset;
use gpui_kit::*;
use org_view::DisplayOptions;
use std::path::PathBuf;
use std::rc::Rc;

impl Workspace {
    /// The active key-binding preset.
    pub fn preset(&self) -> Preset {
        self.settings.preset
    }

    /// Switches the preset live: stores and saves it; the outer key context becomes the preset's tag.
    pub fn set_preset(&mut self, p: Preset, cx: &mut Context<Self>) {
        self.settings.preset = p;
        self.meta_armed = false;
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        cx.notify();
    }

    /// The id of the theme drawn now.
    pub fn theme_id(&self) -> &'static str {
        self.shown.id
    }

    /// Makes `t` the drawn theme: palette, gpui-kit colours, and every open editor.
    fn apply_theme(&mut self, t: &'static doom::DoomTheme, cx: &mut Context<Self>) {
        self.shown = t;
        self.palette.set(theme::with_fonts(theme::palette_of(t), &self.settings));
        theme::install(cx, t, &self.settings);
        self.restyle_editors(cx);
        cx.notify();
    }

    /// Gives every open editor the current palette and text size.
    fn restyle_editors(&mut self, cx: &mut Context<Self>) {
        let th = theme::editor_theme(&self.palette.get(), px(self.settings.text_size), &self.settings.todo_faces);
        for p in self.panels.clone() {
            let Some(ed) = p.read(cx).editor().cloned() else { continue };
            ed.update(cx, |e, cx| e.set_theme(th.clone(), cx));
        }
    }

    /// `choice` is `"system"` or a theme id: stores it, saves, and applies it.
    pub fn set_theme(&mut self, choice: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if choice != "system" && doom::theme(choice).is_none() {
            return Err(format!("no theme {choice}"));
        }
        self.settings.theme = choice.to_string();
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        let t = theme::resolve(&self.settings, self.os_dark);
        self.apply_theme(t, cx);
        self.message(format!("Theme: {}", t.display_name()), cx);
        Ok(())
    }

    /// Shows theme `id` without storing or saving it.
    pub fn preview_theme(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let t = doom::theme(id).ok_or_else(|| format!("no theme {id}"))?;
        self.apply_theme(t, cx);
        Ok(())
    }

    /// Back to the stored choice.
    pub fn restore_theme(&mut self, cx: &mut Context<Self>) {
        let t = theme::resolve(&self.settings, self.os_dark);
        self.apply_theme(t, cx);
    }

    /// The OS appearance changed: re-resolves when the theme is `"system"`.
    pub fn appearance_changed(&mut self, os_dark: bool, cx: &mut Context<Self>) {
        self.os_dark = os_dark;
        if self.settings.theme == "system" {
            let t = theme::resolve(&self.settings, os_dark);
            self.apply_theme(t, cx);
        }
    }

    /// Stores new TODO defaults in every open editor and rebuilds the index with them.
    fn defaults_changed(&mut self, cx: &mut Context<Self>) {
        let d = self.defaults();
        for p in self.panels.clone() {
            let Some(ed) = p.read(cx).editor().cloned() else { continue };
            ed.update(cx, |e, cx| e.set_defaults(d.clone(), cx));
        }
        self.start_index(cx);
    }

    /// The settings page's text fields: a prompt with the current value, accepted through `set_setting`.
    pub(crate) fn edit_setting_text(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = crate::settings_page::field(key) else { return };
        let accept = Rc::new(move |a: crate::completing::Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            let crate::completing::Accepted::Input(text) = a else { return };
            if let Err(e) = w.set_setting(key, &text, window, cx) {
                w.message(e, cx);
            }
        });
        let mut r = crate::completing::Request::new(&format!("{}: ", f.label), "customize-value", Vec::new(), accept);
        r.require_match = false;
        r.initial = crate::settings_page::value_text(&self.settings, key).unwrap_or_default();
        self.completing_read(r, window, cx);
    }

    /// The font picker of a font setting: "Theme default", then the bundled and installed families. A typed name
    /// that matches none is taken as it is (it falls back like any missing font).
    pub(crate) fn pick_font(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        use crate::completing::{Accepted, Candidate, Payload, Request};
        let Some(f) = crate::settings_page::field(key) else { return };
        let cand = |text: String, value: String, note: Option<&str>| Candidate { text, annotation: note.map(Into::into), payload: Payload::Key(value) };
        let mut cands = vec![cand(crate::settings_page::FONT_DEFAULT.into(), String::new(), Some("the theme's font"))];
        cands.extend(crate::fonts::families(cx).into_iter().map(|n| cand(n.clone(), n, None)));
        let accept = Rc::new(move |a: Accepted, w: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>| {
            let value = match a {
                Accepted::Candidate(Candidate { payload: Payload::Key(v), .. }) => v,
                Accepted::Candidate(_) => return,
                Accepted::Input(t) => t,
            };
            if let Err(e) = w.set_setting(key, &value, window, cx) {
                w.message(e, cx);
            }
        });
        let src = crate::completing::Source { name: "", narrow: None, candidates: cands };
        let mut r = Request::new(&format!("{}: ", f.label), "customize-font", vec![src], accept);
        r.require_match = false;
        r.sort = en_search::sort::SortMode::Keep;
        self.completing_read(r, window, cx);
    }

    /// Parses `value` for the setting `key`, applies it live and saves it. On an error nothing changes and
    /// nothing is written. The theme keeps its own message; the rest say "Saved settings".
    pub fn set_setting(&mut self, key: &str, value: &str, _window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        use crate::settings_page::{field, FieldKind};
        let fld = field(key).ok_or_else(|| format!("no setting {key}"))?;
        let bad = || format!("bad value for {key}: {value}");
        match fld.kind {
            FieldKind::Bool => {
                let b = match value {
                    "true" | "on" | "On" => true,
                    "false" | "off" | "Off" => false,
                    _ => return Err(bad()),
                };
                match key {
                    "show_markup" => self.settings.show_markup = b,
                    "show_menu_bar" => self.settings.show_menu_bar = b,
                    "minibuffer_reverse" => self.settings.minibuffer_reverse = b,
                    "autosave" => self.settings.autosave = b,
                    "stats_panel" => self.settings.stats_panel = b,
                    "agenda_plain_timestamps" => self.settings.agenda_plain_timestamps = b,
                    "follow_link_narrows" => self.settings.follow_link_narrows = b,
                    "link_previews" => {
                        self.settings.link_previews = b;
                        if !b {
                            self.link_dismiss(cx);
                        }
                    }
                    "which_key" => self.settings.which_key = b,
                    "cursor_smooth" => self.settings.cursor_smooth = b,
                    "todo_log_into_drawer" => self.settings.todo_log_into_drawer = b,
                    "dim_inactive_panes" => self.settings.dim_inactive_panes = b,
                    _ => self.settings.fade = b,
                }
            }
            FieldKind::Number { min, max, .. } => {
                let n: f32 = value.trim().parse().map_err(|_| bad())?;
                if !n.is_finite() || n < min || n > max {
                    return Err(bad());
                }
                match key {
                    "text_size" => self.settings.text_size = n,
                    "measure_px" => self.settings.measure_px = n,
                    "minibuffer_rows" => self.settings.minibuffer_rows = n.round() as usize,
                    "which_key_delay_ms" => self.settings.which_key_delay_ms = n.round() as u32,
                    "link_preview_delay_ms" => self.settings.link_preview_delay_ms = n.round() as u32,
                    _ => self.settings.sidebar_w = n,
                }
            }
            FieldKind::Choice(choices) => {
                if !choices.iter().any(|(v, _)| *v == value) {
                    return Err(bad());
                }
                match key {
                    "preset" => {
                        let p = Preset::from_id(value).ok_or_else(bad)?;
                        self.set_preset(p, cx);
                        self.message("Saved settings", cx);
                        return Ok(());
                    }
                    "sidebar_counts" => {
                        self.settings.sidebar_counts = match value {
                            "headings" => Counts::Headings,
                            "words" => Counts::Words,
                            _ => Counts::Off,
                        }
                    }
                    "todo_log_done" => self.settings.todo_log_done = value.to_string(),
                    "cursor_style" => self.settings.cursor_style = en_editor::CaretStyle::from_id(value).ok_or_else(bad)?,
                    "cursor_blink" => self.settings.cursor_blink = en_editor::CaretBlink::from_id(value).ok_or_else(bad)?,
                    "tab_fold" => self.settings.tab_fold = org_view::TabFold::from_id(value).ok_or_else(bad)?,
                    "motion" => {
                        let m = crate::motion::MotionSetting::from_id(value).ok_or_else(bad)?;
                        self.settings.motion = m.id().to_string();
                        crate::motion::Motion::set_setting(cx, m);
                    }
                    "refile_scope" => self.settings.refile_scope = settings::RefileScope::from_id(value).ok_or_else(bad)?,
                    _ => self.settings.default_fold = settings::fold_from_id(value).ok_or_else(bad)?,
                }
            }
            FieldKind::Theme => {
                if key == "theme" {
                    return self.set_theme(value, cx).map_err(|_| bad());
                }
                if doom::theme(value).is_none() {
                    return Err(bad());
                }
                if key == "theme_dark" {
                    self.settings.theme_dark = value.to_string();
                } else {
                    self.settings.theme_light = value.to_string();
                }
            }
            FieldKind::Text => {
                let value = value.trim();
                if key == "quick_capture_key" {
                    if !value.is_empty() {
                        en_ext::check_global_key(value).map_err(|e| format!("{key}: {e}"))?;
                    }
                    self.settings.quick_capture_key = value.to_string();
                } else {
                    if let Err(e) = org_core::parse_todo_spec(value, org_core::SeqKind::Sequence) {
                        return Err(format!("{key}: {e}"));
                    }
                    self.settings.todo_keywords = value.to_string();
                }
            }
            FieldKind::Font => {
                let value = value.trim();
                if value.len() > 200 || value.contains(['\n', '\r']) {
                    return Err(bad());
                }
                let slot = match key {
                    "font_text" => &mut self.settings.font_text,
                    "font_mono" => &mut self.settings.font_mono,
                    _ => &mut self.settings.font_ui,
                };
                *slot = value.to_string();
            }
            FieldKind::ReadOnly => return Err(format!("{key} is read-only: edit settings.json")),
            FieldKind::Path => {
                if value.trim().is_empty() {
                    return Err(bad());
                }
                self.open_folder_at(PathBuf::from(value), cx);
                self.message("Saved settings", cx);
                return Ok(());
            }
        }
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        match key {
            "show_markup" => {
                let o = self.display_options();
                for p in self.panels.clone() {
                    let Some(ed) = p.read(cx).editor().cloned() else { continue };
                    ed.update(cx, |e, cx| e.set_display(o, cx));
                }
            }
            "text_size" => self.restyle_editors(cx),
            "font_text" | "font_mono" | "font_ui" => self.apply_theme(self.shown, cx),
            "measure_px" => {
                let m = self.settings.measure_px;
                for p in self.panels.clone() {
                    let Some(ed) = p.read(cx).editor().cloned() else { continue };
                    ed.update(cx, |e, cx| e.set_measure(m, cx));
                }
            }
            "fade" => self.refresh_fade(cx),
            "dim_inactive_panes" => self.sync_panes(cx),
            "tab_fold" => {
                let t = self.settings.tab_fold;
                for p in self.panels.clone() {
                    let Some(ed) = p.read(cx).editor().cloned() else { continue };
                    ed.update(cx, |e, _| e.set_tab_fold(t));
                }
            }
            "cursor_style" => {
                let st = self.settings.cursor_style;
                for p in self.panels.clone() {
                    let Some(ed) = p.read(cx).editor().cloned() else { continue };
                    ed.update(cx, |e, cx| e.set_caret_style(st, cx));
                }
            }
            "cursor_blink" => {
                let m = self.settings.cursor_blink;
                for p in self.panels.clone() {
                    let Some(ed) = p.read(cx).editor().cloned() else { continue };
                    ed.update(cx, |e, cx| e.set_caret_blink(m, cx));
                }
            }
            "cursor_smooth" => {
                let on = self.settings.cursor_smooth;
                for p in self.panels.clone() {
                    let Some(ed) = p.read(cx).editor().cloned() else { continue };
                    ed.update(cx, |e, cx| e.set_caret_smooth(on, cx));
                }
            }
            "theme_dark" | "theme_light" => self.restore_theme(cx),
            "sidebar_counts" => self.rebuild_rows(cx),
            "todo_keywords" | "todo_log_done" | "todo_log_into_drawer" => self.defaults_changed(cx),
            // The index records plain stamps only when this is on, and its cache records which: re-index.
            "agenda_plain_timestamps" => self.start_index(cx),
            _ => {}
        }
        self.message("Saved settings", cx);
        if key == "quick_capture_key" {
            self.quick_rebind(cx);
        }
        Ok(())
    }

    pub fn show_markup(&self) -> bool {
        self.settings.show_markup
    }

    /// The display options the setting stands for.
    pub(crate) fn display_options(&self) -> DisplayOptions {
        let m = self.settings.show_markup;
        DisplayOptions { hide_stars: !m, show_markup: m }
    }

    /// `app::toggle_markup`: flips "Show markup", saves it and restyles every open editor.
    pub fn toggle_markup(&mut self, cx: &mut Context<Self>) {
        self.settings.show_markup = !self.settings.show_markup;
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        let o = self.display_options();
        for p in self.panels.clone() {
            let Some(ed) = p.read(cx).editor().cloned() else { continue };
            ed.update(cx, |e, cx| e.set_display(o, cx));
        }
        cx.notify();
    }

    pub fn zen(&self) -> bool {
        self.zen
    }

    pub fn zen_hint(&self) -> bool {
        self.zen_hint
    }

    pub fn zen_owns_fullscreen(&self) -> bool {
        self.zen_owns_fs
    }

    pub fn fade(&self) -> bool {
        self.settings.fade
    }

    pub fn fade_toggle_label(&self) -> &'static str {
        zen::fade_label(self.settings.fade)
    }

    /// Dim the text outside the caret's paragraph: zen, with the setting on.
    fn refresh_fade(&mut self, cx: &mut Context<Self>) {
        let on = self.zen && self.settings.fade;
        for p in self.panels.clone() {
            let Some(ed) = p.read(cx).editor().cloned() else { continue };
            ed.update(cx, |e, cx| e.set_fade(on, cx));
        }
    }

    /// The corner toggle: flips the `fade` setting and saves it.
    pub fn toggle_fade(&mut self, cx: &mut Context<Self>) {
        self.settings.fade = !self.settings.fade;
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        self.refresh_fade(cx);
        cx.notify();
    }

    /// `app::toggle_zen`: hides the chrome and goes full screen, or undoes both (full screen only if zen set it).
    pub fn toggle_zen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.zen {
            if !window.is_fullscreen() {
                self.zen_owns_fs = true;
                window.toggle_fullscreen();
            }
        } else {
            if zen::exit_fullscreen(self.zen_owns_fs) && window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            self.zen_owns_fs = false;
        }
        self.zen = !self.zen;
        self.zen_flag.set(self.zen);
        self.zen_hint = self.zen;
        self.zen_serial += 1;
        self.refresh_fade(cx);
        if self.zen {
            let serial = self.zen_serial;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(zen::HINT_MS)).await;
                this.update(cx, |w, cx| {
                    if w.zen_serial == serial && w.zen_hint {
                        w.zen_hint = false;
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    /// Escape: leaves zen, if in it.
    pub fn leave_zen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The bound key reaches here instead of the key-down capture: a drag in flight takes it first.
        if self.cancel_resize(cx) | self.sidebar_drag_escape(cx) | self.pane_drag_escape(window, cx) {
            return;
        }
        if self.style_picker.is_some() {
            self.close_style_picker(window, cx);
            return;
        }
        if self.zen {
            self.toggle_zen(window, cx);
        }
    }

    pub fn menu_bar_shown(&self) -> bool {
        self.settings.show_menu_bar
    }

    /// `app::motion_reduce_toggle`: full motion becomes reduced; anything else becomes full. Saved.
    pub fn toggle_motion_reduce(&mut self, cx: &mut Context<Self>) {
        let next = if self.settings.motion_setting() == crate::motion::MotionSetting::Full {
            crate::motion::MotionSetting::Reduced
        } else {
            crate::motion::MotionSetting::Full
        };
        self.settings.motion = next.id().to_string();
        crate::motion::Motion::set_setting(cx, next);
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        self.message(format!("Animation: {}", next.id()), cx);
        cx.notify();
    }

    /// `app::toggle_menu_bar`: shows or hides the menu titles and saves the setting.
    pub fn toggle_menu_bar(&mut self, cx: &mut Context<Self>) {
        self.settings.show_menu_bar = !self.settings.show_menu_bar;
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        cx.notify();
    }

    pub fn panel_open(&self) -> bool {
        self.settings.panel_open
    }

    /// `app::toggle_properties`: shows or hides the right panel and remembers it in the settings.
    pub fn toggle_properties(&mut self, cx: &mut Context<Self>) {
        self.settings.panel_open = !self.settings.panel_open;
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        cx.notify();
    }

    /// The properties panel's "Writing Stats" section, as drawn.
    pub fn stats_section(&self, cx: &App) -> Option<crate::properties::StatsSection> {
        if !self.settings.panel_open || !self.settings.stats_panel || self.zen {
            return None;
        }
        let e = self.editor.as_ref()?.read(cx);
        Some(crate::properties::stats_section(e.document(cx), e.point(), self.writing_stats()?, self.selection_stats()))
    }

    /// `app::toggle_stats`: shows or hides the panel's "Writing Stats" section. Saved.
    pub fn toggle_stats(&mut self, cx: &mut Context<Self>) {
        self.settings.stats_panel = !self.settings.stats_panel;
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        cx.notify();
    }

    /// The panel's lines for the active editor's point: the outline path, then the properties.
    pub fn properties_lines(&self, cx: &App) -> Vec<String> {
        self.editor.as_ref().map(|e| {
            let e = e.read(cx);
            panel_info(e.document(cx), e.point()).lines()
        }).unwrap_or_default()
    }

    /// Title of the heading the active editor is narrowed to.
    pub fn narrowed_to(&self, cx: &App) -> Option<String> {
        self.editor.as_ref()?.read(cx).narrowed_title(cx)
    }

}
