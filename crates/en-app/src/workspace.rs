//! The window's content: file-tree sidebar, one editor, a status line. Read-only (plan 2).
use crate::app_data::AppData;
use crate::bar_motion::Slot;
use crate::doom;
use crate::dock::{Skin, TabContent, TabPanel};
use crate::settings_page::{Section, SettingsPage};
use crate::filter::{self, Filter};
use crate::fold_anim;
use crate::sidebar::{self, RowCtx, SidebarAnim, ROW_H};
use crate::sidebar_rows::{self, Counts, Open, Row, RowKind};
use crate::library::{self, LibRow, Place as LibPlace};
use crate::settings::SidebarView;
use crate::properties::panel_info;
use crate::nav::{History, Place};
use crate::open::{read_document, OpenError, Opened};
use crate::settings::{self, Settings};
use crate::view_memory;
use crate::zen;
use en_ext::Preset;
use crate::theme;
use en_editor::{EditorEvent, OrgEditor};
use gpui_kit::component::dock::{
    panel_handle, DockArea, DockEvent, DockPlacement, InsertTarget, NodeId, PaneRef, PanelId,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use org_core::Defaults;
use org_index::{Index, IndexOptions};
use org_view::DisplayOptions;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;
use std::path::{Path, PathBuf};

actions!(
    app,
    [
        #[action(name = "toggle_properties")]
        ToggleProperties,
        #[action(name = "toggle_stats")]
        ToggleStats,
        #[action(name = "close_tab")]
        CloseTab,
        #[action(name = "next_tab")]
        NextTab,
        #[action(name = "prev_tab")]
        PrevTab,
        #[action(name = "clear_filter")]
        ClearFilter,
        #[action(name = "toggle_markup")]
        ToggleMarkup,
        #[action(name = "back")]
        Back,
        #[action(name = "forward")]
        Forward,
        #[action(name = "toggle_zen")]
        ToggleZen,
        #[action(name = "leave_zen")]
        LeaveZen,
        #[action(name = "open_file")]
        OpenFile,
        #[action(name = "open_folder")]
        OpenFolder,
    ]
);

/// What a path dialog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    /// One or more files.
    Files,
    /// One folder.
    Folder,
}

/// The dialog seam: asks for paths; the task resolves to `None` when cancelled.
pub type PathPrompt = Rc<dyn Fn(PromptKind, &mut App) -> Task<Option<Vec<PathBuf>>>>;

/// Binds every preset's rows (`commands::bind_all`), then the editor's own (`en_editor::bind_keys`).
pub fn bind_keys(cx: &mut App) {
    crate::commands::bind_all(cx);
    en_editor::bind_keys(cx);
}

/// Where a jump lands in its file: a heading (by its offset in the index) or a raw point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JumpTo {
    Heading(usize),
    Point(usize),
    /// A `::search` option of a `file:` link, run by `org_core::find_search` on the opened document.
    Search(String),
    /// A `::12` option of a `file:` link: the start of that (1-based) line, the last line if the file is shorter.
    Line(usize),
    /// A `file:` link with no option: open the file, leave its point, focus the editor.
    Open,
}

/// Command line: `en-app [--root DIR] [--data-dir DIR] [--timing FILE] [--demo-script FILE] [FILE…]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Args {
    pub root: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub files: Vec<PathBuf>,
    /// `--timing FILE`: open FILE, print one timing line, exit.
    pub timing: Option<PathBuf>,
    /// `--demo-script FILE` (dev only): run the script's steps in the window; autosave is off and nothing saves.
    pub demo_script: Option<PathBuf>,
    /// The home folder `~/` stands for in path prompts (tests set it; default: the user's home).
    pub home: Option<PathBuf>,
    /// Watch the root for changes made by other programs (`parse_args` sets it; tests leave it off).
    pub watch: bool,
}

pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut out = Args { watch: true, ..Args::default() };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--root" => out.root = Some(it.next().ok_or("--root needs a folder")?.into()),
            "--data-dir" => out.data_dir = Some(it.next().ok_or("--data-dir needs a folder")?.into()),
            "--timing" => out.timing = Some(it.next().ok_or("--timing needs a file")?.into()),
            "--demo-script" => out.demo_script = Some(it.next().ok_or("--demo-script needs a file")?.into()),
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            _ => out.files.push(a.into()),
        }
    }
    Ok(out)
}

/// `file_entry` and the file's agenda snapshot, built together on the background executor.
pub(crate) fn entry_with_source(
    rel: &Path,
    text: &str,
    size: u64,
    mtime: (u64, u32),
    defaults: &Defaults,
    plain_stamps: bool,
) -> (org_index::FileEntry, Arc<org_index::SourceFile>) {
    let entry = org_index::file_entry(rel, text, size, mtime, defaults, plain_stamps);
    let source = Arc::new(org_index::SourceFile::from_entry(&entry));
    (entry, source)
}

/// A file's title for search: its `#+TITLE`, else the file stem.
pub(crate) fn file_title(f: &org_index::FileEntry) -> String {
    f.title.clone().unwrap_or_else(|| f.rel_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())
}

/// Which column a width drag is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizeHandle {
    /// The tree sidebar.
    Sidebar,
    Library,
    Cards,
}

/// The open sidebar context menu.
struct RowMenu {
    popup: Entity<gpui_kit::component::menu::PopupMenu>,
    /// Taken when the menu opens: closing runs inside the popup's update, so it must not read the popup.
    focus: FocusHandle,
    _sub: Subscription,
    labels: Vec<String>,
    path: PathBuf,
    pos: Point<Pixels>,
    /// The row's colour dots: `None` when the menu has none, else the marked swatch (`None`: no colour or a hex).
    swatch: Option<Option<crate::item_style::Swatch>>,
}

pub struct Workspace {
    pub(crate) settings: Settings,
    /// The link hover card (`link_hover.rs`).
    pub(crate) hover: crate::link_hover::HoverState,
    /// A sidebar width drag in flight: (width, mouse x) when it began.
    resizing: Option<(ResizeHandle, f32, f32)>,
    /// The cards view's library rows, selected place and that place's files (relative); filled in that view only.
    library: Vec<LibRow>,
    library_place: LibPlace,
    place_files: Vec<PathBuf>,
    /// Settings saves made by the sidebar resize (a drag saves once, on mouse-up).
    resize_saves: usize,
    /// Zen: the chrome is hidden and the window full screen.
    zen: bool,
    /// The toolbar's Preview menu is open, and the overdue count cached per agenda snapshot and day (`toolbar.rs`).
    pub(crate) toolbar_menu: bool,
    pub(crate) overdue_cache: std::cell::Cell<Option<((usize, org_core::Date), usize)>>,
    /// The overdue count the toolbar last drew, and whether it has changed since the first one (the badge pops then).
    pub(crate) overdue_drawn: std::cell::Cell<Option<(usize, bool)>>,
    /// Zen put the window into full screen (so leaving puts it back).
    zen_owns_fs: bool,
    /// The hint is on screen: cleared `zen::HINT_MS` after entering.
    zen_hint: bool,
    zen_serial: usize,
    /// Read by the dock's tab strip.
    zen_flag: Rc<Cell<bool>>,
    pub(crate) root: PathBuf,
    /// What `~/` expands to in the find-file and open-folder prompts.
    home: PathBuf,
    /// Minibuffer and file history, saved in `minibuffer-history.json`.
    histories: en_search::sort::Histories,
    pub(crate) data: Option<AppData>,
    /// The app data folder asked for; `data` is `None` when it sits inside the root.
    data_dir: Option<PathBuf>,
    /// Bumped by every index start; a result from an older start is dropped.
    pub(crate) index_gen: usize,
    prompt: PathPrompt,
    /// The one export run and its save dialog (`export_run.rs`).
    pub(crate) export: crate::export_run::ExportFlow,
    /// The buffers of open samples and the template each is the sample of (`new_from_template.rs`).
    pub(crate) samples: Vec<(WeakEntity<en_editor::Buffer>, String)>,
    /// Remembered fold states; recorded and saved when a tab or the window closes.
    pub(crate) memory: view_memory::Memory,
    pub(crate) index: Option<Index>,
    /// The agenda's read-only snapshot of `index`: rebuilt with it, one file swapped where an entry lands.
    pub(crate) agenda: org_index::AgendaSource,
    /// Agenda builds started, and how many of them ran on the background executor (`agenda_view.rs`).
    pub(crate) agenda_builds: usize,
    pub(crate) agenda_bg_builds: usize,
    /// Test seam: while set, finished agenda builds are not installed (the answer is still in flight).
    pub(crate) agenda_hold: bool,
    /// The capture panel's phase, template and editor (`capture.rs`).
    pub(crate) capture: crate::capture::CaptureState,
    pub(crate) capture_motion: crate::capture_motion::CaptureMotion,
    /// Icons and colours of folders, from app data.
    pub(crate) folder_styles: crate::folder_styles::FolderStyles,
    index_status: String,
    /// The search corpus of the current root; `None` until its first build finishes.
    pub(crate) corpus: Option<Arc<en_search::text::Corpus>>,
    pub(crate) corpus_status: String,
    /// The open Telescope overlay.
    pub(crate) search: Option<Entity<crate::search_overlay::SearchOverlay>>,
    pub(crate) search_serial: usize,
    /// What had focus before the overlay opened.
    pub(crate) search_prior: Option<FocusHandle>,
    /// Status set by the last opened file (a bad file, a failed read); overrides the index status.
    file_note: Option<String>,
    /// Bar text of each open lossy file, by full path.
    lossy: BTreeMap<PathBuf, String>,
    /// What each open file is believed to be on disk, and where its save stands (`saving.rs`).
    pub(crate) files: BTreeMap<PathBuf, crate::saving::FileState>,
    /// The active tab's bar (`lossy` entry), set by `sync_active`.
    lossy_bar: Option<String>,
    /// Keys of the open sidebar rows.
    pub(crate) open: Open,
    pub(crate) rows: Vec<Row>,
    /// The heading row being dragged in the sidebar, and where its drop would land.
    pub(crate) drag: Option<crate::sidebar::DragState>,
    /// Escape cancelled the drag, but GPUI's own drag runs until release: no hover restarts it and the drop does nothing.
    pub(crate) drag_escaped: bool,
    /// A heading being carried between panes.
    pub(crate) pane_drag: Option<crate::pane_drag::PaneDrag>,
    pub(crate) side_motion: crate::sidebar_motion::SideMotion,
    /// Shared with the dock's skin; paint only.
    pub(crate) tab_motion: crate::tab_motion::TabMotion,
    pub(crate) pane_bounds: crate::dock::PaneBounds,
    /// `file:` links left pointing at the old place of the file moved last (`list-links-to-moved-file`).
    pub(crate) moved_links: Vec<crate::file_move::LinkHit>,
    list: ListState,
    /// False until the first index load: that one `reset`s the list, later changes `splice` it.
    list_loaded: bool,
    selected: Option<usize>,
    /// What `selected` was last worked out for: the file, the offset of the heading holding the caret (as the
    /// index has it) and `rows_gen`.
    selected_for: Option<(PathBuf, Option<usize>, u64)>,
    /// Counts the changes of `rows`.
    rows_gen: u64,
    /// Running fold tweens and their clock.
    anim: SidebarAnim,
    /// The file (relative) a heading just moved in, until its sidebar rows change.
    moved_rows: Option<(PathBuf, std::time::Instant)>,
    filter_input: Entity<InputState>,
    chips_on: BTreeSet<String>,
    chip_list: Vec<crate::filter::Chip>,
    /// A heading jump waiting for its file's editor: (full path, heading offset in the index, narrow to it).
    jump: Option<(PathBuf, JumpTo, bool)>,
    /// With a pending heading jump: the outline path the heading must have (an agenda row's), checked at landing.
    jump_olpath: Option<(PathBuf, Vec<String>)>,
    history: History,
    /// Files that will open into a tab without a visit of their own (back/forward, a heading click records its own).
    no_visit: BTreeSet<PathBuf>,
    /// A file being read for the other pane, and the tab that asked (`show_in_other_pane`).
    pub(crate) other_after: Option<(PathBuf, Option<EntityId>)>,
    /// The active tab's editor.
    editor: Option<Entity<OrgEditor>>,
    /// The editor `editor_sub` listens to.
    sub_of: Option<EntityId>,
    /// Per-file edit counter for the autosave idle timer: only the latest edit's timer acts.
    pub(crate) idle: std::collections::HashMap<PathBuf, u64>,
    /// Per file, the newest live agenda timer; and the live refreshes run so far.
    pub(crate) live_ticks: std::collections::HashMap<PathBuf, u64>,
    pub(crate) live_refreshes: usize,
    /// The editor version each open file's index entry was built from (absent: the entry may differ from the buffer).
    pub(crate) indexed_version: BTreeMap<PathBuf, u64>,
    /// A quit or tab-close flow is running (its prompts are up or its saves in flight).
    pub(crate) quitting: bool,
    /// Follows the active editor's point and view changes, to redraw the panels and move the selected row.
    editor_sub: Option<Subscription>,
    /// Writing stats of each tab's editor that has been active (`stats_watch.rs`).
    pub(crate) stats: crate::stats_watch::Watches,
    startup_files: Vec<PathBuf>,
    /// Set when the app data folder could not be renamed to its new name; shown once at start.
    data_note: Option<String>,
    pub(crate) dock: Entity<DockArea>,
    /// Every tab panel made, open order (closed ones are pruned by `sync_active`).
    pub(crate) panels: Vec<Entity<TabPanel>>,
    pub(crate) focused: Option<EntityId>,
    /// The panels that have had focus, the latest last (`view_for`).
    pub(crate) focus_order: Vec<EntityId>,
    /// The panes under a scrim, shared with the dock's skin.
    pub(crate) dimmed: crate::dock::Dimmed,
    pub(crate) pane_motion: crate::pane_motion::PaneMotion,
    /// The panes and the focused one as of the last `sync_panes`.
    pub(crate) panes_seen: Vec<u64>,
    pub(crate) pane_focus: Option<u64>,
    /// Several layout steps are under way: their pane events wait for the end.
    pub(crate) panes_hold: bool,
    /// Files being read right now, so a second open of the same file makes no second tab.
    pub(crate) pending: BTreeSet<PathBuf>,
    /// Closed files with a door write in flight (one per path): a second write is refused until the first lands.
    pub(crate) door_writes: BTreeSet<PathBuf>,
    pub(crate) palette: Rc<Cell<theme::Palette>>,
    /// The theme drawn now (a preview differs from the stored choice).
    shown: &'static doom::DoomTheme,
    os_dark: bool,
    pub(crate) focus: FocusHandle,
    sidebar_btn_focus: FocusHandle,
    /// The which-key panel (hints after a prefix key).
    pub(crate) wk: crate::which_key::WhichKey,
    /// The echo area: one line, cleared by the next keystroke.
    pub(crate) echo: Option<SharedString>,
    /// Counts messages, so the same line said again is a new toast.
    pub(crate) echo_serial: u64,
    /// The quick-capture window, its toast and the global key (`quick_window.rs`).
    pub(crate) quick: crate::quick_window::QuickState,
    pub(crate) bar_motion: crate::bar_motion::BarMotion,
    /// The clock `CLOSED:` and log lines read (tests replace it).
    clock: Rc<dyn Fn() -> org_core::Stamp>,
    /// The open minibuffers, outermost first, each with what had focus before it opened.
    minibuffers: Vec<(Entity<crate::minibuffer::Minibuffer>, Option<FocusHandle>)>,
    /// Motion: the next minibuffer's serial, the panel still painting its closing fade and flash, and
    /// the count that tells a stale close timer from the current one.
    mb_serial: usize,
    closing_mb: Option<Entity<crate::minibuffer::Minibuffer>>,
    closing_gen: usize,
    /// The open find bar, a sibling of the editor element.
    find: Option<Entity<crate::find_bar::FindBar>>,
    /// The last query a find bar closed with.
    last_find: String,
    /// The TODO fast-selection popup (Task 18b), a sibling of the editor element.
    todo_select: Option<Entity<crate::todo_select::TodoSelect>>,
    /// This workspace's window, for work that starts where only a `Context` is at hand.
    win: AnyWindowHandle,
    /// Escape was pressed: the next key is a Meta key (Emacs preset).
    meta_armed: bool,
    /// The open menu.
    menu: Option<en_ext::Menu>,
    /// The popup drawn for `menu`, with its dismiss subscription.
    menu_popup: Option<(Entity<gpui_kit::component::menu::PopupMenu>, Subscription)>,
    /// The sidebar row's context menu: its popup, dismiss subscription, labels and the row's full path.
    row_menu: Option<RowMenu>,
    /// The icon and colour picker: its entity, dismiss subscription and position.
    pub(crate) style_picker: Option<(Entity<crate::icon_picker::IconPicker>, Subscription, Point<Pixels>)>,
    pub(crate) style_pos: Point<Pixels>,
    /// Lone-Alt detector for the Windows preset.
    alt_tap: crate::menu_bar::AltTap,
    /// describe-key is armed: the strokes collected so far (space separated, registry notation).
    pub(crate) describe: Option<String>,
    _subs: Vec<Subscription>,
    /// Watch the root for outside changes once the index has loaded.
    watch: bool,
    /// A `--demo-script` run: nothing saves (`save_file` refuses).
    pub(crate) demo: bool,
    watcher: Option<org_index::watch::Watcher>,
    /// True when `Watcher::start` failed for the current root.
    watcher_failed: bool,
    /// True while a background stale-folder refresh is running.
    folder_refreshing: bool,
    /// A manual `file::refresh_folder` was requested while a refresh was already in flight.
    folder_refresh_queued: bool,
    /// When the last focus-triggered folder refresh ran (debounces rapid focus churn).
    last_focus_refresh: Option<std::time::Instant>,
}

/// The native dialog.
fn real_prompt() -> PathPrompt {
    Rc::new(|kind, cx| {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: kind == PromptKind::Files,
            directories: kind == PromptKind::Folder,
            multiple: kind == PromptKind::Files,
            prompt: None,
        });
        cx.spawn(async move |_| rx.await.ok().and_then(|r| r.ok()).flatten())
    })
}

impl Workspace {
    /// Sets or clears the "Not UTF-8" bar text of the tab at `path`.
    pub(crate) fn set_lossy_bar(&mut self, path: &Path, bar: Option<String>) {
        match bar {
            Some(b) => {
                self.lossy.insert(path.to_path_buf(), b);
            }
            None => {
                self.lossy.remove(path);
            }
        }
    }

    /// Builds the workspace for a window and starts the background index and the CLI files.
    pub fn build(args: Args, window: &mut Window, cx: &mut App) -> Entity<Workspace> {
        let ws = cx.new(|cx| Workspace::new(args, window, cx));
        ws.update(cx, |w, cx| w.start(window, cx));
        let main = window.window_handle();
        ws.update(cx, |w, _| w.quick.main = Some(main));
        // Once a minute the cards' "Last 7 days" place is re-checked against the clock (#407); no frame unless it changed.
        let weak = ws.downgrade();
        cx.spawn(async move |cx| loop {
            cx.background_executor().timer(std::time::Duration::from_secs(60)).await; // gate: allowed (a clock check, not motion)
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            if weak.update(cx, |w, cx| w.tick_library(now, cx)).is_err() {
                return;
            }
        })
        .detach();
        let weak = ws.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            // Dirty tabs: the saves and prompts cannot be waited for here, so the flow closes the window itself.
            weak.update(cx, |w, cx| w.quit_or_close(crate::saving::Finish::Window, window, cx)).unwrap_or(true)
        });
        ws
    }

    fn new(args: Args, window: &mut Window, cx: &mut Context<Self>) -> Workspace {
        let mut data_note = None;
        let dir = args.data_dir.clone().or_else(|| {
            dirs::data_local_dir().map(|d| {
                let (dir, note) = crate::app_data::default_dir(&d);
                data_note = note;
                dir
            })
        });
        let mut settings = dir
            .clone()
            .and_then(|d| AppData::new(d, &[]).ok())
            .map(|d| settings::load(&d))
            .unwrap_or_default();
        let demo = args.demo_script.is_some();
        if demo {
            settings.autosave = false;
        }
        crate::motion::Motion::install(cx, settings.motion_setting());
        crate::motion::Motion::poll_os(cx); // the OS switch, read off the UI thread
        let root = args.root.clone().unwrap_or_else(|| settings.root.clone());
        // Re-check now that the root is known: the data dir may not sit inside it.
        let dir_for_data = dir.clone();
        let data = dir.and_then(|d| AppData::new(d, &[root.as_path()]).ok());
        let folder_styles = data
            .as_ref()
            .and_then(|d| d.read(crate::folder_styles::FOLDER_STYLES_FILE))
            .map(|t| crate::folder_styles::FolderStyles::from_json(&t))
            .unwrap_or_default();
        let os_dark = theme::os_dark_of(window.appearance());
        let shown = theme::resolve(&settings, os_dark);
        // `init` themed the kit from the default data folder's settings and the app's appearance; this window's
        // settings (`--data-dir`) and appearance are what is drawn, so the kit follows them.
        theme::install(cx, shown, &settings);
        let palette = Rc::new(Cell::new(theme::with_fonts(theme::palette_of(shown), &settings)));
        let zen_flag = Rc::new(Cell::new(false));
        let tab_motion = crate::tab_motion::TabMotion::default();
        let pane_bounds = crate::dock::PaneBounds::default();
        let dimmed = crate::dock::Dimmed::default();
        let pane_motion = crate::pane_motion::PaneMotion::default();
        let skin = Rc::new(Skin { palette: palette.clone(), zen: zen_flag.clone(), ws: cx.weak_entity(), motion: tab_motion.clone(), bounds: pane_bounds.clone(), dimmed: dimmed.clone(), fades: pane_motion.fades.clone() });
        let dock = cx.new(|cx| DockArea::new("main", Some(1), window, cx).with_renderer(skin));
        let filter_input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter").clean_on_escape());
        let weak = cx.entity().downgrade();
        let this_window = window.window_handle();
        let mut subs = vec![
            cx.subscribe_in(&filter_input, window, |w, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    w.rebuild_rows(cx);
                    cx.notify();
                }
            }),
            cx.observe(&dock, |_, _, cx| cx.notify()),
            cx.subscribe(&dock, |w, _, _: &DockEvent, cx| {
                w.sync_panes(cx); // a tab dragged to another pane
                cx.notify()
            }),
        ];
        // The one motion subscriber: the surfaces with workspace state first-hand, the rest through `dispatch`.
        subs.push(cx.subscribe(&cx.entity(), |w, _, ev: &en_editor::MotionEvent, cx| {
            crate::motion::events::dispatch(ev, cx);
            w.capture_motion_event(ev, cx);
            w.pane_motion_event(ev, cx);
            w.agenda_motion_event(ev, cx);
            w.sidebar_moved(ev, cx); // a move in a closed file
        }));
        subs.push(cx.observe_window_appearance(window, |w, window, cx| {
            w.appearance_changed(theme::os_dark_of(window.appearance()), cx)
        }));
        subs.push(cx.observe_window_activation(window, |w, window, cx| {
            let active = window.is_window_active();
            for p in w.panels.clone() {
                let Some(ed) = p.read(cx).editor().cloned() else { continue };
                ed.update(cx, |e, cx| e.set_window_active(active, cx));
            }
            if window.is_window_active() {
                crate::motion::Motion::poll_os(cx);
                for p in w.buffer_paths(cx) {
                    w.check_file(&p, false, cx);
                    w.check_lock(&p, cx);
                }
                w.refresh_stale_on_focus(cx);
            } else {
                w.save_reader_places(&w.panels, cx);
                if w.settings.autosave {
                    for p in w.buffer_paths(cx) {
                        w.save_file(&p, crate::saving::Why::Blur, cx).detach();
                    }
                }
            }
        }));
        subs.push(cx.observe_pending_input(window, |w, window, cx| w.pending_input_changed(window, cx)));
        subs.push(cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != this_window {
                return;
            }
            weak.update(cx, |w, cx| w.on_keystroke(event, window, cx)).ok();
        }));
        Workspace {
            dock,
            dimmed,
            pane_motion,
            panes_seen: Vec::new(),
            pane_focus: None,
            panes_hold: false,
            panels: Vec::new(),
            focused: None,
            focus_order: Vec::new(),
            pending: BTreeSet::new(),
            door_writes: BTreeSet::new(),
            palette,
            shown,
            os_dark,
            focus: cx.focus_handle(),
            sidebar_btn_focus: cx.focus_handle(),
            echo: None,
            echo_serial: 0,
            quick: Default::default(),
            bar_motion: Default::default(),
            wk: Default::default(),
            clock: Rc::new(crate::todo_ui::now),
            minibuffers: Vec::new(),
            mb_serial: 0,
            closing_mb: None,
            closing_gen: 0,
            find: None,
            last_find: String::new(),
            todo_select: None,
            win: this_window,
            meta_armed: false,
            menu: None,
            menu_popup: None,
            row_menu: None,
            style_picker: None,
            style_pos: point(px(240.), px(80.)),
            alt_tap: Default::default(),
            describe: None,
            _subs: subs,
            watch: args.watch,
            demo,
            watcher: None,
            watcher_failed: false,
            folder_refreshing: false,
            folder_refresh_queued: false,
            last_focus_refresh: None,
            settings,
            hover: Default::default(),
            resizing: None,
            library: Vec::new(),
            library_place: LibPlace::All,
            place_files: Vec::new(),
            resize_saves: 0,
            zen: false,
            toolbar_menu: false,
            overdue_cache: std::cell::Cell::new(None),
            overdue_drawn: std::cell::Cell::new(None),
            zen_owns_fs: false,
            zen_hint: false,
            zen_serial: 0,
            zen_flag,
            root,
            home: args.home.clone().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("/")),
            histories: data
                .as_ref()
                .and_then(|d| d.read(crate::app_data::HISTORY_FILE))
                .map(|t| en_search::sort::Histories::from_json(&t))
                .unwrap_or_default(),
            data_dir: dir_for_data,
            index_gen: 0,
            agenda: org_index::AgendaSource::default(),
            agenda_builds: 0,
            agenda_bg_builds: 0,
            agenda_hold: false,
            capture: Default::default(),
            capture_motion: Default::default(),
            side_motion: Default::default(),
            tab_motion,
            pane_bounds,
            corpus: None,
            corpus_status: String::new(),
            search: None,
            search_serial: 0,
            search_prior: None,
            prompt: real_prompt(),
            export: Default::default(),
            samples: Vec::new(),
            memory: data.as_ref().map(view_memory::load).unwrap_or_default(),
            data,
            index: None,
            folder_styles,
            index_status: "Indexing…".into(),
            file_note: None,
            lossy: BTreeMap::new(),
            files: BTreeMap::new(),
            lossy_bar: None,
            open: Open::new(),
            rows: Vec::new(),
            drag: None,
            drag_escaped: false,
            pane_drag: None,
            moved_links: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            list_loaded: false,
            selected: None,
            selected_for: None,
            rows_gen: 0,
            anim: SidebarAnim::new(cx.background_executor().now()),
            moved_rows: None,
            filter_input,
            chips_on: BTreeSet::new(),
            chip_list: Vec::new(),
            jump: None,
            jump_olpath: None,
            history: History::default(),
            no_visit: BTreeSet::new(),
            other_after: None,
            editor: None,
            sub_of: None,
            idle: Default::default(),
            live_ticks: Default::default(),
            live_refreshes: 0,
            indexed_version: BTreeMap::new(),
            quitting: false,
            editor_sub: None,
            stats: Default::default(),
            startup_files: args.files,
            data_note,
        }
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_index(cx);
        if let Some(n) = self.data_note.take() {
            self.message(n, cx);
        }
        if let Some(e) = settings::defaults_of(&self.settings).1 {
            self.message(format!("todo_keywords: {e}"), cx);
        }
        for f in std::mem::take(&mut self.startup_files) {
            self.open_file(&f, window, cx);
        }
        self.draft_offer_start(window, cx);
    }

    /// Opens the index of the current root off the UI thread, then saves the cache on the same task.
    fn start_index(&mut self, cx: &mut Context<Self>) {
        self.index_gen += 1;
        let ticket = self.index_gen;
        let defaults = self.defaults();
        // The cache does not record the defaults its entries were parsed with, so custom ones skip it.
        let custom = defaults != Defaults::default();
        let opts = IndexOptions {
            root: self.root.clone(),
            cache_dir: self.data.as_ref().filter(|_| !custom).map(|d| d.dir.clone()),
            defaults,
            plain_stamps: self.settings.agenda_plain_timestamps,
        };
        let task = cx.background_spawn(async move {
            if !opts.root.is_dir() {
                return Err(format!("Folder not found: {}", opts.root.display()));
            }
            let (index, _stats) = Index::open(&opts).map_err(|e| format!("Index failed: {e}"))?;
            let _ = index.save_cache();
            let source = org_index::AgendaSource::build(&index);
            Ok((index, source))
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            this.update(cx, |w, cx| if w.index_gen == ticket { w.index_built(r, cx) }).ok();
        })
        .detach();
    }

    /// The index and its agenda snapshot, both built off the UI thread.
    fn index_built(&mut self, r: Result<(Index, org_index::AgendaSource), String>, cx: &mut Context<Self>) {
        self.index_landed(r.map(|(i, s)| (i, Some(s))), cx);
    }

    pub fn index_done(&mut self, r: Result<Index, String>, cx: &mut Context<Self>) {
        self.index_landed(r.map(|i| (i, None)), cx);
    }

    fn index_landed(&mut self, r: Result<(Index, Option<org_index::AgendaSource>), String>, cx: &mut Context<Self>) {
        match r {
            Ok((index, source)) => {
                // `index_done` (tests, no snapshot yet) builds it here.
                self.agenda = source.unwrap_or_else(|| org_index::AgendaSource::build(&index));
                self.index_status = match index.files.len() {
                    0 => "No Org files in this folder".to_string(),
                    1 => "1 file".to_string(),
                    n => format!("{n} files"),
                };
                let saved: Open = self.settings.sidebar_open.iter().cloned().collect();
                self.open = sidebar_rows::prune(&saved, &index);
                self.chip_list = filter::chips(&index, &self.defaults());
                self.chips_on.retain(|k| self.chip_list.iter().any(|c| &c.keyword == k));
                let files: Vec<(PathBuf, String)> = index
                    .files
                    .values()
                    .map(|f| (f.rel_path.clone(), file_title(f)))
                    .collect();
                self.index = Some(index);
                // Every entry now comes from disk, open dirty files included: none matches its buffer until
                // `refresh_from_buffer` lands.
                self.indexed_version.clear();
                for path in self.buffer_paths(cx) {
                    self.refresh_from_buffer(&path, cx);
                }
                self.rebuild_rows(cx);
                self.refresh_search(cx);
                self.start_corpus(files, cx);
                self.start_watcher(cx);
            }
            Err(msg) => {
                self.index_status = msg;
                self.corpus_status.clear();
            }
        }
        cx.notify();
    }

    /// Starts the root watcher (once per index start) and forwards its events to `file_changed` on the main thread.
    /// The receiver is a blocking `std::sync::mpsc` one, so a foreground task polls it with `try_recv`.
    fn start_watcher(&mut self, cx: &mut Context<Self>) {
        self.watcher = None;
        self.watcher_failed = false;
        if !self.watch {
            return;
        }
        let (watcher, rx) = match org_index::watch::Watcher::start(&self.root) {
            Ok(w) => w,
            Err(_) => {
                self.watcher_failed = true;
                self.message("File watcher unavailable; use Refresh Folder to reload external changes", cx);
                return;
            }
        };
        self.watcher = Some(watcher);
        let ticket = self.index_gen;
        cx.spawn(async move |this, cx| loop {
            let mut got = Vec::new();
            loop {
                match rx.try_recv() {
                    Ok(rel) => got.push(rel),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
                }
            }
            let alive = this
                .update(cx, |w, cx| {
                    if w.index_gen != ticket {
                        return false;
                    }
                    got.sort();
                    got.dedup();
                    for rel in &got {
                        w.file_changed(rel, cx);
                    }
                    true
                })
                .unwrap_or(false);
            if !alive {
                return;
            }
            cx.background_executor().timer(std::time::Duration::from_millis(150)).await; // gate: allowed (a retry timer, not motion)
        })
        .detach();
    }

    /// True when the OS file watcher could not be started for the current root.
    pub fn watcher_failed(&self) -> bool {
        self.watcher_failed
    }

    /// Reads the indexed files into a search corpus on the background executor; a root switch drops the result.
    fn start_corpus(&mut self, files: Vec<(PathBuf, String)>, cx: &mut Context<Self>) {
        let ticket = self.index_gen;
        let root = self.root.clone();
        self.corpus_status = "Reading files for search\u{2026}".into();
        let task = cx.background_spawn(async move { en_search::load::build(&root, &files).0 });
        cx.spawn(async move |this, cx| {
            let corpus = task.await;
            this.update(cx, |w, cx| w.corpus_done(ticket, Arc::new(corpus), cx)).ok();
        })
        .detach();
    }

    /// Stores a finished corpus build when `ticket` is still the current index start; an older one is ignored.
    pub fn corpus_done(&mut self, ticket: usize, corpus: Arc<en_search::text::Corpus>, cx: &mut Context<Self>) {
        if ticket != self.index_gen {
            return;
        }
        self.corpus_status = format!("Search: {} files", corpus.len());
        self.corpus = Some(corpus.clone());
        self.search_corpus_ready(corpus, cx);
        cx.notify();
    }

    /// Updates `index_status` and sidebar TODO chips from the current `self.index`.
    pub(crate) fn sync_index_meta(&mut self) {
        let Some(index) = &self.index else { return };
        self.index_status = match index.files.len() {
            0 => "No Org files in this folder".to_string(),
            1 => "1 file".to_string(),
            n => format!("{n} files"),
        };
        self.chip_list = filter::chips(index, &self.defaults());
        self.chips_on.retain(|k| self.chip_list.iter().any(|c| &c.keyword == k));
    }

    /// Removes `rel` from `self.index`, `self.agenda`, and `self.corpus` without touching the disk.
    /// Returns true if an indexed entry was removed.
    fn apply_index_remove(&mut self, rel: &Path, skipped: Option<org_index::Skipped>) -> bool {
        let defaults = self.defaults();
        let plain = self.plain_stamps();
        let Some(index) = self.index.as_mut() else { return false };
        let existed = index.files.contains_key(rel);
        let had_ids = index
            .files
            .get(rel)
            .is_some_and(|f| f.file_id.is_some() || f.headings.iter().any(|h| h.id.is_some()));
        if had_ids {
            // Rebuilds `:ID:` tables cleanly without any filesystem access on the UI thread.
            index.set_entry(org_index::file_entry(rel, "", 0, (0, 0), &defaults, plain));
        }
        index.files.remove(rel);
        match skipped {
            Some(why) => {
                index.skipped.insert(rel.to_path_buf(), why);
            }
            None => {
                index.skipped.remove(rel);
            }
        }
        self.agenda = self.agenda.without(rel);
        if let Some(corpus) = self.corpus.as_mut() {
            Arc::make_mut(corpus).remove_file(rel); // gate: allowed (in-memory Corpus::remove_file, no fs)
        }
        existed
    }

    /// Removes `rel` from the index, agenda, corpus, sidebar, and open search overlay.
    pub(crate) fn remove_from_index(&mut self, rel: &Path, skipped: Option<org_index::Skipped>, cx: &mut Context<Self>) {
        let had_skip = self.index.as_ref().is_some_and(|ix| ix.skipped.contains_key(rel));
        let removed = self.apply_index_remove(rel, skipped.clone());
        if !removed && !had_skip && skipped.is_none() {
            return;
        }
        if let Some(index) = &self.index {
            self.open = sidebar_rows::prune(&self.open, index);
        }
        if let Some(corpus) = &self.corpus {
            self.corpus_status = format!("Search: {} files", corpus.len());
        }
        self.sync_index_meta();
        self.rebuild_rows(cx);
        self.refresh_search(cx);
        cx.notify();
    }

    /// A file under the root changed on disk (or was created/removed): checks any open tab, then re-reads and
    /// re-indexes the file off the UI thread so index, sidebar, headings/IDs, corpus, search, and agenda all stay
    /// in sync. Dirty open tabs keep their live buffer-derived index entry.
    pub fn file_changed(&mut self, rel: &Path, cx: &mut Context<Self>) {
        let full = self.root.join(rel);
        if self.files.get(&full).is_some_and(|st| st.moving) {
            return;
        }
        if self.files.contains_key(&full) {
            self.check_file(&full, true, cx);
        }
        if self.index.is_none() || !org_index::is_indexed_path(rel) {
            return;
        }
        if self.files.get(&full).is_some_and(|st| st.saving) || self.is_open_dirty(&full, cx) {
            return;
        }
        let ticket = self.index_gen;
        let rel = rel.to_path_buf();
        let path = full;
        let defaults = self.defaults();
        let plain = self.plain_stamps();
        let search = self.corpus.is_some();
        let rel_bg = rel.clone();
        let task = cx.background_spawn(async move { read_indexed_file(&path, &rel_bg, &defaults, plain, search) });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            this.update(cx, |w, cx| w.external_file_landed(ticket, &rel, outcome, cx)).ok();
        })
        .detach();
    }

    fn external_file_landed(&mut self, ticket: usize, rel: &Path, outcome: DiskFileOutcome, cx: &mut Context<Self>) {
        if self.index_gen != ticket {
            return;
        }
        let full = self.root.join(rel);
        if self.files.get(&full).is_some_and(|st| st.moving || st.saving) || self.is_open_dirty(&full, cx) {
            return;
        }
        match outcome {
            DiskFileOutcome::Present { entry, source, doc, text } => {
                let Some(index) = self.index.as_mut() else { return };
                let same_entry = index
                    .files
                    .get(rel)
                    .is_some_and(|old| old.size == entry.size && old.mtime == entry.mtime && old.headings == entry.headings && old.title == entry.title);
                let corpus_has = self.corpus.as_ref().is_none_or(|c| c.text(rel).is_some_and(|t| t == text.as_ref()));
                if same_entry && corpus_has {
                    return;
                }
                let title = file_title(&entry);
                if let Some(old) = index.files.get(rel) {
                    sidebar_rows::rekey_open(&mut self.open, rel, &old.headings, &entry.headings);
                }
                index.set_entry(entry);
                self.agenda = self.agenda.with_source_file(source);
                if let Some(corpus) = self.corpus.as_mut() {
                    let doc = doc.unwrap_or_else(|| en_search::text::prepare(&title, text.to_string()));
                    Arc::make_mut(corpus).set_prepared(rel, doc);
                    self.corpus_status = format!("Search: {} files", corpus.len());
                }
                self.sync_index_meta();
                self.rebuild_rows(cx);
                self.refresh_search(cx);
                cx.notify();
            }
            DiskFileOutcome::Removed => {
                self.remove_from_index(rel, None, cx);
            }
            DiskFileOutcome::Skipped(why) => {
                self.remove_from_index(rel, Some(why), cx);
            }
        }
    }

    /// Silent, debounced background stale-check run when the window regains focus.
    fn refresh_stale_on_focus(&mut self, cx: &mut Context<Self>) {
        self.refresh_folder(false, cx);
    }

    /// `file::refresh_folder` (`refresh-folder`): re-walks the root folder off the UI thread, checks open tabs,
    /// refreshes index/corpus/sidebar/agenda, and echoes a summary.
    pub fn refresh_folder_command(&mut self, cx: &mut Context<Self>) {
        self.refresh_folder(true, cx);
    }

    fn refresh_folder(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.index.is_none() {
            if manual {
                for p in self.buffer_paths(cx) {
                    self.check_file(&p, true, cx);
                    self.check_lock(&p, cx);
                }
                self.start_index(cx);
                self.message("Refreshing folder\u{2026}", cx);
            }
            return;
        }
        if !manual {
            if self.folder_refreshing {
                return;
            }
            let now = cx.background_executor().now();
            if self
                .last_focus_refresh
                .is_some_and(|t| now.saturating_duration_since(t) < std::time::Duration::from_millis(crate::saving::FOCUS_REFRESH_MS))
            {
                return;
            }
            self.last_focus_refresh = Some(now);
        } else if self.folder_refreshing {
            self.folder_refresh_queued = true;
            return;
        }
        self.folder_refreshing = true;
        let ticket = self.index_gen;
        let open_checks: Vec<(PathBuf, Task<crate::saving::CheckOutcome>)> = if manual {
            self.buffer_paths(cx)
                .into_iter()
                .map(|p| {
                    self.check_lock(&p, cx);
                    let t = self.check_file_task(&p, true, cx);
                    (p, t)
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut idx = self.index.as_ref().unwrap().clone();
        let mut dirty_rels = BTreeSet::new();
        for p in self.buffer_paths(cx) {
            if !self.is_open_dirty(&p, cx) {
                continue;
            }
            let Ok(rel) = p.strip_prefix(&self.root) else { continue };
            let rel = rel.to_path_buf();
            dirty_rels.insert(rel.clone());
            // Dirty open tabs have `mtime == (0, 0)` from `refresh_from_buffer`; seed the clone with the last
            // known disk `(size, mtime)` so unchanged dirty files are not spuriously re-read or counted as changed.
            if let (Some(e), Some(st)) = (idx.files.get_mut(&rel), self.files.get(&p)) {
                if let org_store::Expect::File(disk) = &st.expect {
                    e.size = disk.len;
                    e.mtime = disk_mtime(disk);
                }
            }
        }
        let old_meta: BTreeMap<PathBuf, (u64, (u64, u32))> = idx.files.iter().map(|(k, v)| (k.clone(), (v.size, v.mtime))).collect();
        let folder_job = cx.background_spawn(async move { background_folder_refresh(idx, old_meta, dirty_rels) });
        cx.spawn(async move |this, cx| {
            let outcome = folder_job.await;
            let mut reloaded = Vec::new();
            let mut conflicts = 0usize;
            for (path, task) in open_checks {
                match task.await {
                    crate::saving::CheckOutcome::Reloaded => reloaded.push(path),
                    crate::saving::CheckOutcome::Conflict => conflicts += 1,
                    crate::saving::CheckOutcome::Unchanged => {}
                }
            }
            this.update(cx, |w, cx| w.folder_refresh_landed(ticket, manual, outcome, reloaded, conflicts, cx)).ok();
        })
        .detach();
    }

    fn folder_refresh_landed(
        &mut self,
        ticket: usize,
        manual: bool,
        outcome: FolderRefreshOutcome,
        reloaded: Vec<PathBuf>,
        conflicts: usize,
        cx: &mut Context<Self>,
    ) {
        if self.index_gen != ticket {
            return;
        }
        self.folder_refreshing = false;
        let mut updated_paths: BTreeSet<PathBuf> = BTreeSet::new();
        let mut added = 0usize;
        let mut removed_count = 0usize;
        let mut any_index_change = false;
        if let FolderRefreshOutcome::Changed { skipped, upserts, removed } = outcome {
            for rel in &removed {
                let full = self.root.join(rel);
                if self.files.get(&full).is_some_and(|st| st.saving || st.moving) || self.is_open_dirty(&full, cx) {
                    continue;
                }
                let why = skipped.get(rel).cloned();
                if self.apply_index_remove(rel, why) {
                    removed_count += 1;
                    any_index_change = true;
                }
            }
            for (entry, source, doc, existed) in upserts {
                let rel = entry.rel_path.clone();
                let full = self.root.join(&rel);
                if self.files.get(&full).is_some_and(|st| st.saving || st.moving) || self.is_open_dirty(&full, cx) {
                    continue;
                }
                if existed {
                    updated_paths.insert(full);
                } else {
                    added += 1;
                }
                if let Some(index) = self.index.as_mut() {
                    let already_same = index
                        .files
                        .get(&rel)
                        .is_some_and(|old| old.size == entry.size && old.mtime == entry.mtime && old.headings == entry.headings && old.title == entry.title);
                    if !already_same {
                        if let Some(old) = index.files.get(&rel) {
                            sidebar_rows::rekey_open(&mut self.open, &rel, &old.headings, &entry.headings);
                        }
                        index.set_entry(entry);
                        self.agenda = self.agenda.with_source_file(source);
                        any_index_change = true;
                    }
                }
                if let (Some(corpus), Some(doc)) = (self.corpus.as_mut(), doc) {
                    Arc::make_mut(corpus).set_prepared(&rel, doc);
                    any_index_change = true;
                }
            }
            for (rel, why) in skipped {
                let full = self.root.join(&rel);
                if self.is_open_dirty(&full, cx) {
                    continue;
                }
                if let Some(index) = self.index.as_mut() {
                    if !index.files.contains_key(&rel) {
                        index.skipped.insert(rel, why);
                    }
                }
            }
            if any_index_change {
                if removed_count > 0 {
                    if let Some(index) = &self.index {
                        self.open = sidebar_rows::prune(&self.open, index);
                    }
                }
                if let Some(corpus) = &self.corpus {
                    self.corpus_status = format!("Search: {} files", corpus.len());
                }
                self.sync_index_meta();
                self.rebuild_rows(cx);
                self.refresh_search(cx);
                cx.notify();
            }
        }
        for p in reloaded {
            updated_paths.insert(p);
        }
        if manual {
            self.message(format_refresh_summary(updated_paths.len(), added, removed_count, conflicts), cx);
        }
        if std::mem::take(&mut self.folder_refresh_queued) {
            self.refresh_folder(true, cx);
        }
    }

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
    fn sidebar_moved(&mut self, ev: &en_editor::MotionEvent, cx: &mut Context<Self>) {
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
    fn refresh_selected(&mut self, cx: &mut Context<Self>) {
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

    /// Writes the open sidebar rows to the settings (called when the window closes, not per click).
    pub fn save_state(&mut self) {
        let (Some(index), Some(d)) = (&self.index, &self.data) else { return };
        self.settings.sidebar_open = sidebar_rows::prune(&self.open, index).into_iter().collect();
        let _ = settings::save(d, &self.settings);
    }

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

    /// Whether the index records plain active timestamps (the `agenda_plain_timestamps` setting).
    pub(crate) fn plain_stamps(&self) -> bool {
        self.settings.agenda_plain_timestamps
    }

    pub(crate) fn app_data(&self) -> Option<&AppData> {
        self.data.as_ref()
    }

    /// The `Defaults` of the TODO settings. An invalid `todo_keywords` falls back to `TODO | DONE`.
    pub fn defaults(&self) -> Defaults {
        settings::defaults_of(&self.settings).0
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

    /// Sets the echo area (one line); cleared by the next keystroke or replaced by the next message.
    pub fn histories(&self) -> &en_search::sort::Histories {
        &self.histories
    }

    /// Records a chosen candidate under the prompt `key` and saves the history file.
    pub fn record_choice(&mut self, key: &str, text: &str, cx: &mut Context<Self>) {
        self.histories.record(key, text);
        if let Some(d) = &self.data {
            if let Err(e) = d.write(crate::app_data::HISTORY_FILE, &self.histories.to_json()) {
                self.message(format!("Cannot save history: {e}"), cx);
            }
        }
    }

    /// Replaces the clock (tests fix the time).
    pub fn set_clock(&mut self, f: Rc<dyn Fn() -> org_core::Stamp>) {
        self.clock = f;
    }

    /// The time `CLOSED:` and log lines use.
    pub(crate) fn now(&self) -> org_core::Stamp {
        (self.clock)()
    }

    pub fn message(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.echo = Some(text.into());
        self.echo_serial += 1;
        cx.notify();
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

    /// Runs `f` with the window as soon as the current update is over (a subscription cannot reach the window).
    pub(crate) fn later(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static) {
        let win = self.win;
        cx.spawn(async move |this, cx| {
            cx.update_window(win, |_, window, cx| {
                this.update(cx, |w, cx| f(w, window, cx)).ok();
            })
            .ok();
        })
        .detach();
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

    pub fn minibuffer_depth(&self) -> usize {
        self.minibuffers.len()
    }

    pub fn echo_serial(&self) -> u64 {
        self.echo_serial
    }

    /// The echo area text.
    pub fn echo(&self) -> Option<&SharedString> {
        self.echo.as_ref()
    }

    /// The keystroke interceptor (runs before key matching): clears the echo area, and in the Emacs preset turns
    /// `Escape` + key into Meta + key.
    fn on_keystroke(&mut self, event: &KeystrokeEvent, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Focuses the workspace itself (keys reach its listeners).
    pub fn focus_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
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
    fn resize_move(&mut self, x: f32, cx: &mut Context<Self>) {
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
    fn resize_up(&mut self, cx: &mut Context<Self>) {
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

    /// Replaces the path dialog (headless tests inject paths).
    pub fn set_path_prompt(&mut self, f: impl Fn(PromptKind, &mut App) -> Task<Option<Vec<PathBuf>>> + 'static) {
        self.prompt = Rc::new(f);
    }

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

    /// Makes `dir` the root: saves it to the settings, re-opens the index in the background and rebuilds the
    /// sidebar. Open tabs stay open. Nothing is written into `dir`.
    ///
    /// If the app data folder sits inside `dir`, the root is still saved (with the old, valid data folder), then
    /// data persistence stops for this run (no settings, fold memory or cache writes) and the status says so.
    pub fn open_folder_at(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        if dir == self.root {
            return;
        }
        self.root = dir;
        self.settings.root = self.root.clone();
        self.settings.sidebar_open.clear();
        if let Some(d) = &self.data {
            let _ = settings::save(d, &self.settings);
        }
        self.data = self.data_dir.clone().and_then(|d| AppData::new(d, &[self.root.as_path()]).ok());
        self.file_note = (self.data.is_none() && self.data_dir.is_some())
            .then(|| "Settings are not saved: the app data folder is inside this folder".to_string());
        self.index = None;
        self.agenda = org_index::AgendaSource::default();
        self.corpus = None;
        self.corpus_status.clear();
        self.index_status = "Indexing\u{2026}".into();
        self.open = Open::new();
        self.chip_list.clear();
        self.chips_on.clear();
        self.history = History::default();
        self.jump = None;
        self.jump_olpath = None;
        self.no_visit.clear();
        self.anim = SidebarAnim::new(cx.background_executor().now());
        self.rows.clear();
        self.rows_gen += 1;
        self.library.clear();
        self.library_place = LibPlace::All;
        self.place_files.clear();
        self.list.reset(0);
        self.list_loaded = false;
        self.selected = None;
        self.watcher_failed = false;
        self.folder_refreshing = false;
        self.folder_refresh_queued = false;
        self.last_focus_refresh = None;
        self.start_index(cx);
        cx.notify();
    }

    /// The editor version the index entry of open file `path` was built from (None: not known).
    pub fn indexed_version(&self, path: &Path) -> Option<u64> {
        self.indexed_version.get(path).copied()
    }

    /// The index (tests read its entries).
    pub fn index_for_test(&self) -> Option<&Index> {
        self.index.as_ref()
    }

    pub(crate) fn index(&self) -> Option<&Index> {
        self.index.as_ref()
    }

    pub fn corpus(&self) -> Option<&Arc<en_search::text::Corpus>> {
        self.corpus.as_ref()
    }

    /// `""`, `"Reading files for search…"` or `"Search: N files"`.
    pub fn corpus_status(&self) -> &str {
        &self.corpus_status
    }

    /// The ticket a corpus build must carry to be stored (the current index start).
    pub fn corpus_ticket(&self) -> usize {
        self.index_gen
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    pub fn status(&self) -> &str {
        self.file_note.as_deref().unwrap_or(&self.index_status)
    }

    pub fn index_status(&self) -> &str {
        &self.index_status
    }

    /// The "Not UTF-8" bar of the active tab, if it is a lossy file.
    pub fn lossy_bar(&self) -> Option<&str> {
        self.lossy_bar.as_deref()
    }

    /// The editor theme the current settings give (the overlay's preview uses it).
    pub(crate) fn editor_theme_now(&self) -> en_editor::EditorTheme {
        theme::editor_theme(&self.palette.get(), px(self.settings.text_size), &self.settings.todo_faces)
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
    fn ensure_menu_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    fn no_visit_if_new(&mut self, path: &Path, cx: &App) {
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

    fn visit(&mut self, full: &Path, offset: Option<usize>) {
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

    /// Titles of the open tabs (files and pages), in open order.
    pub fn tab_titles(&self, cx: &App) -> Vec<String> {
        self.live(cx).iter().map(|p| p.read(cx).label(cx)).collect()
    }

    /// Whether the active tab is the Settings page.
    pub fn settings_active(&self, cx: &App) -> bool {
        self.focused_panel(cx).is_some_and(|p| matches!(p.read(cx).content, TabContent::Settings(_)))
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The sidebar chip of `keyword` (`done`: it is a done word): its `todo_faces` colour, else the theme's.
    pub fn keyword_chip(&self, keyword: &str, done: bool) -> theme::Chip {
        theme::keyword_chip(&self.palette.get(), keyword, done, &theme::keyword_colors(&self.settings.todo_faces))
    }

    pub fn palette(&self) -> theme::Palette {
        self.palette.get()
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
    fn live_heading_offset(&self, full: &Path, offset: usize, cx: &App) -> usize {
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

    pub fn editor(&self) -> Option<&Entity<OrgEditor>> {
        self.editor.as_ref()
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

    /// A file just opened: when its index entry was built from the bytes just read, it was built from the
    /// buffer as it is now; otherwise the entry is rebuilt from the buffer. With no index yet, `index_done`
    /// does it.
    fn index_version_at_open(&mut self, path: &Path, disk: &org_store::Disk, ed: &Entity<OrgEditor>, cx: &mut Context<Self>) {
        let Some(index) = &self.index else { return };
        let Ok(rel) = path.strip_prefix(&self.root) else { return };
        let mtime = disk.mtime.and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
        match index.files.get(rel) {
            Some(f) if f.size == disk.len && f.mtime == mtime => {
                self.indexed_version.insert(path.to_path_buf(), ed.read(cx).version(cx));
            }
            _ => self.refresh_from_buffer(path, cx),
        }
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

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette.get();
        self.palette.set(p);
        self.tick(window, cx);
        self.capture_forget_drawn();
        let cards = self.settings.sidebar_view == SidebarView::Cards;
        // A hidden sidebar keeps no focus, even while it is still sliding out.
        if !self.settings.sidebar_visible && self.filter_input.read(cx).focus_handle(cx).is_focused(window) {
            match &self.editor {
                Some(ed) => ed.read(cx).focus_handle().clone().focus(window, cx),
                None => self.focus.focus(window, cx),
            }
        }
        let (mark_out, mark_in) = (self.drag_mark_fading(), self.drag_mark_fades().0);
        let now = self.anim.now_ms(cx);
        let active = self.active_rel(cx);
        let active_title = active.clone();
        let colors = theme::keyword_colors(&self.settings.todo_faces);
        let row_colors = colors.clone();
        let drag_row = self.sidebar_drag_row();
        let drag_mark = self.sidebar_mark();
        let rows_len = self.rows.len();
        let filter_on = self.filter(cx).is_active();
        let sidebar = if self.rows.is_empty() {
            let text = if self.index.is_some() && self.filter(cx).is_active() { "Nothing matches".to_string() } else { self.index_status.clone() };
            sidebar::empty(text, p).into_any_element()
        } else {
            list(
                self.list.clone(),
                cx.processor(move |this: &mut Workspace, ix: usize, _, cx| {
                    let row = this.rows[ix].clone();
                    let current = matches!(&row.kind, RowKind::File { rel } if active.as_ref() == Some(rel));
                    let chevron = this.anim.tweens.get(&row.key).map(|t| t.value(now)).unwrap_or(if row.open { 1. } else { 0. });
                    let draggable = !filter_on && matches!(row.kind, RowKind::Heading { .. } | RowKind::File { .. });
                    let (into, line) = sidebar::mark_for(&drag_mark, ix, rows_len);
                    let c = RowCtx {
                        colors: row_colors.clone(),
                        p,
                        selected: this.selected == Some(ix),
                        current,
                        chevron,
                        factor: this.anim.factor(ix),
                        draggable,
                        lifted: drag_row == Some(ix),
                        into,
                        line,
                        mark_in,
                        mark_out: mark_out.as_ref().and_then(|(mark, key)| {
                            let (into, line) = sidebar::mark_for(mark, ix, rows_len);
                            (into || line.is_some()).then_some((into, line, *key))
                        }),
                    };
                    let el = sidebar::row_el(ix, &row, c, cx);
                    this.capture_row(&row.key, el, p, cx)
                }),
            )
            .size_full()
            .into_any_element()
        };
        let zen = self.zen;
        let slide = self.sidebar_slide(cx);
        self.ensure_menu_popup(window, cx);
        let menu_bar = ((!zen && self.settings.show_menu_bar) || self.menu.is_some()).then(|| {
            let popup = self.menu_popup.as_ref().map(|(e, _)| e.clone());
            crate::menu_bar::bar(self.menu, popup, p, cx)
        });
        let title: String = active_title
            .as_ref()
            .and_then(|r| r.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "Org Mode Zero".to_string());
        let toggle = {
            let ws = cx.entity();
            crate::title_bar::sidebar_toggle(self.settings.sidebar_visible, self.sidebar_toggle_tip(), &self.sidebar_btn_focus, p, move |window, cx| {
                ws.update(cx, |w, cx| {
                    let _ = w.run_command("app::toggle_sidebar", window, cx);
                });
            })
        };
        let room = crate::title_bar::Room::of(window);
        let preview = self.toolbar(room, p, cx);
        let search = || {
            let ws = cx.entity();
            let key = en_ext::key_label(self.settings.preset, "search::text");
            Some(crate::title_bar::Search {
                tip: match &key {
                    Some(k) => format!("Search every file ({k})").into(),
                    None => "Search every file".into(),
                },
                key: key.map(Into::into),
                on_click: Box::new(move |window, cx| {
                    ws.update(cx, |w, cx| {
                        let _ = w.run_command("search::text", window, cx);
                    });
                }),
            })
        };
        let with_toggle = |rest: AnyElement| div().h_full().flex_none().flex().items_center().child(toggle).child(rest).into_any_element();
        let (top_bar, menu_bar_strip) = match menu_bar {
            Some(b) if zen => (None, Some(div().absolute().top_0().left_0().right_0().child(crate::menu_bar::strip(b, p)))),
            Some(b) => (Some(crate::title_bar::render(title, with_toggle(b.into_any_element()), preview, search(), room, p)), None),
            None if zen => (None, None),
            None => (Some(crate::title_bar::render(title, with_toggle(div().into_any_element()), preview, search(), room, p)), None),
        };
        let panel = (self.settings.panel_open && !zen).then(|| {
            let lines = self.properties_lines(cx);
            div()
                .debug_selector(|| "properties-panel".to_string())
                .w(px(240.))
                .h_full()
                .flex_none()
                .border_l_1()
                .border_color(p.border)
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .children(lines.into_iter().enumerate().map(|(i, l)| {
                    let row = div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis();
                    if i == 0 { row.text_color(p.muted).child(l) } else { row.child(l) }
                }))
                .children(self.stats_section(cx).map(|s| crate::stats_view::section(s, &p)))
        });
        let main = div().relative().flex_1().min_h_0().child(self.dock.clone()).children(self.pane_cover_layer(cx)).children(self.capture_scrim(cx));
        self.bar_motion_sync(window, cx);
        let echo = self.toast(cx);
        let tag = self.settings.preset.tag();
        let root = div()
            .key_context("Workspace")
            .relative()
            .track_focus(&self.focus)
            .on_modifiers_changed(cx.listener(|w, e: &ModifiersChangedEvent, window, cx| {
                let m = e.modifiers;
                if w.settings.preset == Preset::Windows
                    && w.alt_tap.modifiers(m.alt, m.control || m.shift || m.platform || m.function)
                {
                    w.open_menu(Some(en_ext::Menu::File), window, cx);
                }
            }))
            .on_action(cx.listener(|w, _: &ToggleProperties, _, cx| w.toggle_properties(cx)))
            .on_action(cx.listener(|w, _: &ToggleStats, _, cx| w.toggle_stats(cx)))
            .on_action(cx.listener(|w, _: &ToggleZen, window, cx| w.toggle_zen(window, cx)))
            .on_action(cx.listener(|w, _: &LeaveZen, window, cx| w.leave_zen(window, cx)))
            .on_action(cx.listener(|w, _: &ToggleMarkup, _, cx| w.toggle_markup(cx)))
            .on_action(cx.listener(|w, _: &en_editor::actions::Find, window, cx| w.open_find(true, window, cx)))
            .on_action(cx.listener(|w, _: &en_editor::actions::FindBackward, window, cx| w.open_find(false, window, cx)))
            .on_action(cx.listener(|w, _: &CloseTab, window, cx| w.close_tab(window, cx)))
            .on_action(cx.listener(|w, _: &NextTab, window, cx| w.next_tab(window, cx)))
            .on_action(cx.listener(|w, _: &PrevTab, window, cx| w.prev_tab(window, cx)))
            .on_action(cx.listener(|w, _: &OpenFile, window, cx| w.prompt_open_file(window, cx)))
            .on_action(cx.listener(|w, _: &OpenFolder, _, cx| w.prompt_open_folder(cx)))
            .on_action(cx.listener(|w, _: &Back, window, cx| w.go_back(window, cx)))
            .on_action(cx.listener(|w, _: &Forward, window, cx| w.go_forward(window, cx)))
            .capture_action(cx.listener(|w, _: &en_editor::actions::KeyboardQuit, window, cx| w.export_quit(window, cx)))
            .capture_key_down(cx.listener(|w, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" && (w.cancel_resize(cx) | w.sidebar_drag_escape(cx) | w.pane_drag_escape(window, cx)) {
                    cx.stop_propagation();
                }
            }))
            .on_mouse_move(cx.listener(|w, e: &MouseMoveEvent, _, cx| w.resize_move(f32::from(e.position.x), cx)))
            .on_drag_move(cx.listener(|w, e: &DragMoveEvent<sidebar::SidebarDrag>, _, cx| w.sidebar_drag_pointer(e.event.position, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|w, _: &MouseUpEvent, _, cx| {
                    w.resize_up(cx);
                    // A release the rows' own drop did not take (over nothing): the marks go.
                    w.sidebar_drag_cancel(cx);
                    // A heading row's drop stops the release before it gets here.
                    w.pane_drag_cancel(cx);
                }),
            )
            .on_action(cx.listener(|w, _: &ClearFilter, window, cx| w.clear_filter(window, cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.fg)
            .font_family(p.ui_font)
            .children(top_bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .children((!zen && (self.settings.sidebar_visible || slide.is_some())).then(|| {
                        let mut side = div()
                            .debug_selector({
                                let shown = self.settings.sidebar_visible;
                                move || if shown { "sidebar".to_string() } else { "sidebar-hidden".to_string() }
                            })
                            .w(px(self.side_width()))
                            .h_full()
                            .flex_none()
                            .relative()
                            .border_r_1()
                            .border_color(p.border)
                            .flex()
                            .flex_col()
                            .child(self.capture_sidebar_probe())
                            .child(sidebar::header(p, self.can_go_back(), self.can_go_forward(), self.settings.sidebar_counts, cards, cx));
                        side = if cards {
                            side.child(sidebar::filter_box(&self.filter_input)).child(crate::cards_view::columns(self, p, cx))
                        } else {
                            side.child(sidebar::filter_box(&self.filter_input))
                                .child(sidebar::chip_row(&self.chip_list, &self.chips_on, p, &colors, cx))
                                .child(sidebar::list_area(sidebar, &self.sidebar_scroll(), cx))
                                .child(crate::cards_view::resize_handle("sidebar-resize", ResizeHandle::Sidebar, cx))
                        };
                        crate::sidebar_motion::slid(side, slide, self.settings.sidebar_visible, window)
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .children(self.lossy_bar.clone().map(|b| {
                                let bar = div().px_3().py_1().bg(p.org.priority.bg).text_color(p.org.priority.fg).child(b);
                                self.bar_entering(Slot::Lossy, bar, cx)
                            }))
                            .children(self.bar_ghost(Slot::Lossy, p, cx))
                            .children(self.file_bar(cx).map(|b| {
                                let bar = crate::file_bar::bar_el(b, p, cx);
                                self.bar_entering(Slot::File, bar, cx)
                            }))
                            .children(self.bar_ghost(Slot::File, p, cx))
                            .children(self.export_bar_el(p, cx))
                            .child(main)
                            .children(self.capture_panel(p, cx))
                            .children(self.bar_ghost(Slot::Find, p, cx))
                            .children(self.find.clone().map(|f| self.bar_entering(Slot::Find, div().w_full().flex_none().child(f), cx)))
                            .children(self.todo_select.clone()),
                    )
                    .children(panel),
            )
            .children(self.wk.hints.as_deref().map(|h| crate::which_key::panel(h, p)))
            .child({
                // One footer row: the echo area (messages) with the status at its right end. The minibuffer takes
                // the echo area's place while it is open.
                let status = (!zen).then(|| {
                    div()
                        .debug_selector(|| "status-line".to_string())
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .whitespace_nowrap()
                        .child(self.status().to_string())
                });
                match self.minibuffer().cloned().or_else(|| self.closing_mb.clone()) {
                    Some(mb) => div()
                        .w_full()
                        .flex_none()
                        .border_t_1()
                        .border_color(p.border)
                        .child(mb)
                        .children(status.map(|s| div().px_3().py(px(3.)).border_t_1().border_color(p.border).flex().child(s)))
                        .into_any_element(),
                    None => div()
                        .w_full()
                        .flex_none()
                        .h(px(26.))
                        .px_3()
                        .border_t_1()
                        .border_color(p.border)
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .debug_selector(|| "echo-area".to_string())
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.5))
                                .text_color(p.fg)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .children(echo),
                        )
                        .children(status)
                        .into_any_element(),
                }
            })
            .children(zen.then(|| {
                div()
                    .id("fade-toggle")
                    .debug_selector(|| "fade-toggle".to_string())
                    .absolute()
                    .right_3()
                    .bottom_3()
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .text_color(if self.settings.fade { p.accent } else { p.muted })
                    .hover(move |s| s.bg(p.border))
                    .on_mouse_down(MouseButton::Left, cx.listener(|w, _: &MouseDownEvent, _, cx| w.toggle_fade(cx)))
                    .child(self.fade_toggle_label())
            }))
            .children(menu_bar_strip)
            .children(self.row_menu.as_ref().map(|m| {
                deferred(
                    anchored()
                        .position(m.pos)
                        .anchor(Anchor::TopLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(div().debug_selector(|| "row-menu".to_string()).occlude().child(m.popup.clone())),
                )
            }))
            .children(self.style_picker.as_ref().map(|(p, _, pos)| {
                deferred(anchored().position(*pos).anchor(Anchor::TopLeft).snap_to_window_with_margin(px(8.)).child(p.clone()))
            }))
            .children(self.capture_flight_el(p, cx))
            .children(self.drag_ghost_el(p, window, cx))
            .children(self.search.clone())
            .children(self.link_card_el(p))
            .children((zen && self.zen_hint).then(|| {
                div()
                    .debug_selector(|| "zen-hint".to_string())
                    .absolute()
                    .bottom_6()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(zen::HINT_TEXT)
            }));
        div().key_context(tag).size_full().child(crate::commands::register(root, cx))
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

enum DiskFileOutcome {
    Present {
        entry: org_index::FileEntry,
        source: Arc<org_index::SourceFile>,
        doc: Option<en_search::text::Prepared>,
        text: Arc<str>,
    },
    Removed,
    Skipped(org_index::Skipped),
}

enum FolderRefreshOutcome {
    Unchanged,
    Changed {
        skipped: BTreeMap<PathBuf, org_index::Skipped>,
        upserts: Vec<(org_index::FileEntry, Arc<org_index::SourceFile>, Option<en_search::text::Prepared>, bool)>,
        removed: Vec<PathBuf>,
    },
}

fn disk_mtime(disk: &org_store::Disk) -> (u64, u32) {
    disk.mtime
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()))
}

fn read_indexed_file(path: &Path, rel: &Path, defaults: &Defaults, plain: bool, search: bool) -> DiskFileOutcome {
    if rel.to_str().is_none() {
        return DiskFileOutcome::Skipped(org_index::Skipped::Io("non-UTF-8 path".into()));
    }
    let meta = match std::fs::metadata(path) {
        Ok(m) if m.is_file() => m,
        Ok(_) => return DiskFileOutcome::Removed,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return DiskFileOutcome::Removed,
        Err(e) => return DiskFileOutcome::Skipped(org_index::Skipped::Io(e.to_string())),
    };
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return DiskFileOutcome::Removed,
        Err(e) => return DiskFileOutcome::Skipped(org_index::Skipped::Io(e.to_string())),
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return DiskFileOutcome::Skipped(org_index::Skipped::NotUtf8);
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
    let (entry, source) = entry_with_source(rel, &text, meta.len(), mtime, defaults, plain);
    let doc = search.then(|| en_search::text::prepare(&file_title(&entry), text.clone()));
    DiskFileOutcome::Present { entry, source, doc, text: text.into() }
}

fn background_folder_refresh(
    mut idx: Index,
    old_meta: BTreeMap<PathBuf, (u64, (u64, u32))>,
    dirty_rels: BTreeSet<PathBuf>,
) -> FolderRefreshOutcome {
    let stats = idx.refresh_stale();
    if stats.changed == 0 && stats.added == 0 && stats.removed == 0 {
        return FolderRefreshOutcome::Unchanged;
    }
    let _ = idx.save_cache();
    let mut upserts = Vec::new();
    for (rel, entry) in &idx.files {
        if dirty_rels.contains(rel) {
            continue;
        }
        let prev = old_meta.get(rel);
        let existed = prev.is_some();
        if prev.is_none_or(|&(s, m)| s != entry.size || m != entry.mtime) {
            let source = Arc::new(org_index::SourceFile::from_entry(entry));
            let doc = en_search::load::read_text(&idx.root.join(rel))
                .ok()
                .map(|text| en_search::text::prepare(&file_title(entry), text));
            upserts.push((entry.clone(), source, doc, existed));
        }
    }
    let removed = old_meta
        .keys()
        .filter(|rel| !idx.files.contains_key(*rel) && !dirty_rels.contains(*rel))
        .cloned()
        .collect();
    FolderRefreshOutcome::Changed { skipped: idx.skipped, upserts, removed }
}

fn format_refresh_summary(updated: usize, added: usize, removed: usize, conflicts: usize) -> String {
    let mut parts = Vec::new();
    if updated > 0 {
        parts.push(format!("{updated} updated"));
    }
    if added > 0 {
        parts.push(format!("{added} added"));
    }
    if removed > 0 {
        parts.push(format!("{removed} removed"));
    }
    if conflicts > 0 {
        parts.push(format!("{conflicts} {}", if conflicts == 1 { "conflict" } else { "conflicts" }));
    }
    if parts.is_empty() {
        "Folder up to date".to_string()
    } else {
        format!("Refreshed folder ({})", parts.join(", "))
    }
}

