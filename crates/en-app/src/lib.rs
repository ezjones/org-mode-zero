//! Org Mode Zero app shell (plan 2).
/// The class of every window the app opens (`WM_CLASS` on X11, `app_id` on Wayland); the Linux desktop
/// entry's `StartupWMClass` names the same.
pub const APP_ID: &str = "orgzero";

pub mod agenda_actions;
pub mod agenda_day;
pub mod agenda_month;
pub mod agenda_week;
pub mod agenda_bulk;
pub mod agenda_todos;
pub mod agenda_view;
pub mod agenda_visual;
pub mod app_data;
pub mod archive_clock_ui;
pub mod commands;
pub mod assets;
pub mod date_prompt;
pub mod demo;
pub mod dock;
pub mod export_assets;
pub mod export_job;
pub mod export_preview;
pub mod export_preview_model;
pub mod export_run;
pub mod doom;
pub mod filter;
pub mod find_bar;
pub mod folder_styles;
pub mod icon_picker;
pub mod item_style;
pub mod library;
pub mod file_bar;
pub mod bar_motion;
pub mod file_move;
pub mod file_style;
pub mod fold_anim;
pub mod fold_motion;
pub mod sidebar_motion;
pub mod tab_motion;
pub mod list_motion;
pub mod fonts;
pub mod capture;
mod cards_view;
pub mod capture_motion;
pub mod capture_draft;
pub mod quick_capture;
pub mod quick_window;
pub mod capture_file;
pub mod collect_view;
pub mod completing;
pub mod embark;
pub mod mb_commands;
pub mod link_hover;
pub mod link_preview;
pub mod links;
pub mod menu_bar;
pub mod new_from_template;
pub mod mb_motion;
pub mod minibuffer;
pub mod motion;
pub mod nav;
pub mod open;
pub mod move_motion;
pub mod outline_move;
pub mod outline_pane;
pub mod pane_drag;
mod pane_motion;
pub mod panes;
pub mod paths;
pub mod properties;
pub mod refile_ui;
pub mod reveal;
pub mod reveal_motion;
pub mod saving;
pub mod search_overlay;
pub mod search_sources;
pub mod search_ui;
pub mod settings;
pub mod settings_page;
pub mod sidebar;
pub mod sidebar_drag;
pub mod sidebar_rows;
pub mod stats;
mod stats_view;
mod toolbar;
mod stats_watch;
pub mod status_ring;
pub mod tab_strip;
pub mod tag_prop_ui;
pub mod theme;
pub mod timing;
pub mod title_bar;
pub mod todo_select;
pub mod todo_ui;
pub mod user_templates;
pub mod view_memory;
pub mod which_key;
pub mod zen;
pub mod workspace;
pub use workspace::{bind_keys, parse_args, Args, Workspace};
use gpui_kit::*;

/// gpui-kit setup, fonts and theme. Settings come from the app data folder; defaults if unreadable.
pub fn init(cx: &mut App) {
    gpui_kit::init(cx);
    fonts::register(cx);
    let settings = dirs::data_local_dir()
        .and_then(|d| app_data::AppData::new(app_data::default_dir(&d).0, &[]).ok())
        .map(|d| settings::load(&d))
        .unwrap_or_default();
    let t = theme::resolve(&settings, theme::os_dark_of(cx.window_appearance()));
    theme::install(cx, t, &settings);
}

/// The placeholder window content (replaced by the workspace in Task 9a).
pub struct EmptyRoot;

impl Render for EmptyRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}
