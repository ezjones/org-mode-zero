//! The window's content: file-tree sidebar, one editor, a status line. Read-only (plan 2).
use crate::app_data::AppData;
use crate::dock::{Skin, TabPanel};
use crate::doom;
use crate::library::{LibRow, Place as LibPlace};
use crate::nav::History;
use crate::settings::{self, Settings};
use crate::sidebar::SidebarAnim;
use crate::sidebar_rows::{self, Open, Row};
use crate::theme;
use crate::view_memory;
use en_editor::OrgEditor;
use gpui_kit::component::dock::{DockArea, DockEvent};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use org_core::Defaults;
use org_index::Index;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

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

    /// Writes the open sidebar rows to the settings (called when the window closes, not per click).
    pub fn save_state(&mut self) {
        let (Some(index), Some(d)) = (&self.index, &self.data) else { return };
        self.settings.sidebar_open = sidebar_rows::prune(&self.open, index).into_iter().collect();
        let _ = settings::save(d, &self.settings);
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

    /// Focuses the workspace itself (keys reach its listeners).
    pub fn focus_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    /// Replaces the path dialog (headless tests inject paths).
    pub fn set_path_prompt(&mut self, f: impl Fn(PromptKind, &mut App) -> Task<Option<Vec<PathBuf>>> + 'static) {
        self.prompt = Rc::new(f);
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

    pub fn editor(&self) -> Option<&Entity<OrgEditor>> {
        self.editor.as_ref()
    }

}

mod dispatch;
mod render;
mod settings_ui;
mod sidebar_ui;
mod sync;
mod tabs;

pub use dispatch::row_has_swatches;
