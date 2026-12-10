//! `settings.json` in the app data folder. Unknown keys are preserved across saves.
use crate::app_data::AppData;
use crate::sidebar_rows::Counts;
use org_core::Startup;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

const FILE: &str = "settings.json";

pub const DEFAULT_TEXT_SIZE: f32 = 16.0;
pub const MIN_TEXT_SIZE: f32 = 12.0;
pub const MAX_TEXT_SIZE: f32 = 28.0;
pub const DEFAULT_SIDEBAR_W: f32 = 260.0;
pub const MIN_SIDEBAR_W: f32 = 160.0;
pub const MAX_SIDEBAR_W: f32 = 480.0;

pub const DEFAULT_LIBRARY_W: f32 = 200.0;
pub const MIN_LIBRARY_W: f32 = 140.0;
pub const MAX_LIBRARY_W: f32 = 360.0;
pub const DEFAULT_CARDS_W: f32 = 280.0;
pub const MIN_CARDS_W: f32 = 180.0;
pub const MAX_CARDS_W: f32 = 560.0;

fn clamp_w(w: f32, default: f32, min: f32, max: f32) -> f32 {
    if !w.is_finite() || w <= 0.0 {
        default
    } else {
        w.clamp(min, max)
    }
}

/// A sidebar width made safe: clamped to `MIN..=MAX`; NaN, infinite and non-positive fall back to the default.
pub fn clamp_sidebar_w(w: f32) -> f32 {
    clamp_w(w, DEFAULT_SIDEBAR_W, MIN_SIDEBAR_W, MAX_SIDEBAR_W)
}

/// `clamp_sidebar_w` for the cards view's library column.
pub fn clamp_library_w(w: f32) -> f32 {
    clamp_w(w, DEFAULT_LIBRARY_W, MIN_LIBRARY_W, MAX_LIBRARY_W)
}

/// `clamp_sidebar_w` for the cards view's files column.
pub fn clamp_cards_w(w: f32) -> f32 {
    clamp_w(w, DEFAULT_CARDS_W, MIN_CARDS_W, MAX_CARDS_W)
}

/// Whether the sidebar offers its library (cards) view. Off for now (user, 2026-12-06): no button, no M-x entry,
/// and a saved `cards` loads as the tree. `app::toggle_sidebar_view` itself still works.
pub const LIBRARY_VIEW_SHOWN: bool = false;

/// What the sidebar shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarView {
    /// Folders, files and headings in one tree.
    #[default]
    Tree,
    /// The library column and the selected place's files.
    Cards,
}

impl SidebarView {
    pub fn id(self) -> &'static str {
        match self {
            SidebarView::Tree => "tree",
            SidebarView::Cards => "cards",
        }
    }

    pub fn from_id(s: &str) -> Option<SidebarView> {
        match s {
            "tree" => Some(SidebarView::Tree),
            "cards" => Some(SidebarView::Cards),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub root: PathBuf,
    /// `"system"` or a doom theme id; an unknown id falls back when resolved, and is kept in the file.
    pub theme: String,
    /// The theme System mode uses while the OS is dark.
    pub theme_dark: String,
    /// The theme System mode uses while the OS is light.
    pub theme_light: String,
    /// Editor text size in px, clamped to `MIN_TEXT_SIZE..=MAX_TEXT_SIZE`.
    pub text_size: f32,
    /// Font family for prose and headings in a file; empty means the theme's.
    pub font_text: String,
    /// Font family for code, blocks, tables and drawers; empty means the theme's.
    pub font_mono: String,
    /// Font family for the chrome (menus, sidebar, tabs, agenda, quick capture); empty means the theme's.
    pub font_ui: String,
    #[serde(with = "fold")]
    pub default_fold: Startup,
    /// What Tab does on a heading: `toggle` (one level) or `org` (Org's three-state cycle).
    #[serde(with = "tab_fold_serde")]
    pub tab_fold: org_view::TabFold,
    /// Where `org-refile` offers targets: the current `file` or the whole `folder`.
    #[serde(with = "refile_scope_serde")]
    pub refile_scope: RefileScope,
    pub sidebar_w: f32,
    /// `tree` or `cards`.
    #[serde(with = "sidebar_view_serde")]
    pub sidebar_view: SidebarView,
    /// The cards view's column widths in px.
    pub library_w: f32,
    pub cards_w: f32,
    pub panel_open: bool,
    /// The panel has its "Writing Stats" section.
    pub stats_panel: bool,
    /// The file-tree sidebar is shown.
    pub sidebar_visible: bool,
    /// The menu titles are shown in the title bar (F10 / Alt still open them while hidden).
    pub show_menu_bar: bool,
    /// Keys of the open sidebar rows (`sidebar_rows::Open`), saved when the window closes.
    pub sidebar_open: Vec<String>,
    /// What the sidebar counts beside files and folders.
    pub sidebar_counts: Counts,
    /// Show the raw Org markup: stars, no scaled headings.
    pub show_markup: bool,
    /// Width of the text column in px (ezwrite's measure).
    pub measure_px: f32,
    /// Dim the panes that are not focused.
    pub dim_inactive_panes: bool,
    /// Zen's fade: dim the text outside the caret's paragraph (takes effect in zen).
    pub fade: bool,
    /// Most candidate rows the minibuffer shows (5..=30).
    pub minibuffer_rows: usize,
    /// Candidates above the prompt, the best match nearest it.
    pub minibuffer_reverse: bool,
    /// Save dirty files 2 s after the last edit, on tab close, window blur and quit.
    pub autosave: bool,
    /// The index records the plain active `<...>` stamps in a heading's text, for the agenda. Changing it re-indexes.
    pub agenda_plain_timestamps: bool,
    /// Capture templates (Org's `org-capture-templates`).
    pub capture_templates: Vec<crate::capture::CaptureTemplate>,
    /// The template `C-c c` opens at once; empty shows the picker.
    pub capture_default: String,
    /// The system-wide quick-capture key (#423); empty turns it off.
    pub quick_capture_key: String,
    /// The agenda `C-c a` opens at once (`a`, `t` or `m`); empty shows the dispatcher.
    pub agenda_default: String,
    /// Folders or files (relative to the root) the agenda reads; empty means every indexed file.
    pub agenda_files: Vec<String>,
    /// Folders (relative to the root) the agenda skips.
    pub agenda_exclude: Vec<String>,
    /// The user's saved views of the TODOs view; the five built-in ones are always there besides these.
    pub todo_saved_views: Vec<crate::agenda_todos::SavedView>,
    /// Following a link that lands on a heading narrows the tab to that subtree.
    pub follow_link_narrows: bool,
    /// Resting the mouse on a link shows a card with the target's first lines.
    pub link_previews: bool,
    /// How long the mouse rests on a link before the card shows, in ms (0: at once).
    pub link_preview_delay_ms: u32,
    /// Show the keys that can follow a prefix key after a short wait.
    pub which_key: bool,
    /// How long a prefix key waits before the hints show, in ms.
    pub which_key_delay_ms: u32,
    /// The Org editor's caret shape.
    #[serde(with = "caret_style_serde")]
    pub cursor_style: en_editor::CaretStyle,
    /// How the caret blinks (stored; no effect yet).
    #[serde(with = "caret_blink_serde")]
    pub cursor_blink: en_editor::CaretBlink,
    /// The caret glides to its new position (stored; no effect yet).
    pub cursor_smooth: bool,
    /// Org's `org-todo-keyword-faces`: keyword to colour (`#rrggbb` or an X11 name); an unknown name is skipped.
    pub todo_faces: BTreeMap<String, String>,
    /// Org's `org-todo-keywords` for files without a `#+TODO` line (`TODO | DONE` syntax).
    pub todo_keywords: String,
    /// Org's `org-log-done`: `"none"`, `"time"` or `"note"`.
    pub todo_log_done: String,
    /// Org's `org-log-into-drawer`.
    pub todo_log_into_drawer: bool,
    /// The key-binding preset.
    #[serde(with = "preset_serde")]
    pub preset: en_ext::Preset,
    /// `"system"`, `"full"`, `"reduced"` or `"off"`; an unknown text resolves to system and is kept in the file.
    pub motion: String,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Settings {
    /// The `motion` setting; an unknown text is `System`.
    pub fn motion_setting(&self) -> crate::motion::MotionSetting {
        crate::motion::MotionSetting::from_id(&self.motion).unwrap_or_default()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            root: dirs::home_dir().unwrap_or_default().join("org"),
            theme: "system".into(),
            theme_dark: "doom-molokai".into(),
            theme_light: "doom-one-light".into(),
            text_size: DEFAULT_TEXT_SIZE,
            font_text: String::new(),
            font_mono: String::new(),
            font_ui: String::new(),
            default_fold: Startup::Overview,
            tab_fold: org_view::TabFold::Toggle,
            refile_scope: RefileScope::File,
            sidebar_w: DEFAULT_SIDEBAR_W,
            sidebar_view: SidebarView::Tree,
            library_w: DEFAULT_LIBRARY_W,
            cards_w: DEFAULT_CARDS_W,
            panel_open: false,
            stats_panel: true,
            sidebar_visible: true,
            show_menu_bar: true,
            sidebar_open: Vec::new(),
            sidebar_counts: Counts::Off,
            show_markup: false,
            measure_px: 667.0,
            dim_inactive_panes: true,
            fade: false,
            minibuffer_rows: 15,
            minibuffer_reverse: true,
            autosave: true,
            agenda_plain_timestamps: true,
            capture_templates: crate::capture::default_templates(),
            capture_default: "t".into(),
            quick_capture_key: en_ext::default_quick_capture_key().into(),
            agenda_default: "a".into(),
            agenda_files: Vec::new(),
            agenda_exclude: Vec::new(),
            todo_saved_views: Vec::new(),
            follow_link_narrows: false,
            link_previews: true,
            link_preview_delay_ms: 400,
            which_key: true,
            which_key_delay_ms: 800,
            cursor_style: en_editor::CaretStyle::Bar,
            cursor_blink: en_editor::CaretBlink::Off,
            cursor_smooth: false,
            todo_faces: default_todo_faces(),
            todo_keywords: "TODO | DONE".into(),
            todo_log_done: "none".into(),
            todo_log_into_drawer: false,
            preset: en_ext::Preset::Emacs,
            motion: "system".into(),
            extra: Default::default(),
        }
    }
}

/// The `Defaults` the TODO settings describe. An invalid `todo_keywords` gives the stock defaults and the error text.
pub fn defaults_of(s: &Settings) -> (org_core::Defaults, Option<String>) {
    use org_core::{parse_todo_spec, Defaults, LogDone, LogSettings, SeqKind};
    let log = LogSettings {
        done: match s.todo_log_done.as_str() {
            "time" => LogDone::Time,
            "note" => LogDone::Note,
            _ => LogDone::None,
        },
        into_drawer: s.todo_log_into_drawer,
        reversed: true,
    };
    match parse_todo_spec(&s.todo_keywords, SeqKind::Sequence) {
        Ok(seq) => (Defaults { todo: vec![seq], log, ..Defaults::default() }, None),
        Err(e) => (Defaults { log, ..Defaults::default() }, Some(e)),
    }
}

/// The default `todo_faces`.
pub fn default_todo_faces() -> BTreeMap<String, String> {
    [("TODO", "red"), ("SELECT", "yellow"), ("WAITING", "magenta"), ("DONE", "gray"), ("CANCELED", "dark gray")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Written as `Preset::id`; an unknown or non-string value reads as Emacs.
mod preset_serde {
    use en_ext::Preset;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Preset, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(v.id())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Preset, D::Error> {
        let v = serde_json::Value::deserialize(d)?;
        Ok(v.as_str().and_then(Preset::from_id).unwrap_or_default())
    }
}

/// Written as the id; an unknown or non-string value reads as the default.
macro_rules! lenient_enum {
    ($m:ident, $t:ty) => {
        mod $m {
            use serde::{Deserialize, Deserializer, Serializer};

            pub fn serialize<S: Serializer>(v: &$t, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(v.id())
            }

            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<$t, D::Error> {
                let v = serde_json::Value::deserialize(d)?;
                Ok(v.as_str().and_then(<$t>::from_id).unwrap_or_default())
            }
        }
    };
}
lenient_enum!(caret_style_serde, en_editor::CaretStyle);
lenient_enum!(caret_blink_serde, en_editor::CaretBlink);
lenient_enum!(tab_fold_serde, org_view::TabFold);
lenient_enum!(refile_scope_serde, crate::settings::RefileScope);
lenient_enum!(sidebar_view_serde, crate::settings::SidebarView);

/// Which headings the refile picker lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RefileScope {
    /// The current file only.
    #[default]
    File,
    /// Every indexed file of the folder.
    Folder,
}

impl RefileScope {
    pub fn id(self) -> &'static str {
        match self {
            RefileScope::File => "file",
            RefileScope::Folder => "folder",
        }
    }

    pub fn from_id(s: &str) -> Option<RefileScope> {
        match s {
            "file" => Some(RefileScope::File),
            "folder" => Some(RefileScope::Folder),
            _ => None,
        }
    }
}

/// The `default_fold` setting's text.
pub fn fold_id(s: &Startup) -> String {
    fold::to_str(s)
}

pub(crate) fn fold_from_id(s: &str) -> Option<Startup> {
    fold::from_str(s)
}

mod fold {
    use super::Startup;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn to_str(s: &Startup) -> String {
        match s {
            Startup::Overview => "overview".into(),
            Startup::Content => "content".into(),
            Startup::ShowAll => "showall".into(),
            Startup::ShowEverything => "showeverything".into(),
            Startup::ShowLevels(n) => format!("show{n}levels"),
        }
    }

    pub fn from_str(s: &str) -> Option<Startup> {
        match s {
            "overview" => Some(Startup::Overview),
            "content" => Some(Startup::Content),
            "showall" => Some(Startup::ShowAll),
            "showeverything" => Some(Startup::ShowEverything),
            _ => s.strip_prefix("show")?.strip_suffix("levels")?.parse().ok().map(Startup::ShowLevels),
        }
    }

    pub fn serialize<S: Serializer>(v: &Startup, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&to_str(v))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Startup, D::Error> {
        let t = String::deserialize(d)?;
        from_str(&t).ok_or_else(|| serde::de::Error::custom(format!("bad default_fold {t:?}")))
    }
}

/// A text size made safe: clamped to `MIN..=MAX`; NaN and infinite fall back to the default.
pub fn clamp_text_size(v: f32) -> f32 {
    if v.is_nan() {
        DEFAULT_TEXT_SIZE
    } else {
        v.clamp(MIN_TEXT_SIZE, MAX_TEXT_SIZE)
    }
}

/// The old `"scheme"` setting becomes `"theme"` when the file has no `"theme"`; `"scheme"` itself stays.
fn migrate(mut v: serde_json::Value) -> serde_json::Value {
    if let Some(o) = v.as_object_mut() {
        if !o.contains_key("theme") {
            let t = match o.get("scheme").and_then(|s| s.as_str()) {
                Some("system") => Some("system"),
                Some("dark") => Some("doom-molokai"),
                Some("light") => Some("doom-one-light"),
                _ => None,
            };
            if let Some(t) = t {
                o.insert("theme".into(), t.into());
            }
        }
    }
    v
}

/// Missing or unreadable file gives the defaults.
pub fn load(data: &AppData) -> Settings {
    let mut s: Settings = data
        .read(FILE)
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .map(migrate)
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    s.sidebar_w = clamp_sidebar_w(s.sidebar_w);
    s.library_w = clamp_library_w(s.library_w);
    s.cards_w = clamp_cards_w(s.cards_w);
    if !LIBRARY_VIEW_SHOWN {
        s.sidebar_view = SidebarView::Tree;
    }
    s.text_size = clamp_text_size(s.text_size);
    s.minibuffer_rows = s.minibuffer_rows.clamp(5, 30);
    s
}

/// Re-reads `settings.json` first so keys written elsewhere survive; refuses (Err, file untouched)
/// when the file exists but does not parse.
pub fn save(data: &AppData, s: &Settings) -> std::io::Result<()> {
    let mut out = s.clone();
    if let Some(t) = data.read(FILE) {
        let disk: Settings = serde_json::from_str(&t).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{FILE} does not parse: {e}"))
        })?;
        for (k, v) in disk.extra {
            out.extra.entry(k).or_insert(v);
        }
    } else if data.dir.join(FILE).exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{FILE} is unreadable")));
    }
    let text = serde_json::to_string_pretty(&out).map_err(std::io::Error::other)?;
    data.write(FILE, &text)
}
