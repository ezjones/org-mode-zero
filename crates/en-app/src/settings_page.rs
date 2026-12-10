//! The Settings tab (plan 3, Tasks 5 to 6b). A stub for now: the title and nothing else.
use gpui_kit::component::scroll::ScrollableElement as _;
use crate::{theme::Palette, workspace::Workspace};
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::*;

/// The Settings page's sections, in page order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Keys,
    Files,
    Behaviour,
    Sidebar,
    Startup,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldKind {
    Bool,
    Number { min: f32, max: f32, step: f32 },
    /// (value, label)
    Choice(&'static [(&'static str, &'static str)]),
    Theme,
    Path,
    /// Free text, changed through a minibuffer prompt.
    Text,
    /// A font family, picked in the minibuffer; empty means the theme's.
    Font,
    /// Shown only; changed in `settings.json`.
    ReadOnly,
}

/// How an empty font setting reads on the page and in the picker.
pub const FONT_DEFAULT: &str = "Theme default";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub section: Section,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: FieldKind,
}

const PRESETS: &[(&str, &str)] = &[("emacs", "Emacs"), ("windows", "Windows"), ("macos", "macOS")];
const COUNTS: &[(&str, &str)] = &[("off", "Off"), ("headings", "Headings"), ("words", "Words")];
const LOG_DONE: &[(&str, &str)] = &[("none", "None"), ("time", "Time"), ("note", "Note")];
const CURSOR_STYLES: &[(&str, &str)] = &[("bar", "Bar"), ("block", "Block"), ("hollow", "Hollow"), ("underline", "Underline")];
const CURSOR_BLINKS: &[(&str, &str)] =
    &[("off", "Off"), ("blink", "Blink"), ("smooth", "Smooth"), ("phase", "Phase"), ("expand", "Expand")];
const TAB_FOLDS: &[(&str, &str)] = &[("toggle", "Toggle one level"), ("org", "Org cycle")];
const MOTIONS: &[(&str, &str)] = &[("system", "Follow the system"), ("full", "Full"), ("reduced", "Reduced"), ("off", "Off")];
const REFILE_SCOPES: &[(&str, &str)] = &[("file", "This file"), ("folder", "Whole folder")];
const FOLDS: &[(&str, &str)] = &[
    ("overview", "Overview"),
    ("content", "Contents"),
    ("showall", "Show all"),
    ("showeverything", "Show everything"),
];

const fn f(key: &'static str, section: Section, label: &'static str, help: &'static str, kind: FieldKind) -> Field {
    Field { key, section, label, help, kind }
}

const fn num(min: f32, max: f32, step: f32) -> FieldKind {
    FieldKind::Number { min, max, step }
}

static FIELDS: [Field; 38] = [
    f("theme", Section::Appearance, "Theme", "System follows the OS light or dark mode.", FieldKind::Theme),
    f("theme_dark", Section::Appearance, "Dark theme (System)", "Used while the OS is dark.", FieldKind::Theme),
    f("theme_light", Section::Appearance, "Light theme (System)", "Used while the OS is light.", FieldKind::Theme),
    f("text_size", Section::Appearance, "Text size", "Editor text size in px.", num(12.0, 28.0, 1.0)),
    f("measure_px", Section::Appearance, "Text width", "Width of the text column in px.", num(480.0, 1200.0, 20.0)),
    f("font_text", Section::Appearance, "Text font", "Prose and headings in a file.", FieldKind::Font),
    f("font_mono", Section::Appearance, "Code font", "Code, blocks, tables and drawers.", FieldKind::Font),
    f("font_ui", Section::Appearance, "Interface font", "Menus, the sidebar, tabs, the agenda and quick capture.", FieldKind::Font),
    f("show_markup", Section::Appearance, "Show markup", "Show stars and raw Org markup.", FieldKind::Bool),
    f("show_menu_bar", Section::Appearance, "Show menu bar", "Show the menu titles in the title bar. F10 still opens them.", FieldKind::Bool),
    f("dim_inactive_panes", Section::Appearance, "Dim inactive panes", "Dim the panes that are not focused.", FieldKind::Bool),
    f("fade", Section::Appearance, "Fade in zen", "Dim the text outside the caret's paragraph.", FieldKind::Bool),
    f("minibuffer_rows", Section::Appearance, "Minibuffer rows", "Most candidate rows the minibuffer shows.", num(5.0, 30.0, 1.0)),
    f("minibuffer_reverse", Section::Appearance, "Candidates above the prompt", "List the candidates above the prompt, best match nearest it.", FieldKind::Bool),
    f("cursor_style", Section::Appearance, "Cursor style", "The editor caret's shape.", FieldKind::Choice(CURSOR_STYLES)),
    f("cursor_blink", Section::Appearance, "Cursor blink", "How the caret blinks.", FieldKind::Choice(CURSOR_BLINKS)),
    f("cursor_smooth", Section::Appearance, "Smooth cursor", "Glide the caret to its new position.", FieldKind::Bool),
    f("preset", Section::Keys, "Key preset", "Which key bindings are active.", FieldKind::Choice(PRESETS)),
    f("which_key", Section::Keys, "Show key hints", "List the keys that can follow a prefix key such as C-c.", FieldKind::Bool),
    f("which_key_delay_ms", Section::Keys, "Key hint delay", "How long a prefix key waits before the hints show, in ms.", num(200.0, 900.0, 100.0)),
    f("root", Section::Files, "Root folder", "The folder of Org files.", FieldKind::Path),
    f("autosave", Section::Files, "Autosave", "Save changes 2 seconds after the last edit and when the window loses focus.", FieldKind::Bool),
    f("agenda_plain_timestamps", Section::Files, "Agenda: plain timestamps", "Show headings with a plain active timestamp in the agenda. Changing it re-indexes the folder.", FieldKind::Bool),
    f("follow_link_narrows", Section::Files, "Narrow on following links", "Narrow the tab to the entry a followed link lands on.", FieldKind::Bool),
    f("link_previews", Section::Files, "Link previews", "Rest the mouse on a link to see its target.", FieldKind::Bool),
    f("link_preview_delay_ms", Section::Files, "Link preview delay", "How long the mouse rests before the card shows, in ms.", num(0.0, 2000.0, 100.0)),
    f("todo_keywords", Section::Files, "TODO keywords", "Keywords for files without a #+TODO line, like TODO NEXT | DONE.", FieldKind::Text),
    f("todo_log_done", Section::Files, "Log when done", "What to record when an entry becomes DONE.", FieldKind::Choice(LOG_DONE)),
    f("todo_log_into_drawer", Section::Files, "Log into drawer", "Put state-change entries in a LOGBOOK drawer.", FieldKind::Bool),
    f("tab_fold", Section::Behaviour, "Tab on a heading", "Toggle opens and closes only that level; Org cycle goes folded, children, subtree.", FieldKind::Choice(TAB_FOLDS)),
    f("motion", Section::Behaviour, "Animation", "Follow the system's reduce-motion switch, or force full, reduced (fades only) or no animation.", FieldKind::Choice(MOTIONS)),
    f("stats_panel", Section::Behaviour, "Writing stats", "Show word counts and goals in the properties panel.", FieldKind::Bool),
    f("refile_scope", Section::Behaviour, "Refile targets", "Refile to headings of this file only, or of every file in the folder.", FieldKind::Choice(REFILE_SCOPES)),
    f("capture_templates", Section::Behaviour, "Capture templates", "The templates of org-capture, read-only. Edit capture_templates in settings.json.", FieldKind::ReadOnly),
    f("quick_capture_key", Section::Behaviour, "Quick capture key", "System-wide key that opens the small capture window from any app, like ctrl-alt-space. Empty turns it off. Not available on Wayland.", FieldKind::Text),
    f("sidebar_counts", Section::Sidebar, "Counts", "What the sidebar counts beside files.", FieldKind::Choice(COUNTS)),
    f("sidebar_w", Section::Sidebar, "Width", "Sidebar width in px.", num(160.0, 480.0, 10.0)),
    f("default_fold", Section::Startup, "Default fold", "How a file first opens.", FieldKind::Choice(FOLDS)),
];

pub fn fields() -> &'static [Field] {
    &FIELDS
}

/// The field named `key`.
pub fn field(key: &str) -> Option<&'static Field> {
    FIELDS.iter().find(|f| f.key == key)
}

fn label_of(choices: &'static [(&'static str, &'static str)], value: &str) -> String {
    choices.iter().find(|(v, _)| *v == value).map_or_else(|| value.to_string(), |(_, l)| l.to_string())
}

fn theme_text(id: &str) -> String {
    if id == "system" {
        "System".into()
    } else {
        crate::doom::theme(id).map_or_else(|| id.to_string(), |t| t.display_name())
    }
}

/// The current value as the page shows it.
pub fn value_text(s: &crate::settings::Settings, key: &str) -> Option<String> {
    let onoff = |b: bool| if b { "On" } else { "Off" }.to_string();
    Some(match key {
        "theme" => theme_text(&s.theme),
        "theme_dark" => theme_text(&s.theme_dark),
        "theme_light" => theme_text(&s.theme_light),
        "text_size" => s.text_size.to_string(),
        "font_text" | "font_mono" | "font_ui" => {
            let v = match key {
                "font_text" => &s.font_text,
                "font_mono" => &s.font_mono,
                _ => &s.font_ui,
            };
            if v.trim().is_empty() { FONT_DEFAULT.to_string() } else { v.clone() }
        }
        "measure_px" => s.measure_px.to_string(),
        "show_markup" => onoff(s.show_markup),
        "show_menu_bar" => onoff(s.show_menu_bar),
        "fade" => onoff(s.fade),
        "dim_inactive_panes" => onoff(s.dim_inactive_panes),
        "minibuffer_rows" => s.minibuffer_rows.to_string(),
        "minibuffer_reverse" => onoff(s.minibuffer_reverse),
        "autosave" => onoff(s.autosave),
        "stats_panel" => onoff(s.stats_panel),
        "agenda_plain_timestamps" => onoff(s.agenda_plain_timestamps),
        "follow_link_narrows" => onoff(s.follow_link_narrows),
        "link_previews" => onoff(s.link_previews),
        "link_preview_delay_ms" => s.link_preview_delay_ms.to_string(),
        "which_key" => onoff(s.which_key),
        "which_key_delay_ms" => s.which_key_delay_ms.to_string(),
        "cursor_style" => label_of(CURSOR_STYLES, s.cursor_style.id()),
        "cursor_blink" => label_of(CURSOR_BLINKS, s.cursor_blink.id()),
        "cursor_smooth" => onoff(s.cursor_smooth),
        "todo_keywords" => s.todo_keywords.clone(),
        "quick_capture_key" => s.quick_capture_key.clone(),
        "todo_log_done" => label_of(LOG_DONE, &s.todo_log_done),
        "todo_log_into_drawer" => onoff(s.todo_log_into_drawer),
        "preset" => s.preset.label().to_string(),
        "root" => s.root.display().to_string(),
        "sidebar_counts" => label_of(COUNTS, &counts_id(s.sidebar_counts)),
        "sidebar_w" => s.sidebar_w.to_string(),
        "tab_fold" => label_of(TAB_FOLDS, s.tab_fold.id()),
        "refile_scope" => label_of(REFILE_SCOPES, s.refile_scope.id()),
        "motion" => label_of(MOTIONS, s.motion_setting().id()),
        "capture_templates" => s.capture_templates.iter().map(|t| format!("{} {}", t.key, t.name)).collect::<Vec<_>>().join(", "),
        "default_fold" => label_of(FOLDS, &crate::settings::fold_id(&s.default_fold)),
        _ => return None,
    })
}

pub(crate) fn counts_id(c: crate::sidebar_rows::Counts) -> String {
    use crate::sidebar_rows::Counts;
    match c {
        Counts::Off => "off",
        Counts::Headings => "headings",
        Counts::Words => "words",
    }
    .into()
}

/// All `in_mx` commands sorted by name: (name, keys of the preset joined ", ", description).
pub fn key_rows(p: en_ext::Preset) -> Vec<(String, String, &'static str)> {
    let binds = en_ext::bindings(p);
    let mut rows: Vec<_> = en_ext::commands()
        .iter()
        .filter(|c| c.in_mx)
        .map(|c| {
            let keys: Vec<String> = binds.iter().filter(|b| b.command == c.id).map(|b| en_ext::format_keys(p, b.keys)).collect();
            (c.name.to_string(), keys.join(", "), c.description)
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows
}

pub struct SettingsPage {
    pub focus: FocusHandle,
    /// The section `open_settings` asked to scroll to.
    pub section: Option<Section>,
    ws: WeakEntity<Workspace>,
    scroll: ScrollHandle,
    scrolled: bool,
}

impl SettingsPage {
    pub fn new(ws: WeakEntity<Workspace>, cx: &mut Context<Self>) -> Self {
        SettingsPage { focus: cx.focus_handle(), section: None, ws, scroll: ScrollHandle::new(), scrolled: true }
    }

    /// Asks the page to scroll `section`'s heading to the top (or nothing).
    pub fn request(&mut self, section: Option<Section>, cx: &mut Context<Self>) {
        self.section = section;
        self.scrolled = section.is_none();
        cx.notify();
    }

    /// Scrolls by one viewport less a little overlap; `down` false goes up.
    fn page(&mut self, down: bool, cx: &mut Context<Self>) {
        let view = f32::from(self.scroll.bounds().size.height);
        let step = (view * 0.9).max(40.0);
        let max = f32::from(self.scroll.max_offset().y);
        let cur = -f32::from(self.scroll.offset().y);
        let to = if down { (cur + step).min(max) } else { (cur - step).max(0.0) };
        self.scroll.set_offset(gpui_kit::point(px(0.), px(-to)));
        cx.notify();
    }

    /// The page's scroll offset and the most it can scroll (test accessor).
    pub fn scroll_numbers(&self) -> (f32, f32) {
        (-f32::from(self.scroll.offset().y), f32::from(self.scroll.max_offset().y))
    }

    /// The section the page was asked to scroll to (test accessor).
    pub fn scroll_target(&self) -> Option<Section> {
        self.section
    }
}

impl Focusable for SettingsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn section_title(s: Section) -> &'static str {
    match s {
        Section::Appearance => "Appearance",
        Section::Keys => "Keys",
        Section::Files => "Files",
        Section::Behaviour => "Behaviour",
        Section::Sidebar => "Sidebar",
        Section::Startup => "Startup",
    }
}

fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

/// Calls `set_setting` on the workspace; errors go to the echo area through the workspace itself.
fn apply(ws: &WeakEntity<Workspace>, key: &'static str, value: String, window: &mut Window, cx: &mut App) {
    ws.update(cx, |w, cx| {
        let _ = w.set_setting(key, &value, window, cx);
    })
    .ok();
}

fn stepper(ws: &WeakEntity<Workspace>, f: &Field, cur: &str, min: f32, max: f32, step: f32, p: &Palette) -> AnyElement {
    let n: f32 = cur.parse().unwrap_or(min);
    let key = f.key;
    let btn = |id: String, label: &'static str, to: f32| {
        let ws = ws.clone();
        Button::new(SharedString::from(id)).label(label).outline().on_click(move |_, window, cx| {
            apply(&ws, key, format!("{}", to.clamp(min, max)), window, cx)
        })
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(btn(format!("settings-minus-{key}"), "\u{2212}", n - step))
        .child(div().min_w(px(44.)).flex().justify_center().text_color(p.fg).child(cur.to_string()))
        .child(btn(format!("settings-plus-{key}"), "+", n + step))
        .into_any_element()
}

fn choice_button(ws: &WeakEntity<Workspace>, f: &Field, cur_id: String, cur_label: String, p: &Palette) -> AnyElement {
    let key = f.key;
    let kind = f.kind;
    let ws = ws.clone();
    let (swatch_border, fg) = (p.border, p.fg);
    Button::new(SharedString::from(format!("settings-choice-{key}")))
        .label(cur_label)
        .outline()
        .dropdown_menu(move |mut menu, _, _| {
            let add = |menu: PopupMenu, id: &'static str, label: String, sw: Option<(u32, u32)>| {
                let ws = ws.clone();
                let mut item = match sw {
                    None => PopupMenuItem::new(label),
                    Some((bg, lv)) => PopupMenuItem::element(move |_, _| {
                        let sq = |c: u32| div().w(px(10.)).h(px(10.)).border_1().border_color(swatch_border).bg(hex(c));
                        div().flex().items_center().gap_2().text_color(fg).child(sq(bg)).child(sq(lv)).child(label.clone())
                    }),
                };
                item = item.checked(cur_id == id).on_click(move |_, window, cx| apply(&ws, key, id.to_string(), window, cx));
                menu.item(item)
            };
            match kind {
                FieldKind::Theme => {
                    menu = add(menu, "system", "System".into(), None);
                    for t in crate::doom::themes() {
                        menu = add(menu, t.id, t.display_name(), Some((t.pal.bg, t.org.levels[0])));
                    }
                }
                FieldKind::Choice(cs) => {
                    for (v, l) in cs {
                        menu = add(menu, v, l.to_string(), None);
                    }
                }
                _ => {}
            }
            menu
        })
        .into_any_element()
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(wsh) = self.ws.upgrade() else {
            return div().id("settings-page").size_full().track_focus(&self.focus).into_any_element();
        };
        let (s, p, preset, measure) = {
            let w = wsh.read(cx);
            (w.settings().clone(), w.palette(), w.preset(), w.settings().measure_px)
        };
        let ws = self.ws.clone();
        let system = s.theme == "system";
        let measure = px(measure as f32);
        let mut children: Vec<AnyElement> = vec![];
        let mut heading_ix: Vec<(Section, usize)> = vec![];
        let mut last = None;
        for f in fields() {
            if (f.key == "theme_dark" || f.key == "theme_light") && !system {
                continue;
            }
            if last != Some(f.section) {
                if let Some(prev) = last {
                    if prev == Section::Keys {
                        children.push(key_table(preset, &p));
                    }
                }
                heading_ix.push((f.section, children.len()));
                children.push(
                    div().mt_4().mb_1().text_size(px(18.)).text_color(p.headings[0]).child(section_title(f.section)).into_any_element(),
                );
                last = Some(f.section);
            }
            let text = value_text(&s, f.key).unwrap_or_default();
            let key = f.key;
            let control: AnyElement = match f.kind {
                FieldKind::Bool => {
                    let on = text == "On";
                    let ws = ws.clone();
                    div()
                        .debug_selector(move || format!("settings-switch-{key}"))
                        .flex_none()
                        .child(Switch::new(SharedString::from(format!("settings-sw-{key}"))).checked(on).on_click(move |v, window, cx| {
                            apply(&ws, key, v.to_string(), window, cx)
                        }))
                        .into_any_element()
                }
                FieldKind::Number { min, max, step } => stepper(&ws, f, &text, min, max, step, &p),
                FieldKind::Choice(cs) => {
                    let id = match key {
                        "preset" => s.preset.id().to_string(),
                        "sidebar_counts" => counts_id(s.sidebar_counts),
                        "todo_log_done" => s.todo_log_done.clone(),
                        "cursor_style" => s.cursor_style.id().to_string(),
                        "cursor_blink" => s.cursor_blink.id().to_string(),
                        "tab_fold" => s.tab_fold.id().to_string(),
                        "refile_scope" => s.refile_scope.id().to_string(),
                        "motion" => s.motion_setting().id().to_string(),
                        _ => crate::settings::fold_id(&s.default_fold),
                    };
                    let _ = cs;
                    choice_button(&ws, f, id, text, &p)
                }
                FieldKind::Theme => {
                    let id = match key {
                        "theme" => s.theme.clone(),
                        "theme_dark" => s.theme_dark.clone(),
                        _ => s.theme_light.clone(),
                    };
                    choice_button(&ws, f, id, text, &p)
                }
                FieldKind::Text => {
                    let ws = ws.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_color(p.fg).child(text))
                        .child(Button::new(SharedString::from(format!("settings-edit-{key}"))).label("Change\u{2026}").outline().on_click(
                            move |_, window, cx| {
                                ws.update(cx, |w, cx| w.edit_setting_text(key, window, cx)).ok();
                            },
                        ))
                        .into_any_element()
                }
                FieldKind::Font => {
                    let ws = ws.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_color(p.fg).child(text))
                        .child(Button::new(SharedString::from(format!("settings-font-{key}"))).label("Change\u{2026}").outline().on_click(
                            move |_, window, cx| {
                                ws.update(cx, |w, cx| w.pick_font(key, window, cx)).ok();
                            },
                        ))
                        .into_any_element()
                }
                FieldKind::ReadOnly => div().text_color(p.fg).child(text).into_any_element(),
                FieldKind::Path => {
                    let ws = ws.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().text_color(p.fg).child(text))
                        .child(Button::new("settings-change-root").label("Change\u{2026}").outline().on_click(move |_, window, cx| {
                            ws.update(cx, |w, cx| {
                                let _ = w.run_command("app::open_folder", window, cx);
                            })
                            .ok();
                        }))
                        .into_any_element()
                }
            };
            children.push(
                div()
                    .id(SharedString::from(format!("settings-row-{key}")))
                    .debug_selector(move || format!("settings-row-{key}"))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py_1()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_color(p.fg).child(f.label))
                            .child(div().text_size(px(12.)).text_color(p.muted).child(f.help)),
                    )
                    .child(control)
                    .into_any_element(),
            );
        }
        if last == Some(Section::Keys) {
            children.push(key_table(preset, &p));
        }
        if !self.scrolled {
            if let Some((_, ix)) = self.section.and_then(|t| heading_ix.iter().find(|(s, _)| *s == t).copied()) {
                self.scroll.scroll_to_top_of_item(ix);
                self.scrolled = true;
                cx.notify();
            }
        }
        let _ = window;
        // The scroll handle's items are the container's direct children, so each row is wrapped to centre itself.
        let rows = children.into_iter().map(|c| {
            div().flex().flex_col().flex_none().w_full().max_w(measure).mx_auto().px_4().font_family(p.ui_font).child(c)
        });
        div()
            .id("settings-page")
            .debug_selector(|| "settings-page".to_string())
            .key_context("SettingsPage")
            .on_action(cx.listener(|t, _: &crate::commands::settings::PageDown, _, cx| t.page(true, cx)))
            .on_action(cx.listener(|t, _: &crate::commands::settings::PageUp, _, cx| t.page(false, cx)))
            .size_full()
            .track_focus(&self.focus)
            .bg(p.bg)
            .text_color(p.fg)
            .relative()
            .child(
                div()
                    .id("settings-rows")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .py_4()
                    .children(rows),
            )
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}

fn key_table(preset: en_ext::Preset, p: &Palette) -> AnyElement {
    let mono = |t: String, c: Hsla| div().text_size(px(12.)).font_family(p.ui_mono_font).text_color(c).child(t);
    div()
        .id("settings-key-table")
        .flex()
        .flex_col()
        .mt_2()
        .children(key_rows(preset).into_iter().map(|(name, keys, desc)| {
            div()
                .flex()
                .gap_3()
                .py_0p5()
                .child(mono(name, p.fg).w(px(220.)).flex_none())
                .child(mono(keys, p.accent).w(px(160.)).flex_none())
                .child(div().text_size(px(12.)).text_color(p.muted).child(desc))
        }))
        .into_any_element()
}
