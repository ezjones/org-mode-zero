//! #420: the top bar's fixed toolbar (Capture, Agenda with the overdue badge, Preview menu, pane and zen buttons).
use en_app::capture::CapturePhase;
use en_app::export_run::PathPicker;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, App, AppContext as _, Context, Entity, Task, TestAppContext, VisualTestContext, Window};
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    out: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn open(cx: &mut TestAppContext, text: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), text).unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, _| w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 })));
    let fx = Fx { win, ws, _root: root, out, _data: data };
    fx.on_ws(cx, |w, window, cx| w.open_file(Path::new("a.org"), window, cx));
    fx
}

impl Fx {
    fn on_ws<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R) -> R {
        let ws = self.ws.clone();
        let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| f(w, window, cx))).unwrap();
        cx.run_until_parked();
        r
    }
    fn drawn(&self, cx: &mut TestAppContext, selector: &'static str) -> bool {
        VisualTestContext::from_window(self.win, cx).debug_bounds(selector).is_some()
    }
    fn click(&self, cx: &mut TestAppContext, selector: &'static str) {
        let mut vcx = VisualTestContext::from_window(self.win, cx);
        let at = vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is drawn")).center();
        vcx.simulate_click(at, Default::default());
        vcx.run_until_parked();
    }
}

struct Fixed(PathBuf);

impl PathPicker for Fixed {
    fn pick(&self, _: &Path, _: &str, _: &mut App) -> Task<Result<Option<PathBuf>, String>> {
        Task::ready(Ok(Some(self.0.clone())))
    }
}

const LATE: &str = "* TODO Late\nSCHEDULED: <2026-11-18 Wed>\n* TODO Later\nDEADLINE: <2026-11-19 Thu>\n";

#[gpui_kit::test]
fn labelled_buttons_run_their_commands(cx: &mut TestAppContext) {
    let fx = open(cx, "* One\n");
    fx.click(cx, "toolbar-capture");
    assert_ne!(fx.ws.read_with(cx, |w, _| w.capture_phase()), CapturePhase::Closed);
    fx.on_ws(cx, |w, window, cx| w.capture_abort(window, cx));
    assert!(fx.ws.read_with(cx, |w, cx| w.agenda_state(cx)).is_none());
    fx.click(cx, "toolbar-agenda");
    assert!(fx.ws.read_with(cx, |w, cx| w.agenda_state(cx)).is_some());
    fx.click(cx, "toolbar-outline");
    assert!(fx.ws.read_with(cx, |w, cx| w.outline_pane(cx)).is_some());
    fx.click(cx, "toolbar-settings");
    assert!(fx.ws.read_with(cx, |w, cx| w.settings_active(cx)));
}

#[gpui_kit::test]
fn preview_menu_exports_word(cx: &mut TestAppContext) {
    let fx = open(cx, "* One\naardvark\n");
    let target = fx.out.path().join("out.docx");
    fx.ws.update(cx, |w, _| w.set_export_picker(Rc::new(Fixed(target.clone()))));
    assert!(!fx.drawn(cx, "toolbar-menu-docx"));
    fx.click(cx, "toolbar-preview-menu");
    fx.click(cx, "toolbar-menu-docx");
    let bytes = std::fs::read(&target).expect("written");
    assert!(bytes.starts_with(b"PK"), "a .docx is a zip");
}

#[gpui_kit::test]
fn overdue_badge_shows_the_count_and_hides_at_zero(cx: &mut TestAppContext) {
    let late = open(cx, LATE);
    assert_eq!(late.ws.read_with(cx, |w, _| w.toolbar_overdue()), 2);
    assert!(late.drawn(cx, "toolbar-agenda-badge"));
    let none = open(cx, "* TODO Fine\nSCHEDULED: <2026-11-25 Wed>\n");
    assert_eq!(none.ws.read_with(cx, |w, _| w.toolbar_overdue()), 0);
    assert!(!none.drawn(cx, "toolbar-agenda-badge"));
    assert!(none.drawn(cx, "toolbar-agenda"));
}

#[gpui_kit::test]
fn zen_hides_the_toolbar(cx: &mut TestAppContext) {
    let fx = open(cx, "* One\n");
    assert!(fx.drawn(cx, "toolbar-zen"));
    fx.click(cx, "toolbar-zen");
    assert!(fx.ws.read_with(cx, |w, _| w.zen()));
    for s in ["toolbar-capture", "toolbar-agenda", "toolbar-zen", "toolbar-settings"] {
        assert!(!fx.drawn(cx, s), "{s} hidden in zen");
    }
}

/// #431: toolbar clicks leave the keyboard focus on the editor.
#[gpui_kit::test]
fn toolbar_clicks_leave_the_editor_focused(cx: &mut TestAppContext) {
    let fx = open(cx, "* One\n");
    let focused = |cx: &mut TestAppContext| fx.on_ws(cx, |w, window, cx| w.editor().unwrap().read(cx).focus_handle().is_focused(window));
    fx.on_ws(cx, |w, window, cx| {
        let h = w.editor().unwrap().read(cx).focus_handle().clone();
        h.focus(window, cx);
    });
    assert!(focused(cx));
    fx.click(cx, "toolbar-preview-menu");
    assert!(fx.drawn(cx, "toolbar-menu-docx"));
    assert!(focused(cx), "chevron");
    fx.click(cx, "toolbar-preview-menu");
    assert!(!fx.drawn(cx, "toolbar-menu-docx"));
    fx.click(cx, "toolbar-zen");
    assert!(fx.ws.read_with(cx, |w, _| w.zen()));
    assert!(focused(cx), "zen");
}

/// The window controls the kit draws on Windows: three buttons, 34 px each. The test platform draws none, so the
/// tests take them off the window's width.
const CONTROLS: f32 = 102.;

#[gpui_kit::test]
fn the_top_bar_fits_every_window_width(cx: &mut TestAppContext) {
    // With the overdue badge, the widest the toolbar gets.
    let fx = open(cx, LATE);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    // From the smallest window (`window_min_size` in main.rs) up.
    for real in (760..=1600).step_by(20) {
        let w = real as f32 - CONTROLS;
        vcx.simulate_resize(gpui_kit::size(gpui_kit::px(w), gpui_kit::px(600.)));
        vcx.run_until_parked();
        let mut at = |sel: &'static str| vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} is drawn at {w}"));
        let (bar, menus, search, tools) = (at("top-bar"), at("menu-bar"), at("title-search"), at("toolbar"));
        let last = at("toolbar-settings");
        assert!(bar.right() <= gpui_kit::px(w + 0.5), "the bar ends inside a {w} px window: {bar:?}");
        assert!(last.right() <= bar.right(), "the last button is inside the bar at {w}: {last:?}");
        assert!(search.left() >= menus.right() && search.right() <= tools.left(), "search sits between at {w}: {search:?} {menus:?} {tools:?}");
        assert!(search.size.width >= gpui_kit::px(30.), "search can still be clicked at {w}: {search:?}");
    }
    assert_eq!(vcx.debug_bounds("title-search").unwrap().size.width, gpui_kit::px(420.), "full width when there is room");
}

#[gpui_kit::test]
fn buttons_work_without_their_words(cx: &mut TestAppContext) {
    let fx = open(cx, "* One\n");
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let wide = vcx.debug_bounds("toolbar").unwrap().size.width;
    vcx.simulate_resize(gpui_kit::size(gpui_kit::px(760.), gpui_kit::px(600.)));
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("toolbar").unwrap().size.width < wide, "the words are gone");
    fx.click(cx, "toolbar-agenda");
    assert!(fx.ws.read_with(cx, |w, cx| w.agenda_state(cx)).is_some());
    fx.click(cx, "title-search");
    assert!(fx.ws.read_with(cx, |w, _| w.search_overlay().is_some()), "the search opens from its icon");
}
