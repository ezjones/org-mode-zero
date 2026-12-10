//! Plan 7 follow-up (#423, part B): the quick-capture window controller and the hotkey seam: the press opens
//! only the small window, hiding keeps the draft, the toast offers Open and Undo, a refused key is said once.
use en_app::quick_window::HotkeyBackend;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{px, size, AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

fn put(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

const TPL: &str = r#"{"key":"w","name":"X","entry":"entry","target":{"Headline":{"file":"tasks.org","headline":"INBOX"}},"text":"* %?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}"#;

struct Fake {
    log: Rc<RefCell<Vec<String>>>,
    refuse: bool,
}
impl HotkeyBackend for Fake {
    fn register(&mut self, key: &str) -> Result<(), String> {
        self.log.borrow_mut().push(format!("register {key}"));
        if self.refuse { Err("taken".into()) } else { Ok(()) }
    }
    fn unregister(&mut self) {
        self.log.borrow_mut().push("unregister".into());
    }
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext) -> Fx {
    build_with(cx, TPL, "w")
}

fn build_with(cx: &mut TestAppContext, tpl: &str, default: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("tasks.org"), b"* Z\n* INBOX\n** old\n");
    put(&root.path().join("other.org"), b"#+FILETAGS: :zeta:\n* Box :work:home:\n");
    put(&data.path().join("settings.json"), format!(r#"{{"capture_templates":[{tpl}],"capture_default":"{default}"}}"#).as_bytes());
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
    Fx { win: win.into(), ws, root, _data: data }
}

fn install(fx: &Fx, cx: &mut TestAppContext, refuse: bool, wayland: bool) -> Rc<RefCell<Vec<String>>> {
    let log = Rc::new(RefCell::new(Vec::new()));
    fx.ws.update(cx, |w, cx| w.quick_install(Box::new(Fake { log: log.clone(), refuse }), wayland, cx));
    log
}

#[gpui_kit::test]
fn the_press_opens_only_the_small_window(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.quick_window_open()));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.quick_main_raised()), 0, "the main window is not raised, restored or focused");
}

#[gpui_kit::test]
fn hide_keeps_the_draft_and_the_next_press_restores_it(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_line("call Bob", cx));
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    assert!(!fx.ws.read_with(cx, |w, _| w.quick_window_open()), "pressed again: hidden");
    assert!(fx._data.path().join("capture-draft.json").exists());
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.quick_window_open()));
    let body = fx.ws.read_with(cx, |w, _| w.quick_form().unwrap().fields().iter().map(|f| f.value.clone()).collect::<Vec<_>>());
    assert_eq!(body, ["call Bob"]);
}

fn hide_with(fx: &Fx, cx: &mut TestAppContext, text: &str) {
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_line(text, cx));
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_held_quick_draft_survives_the_panel_and_the_press(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    hide_with(&fx, cx, "call Bob");
    let (ws, win) = (fx.ws.clone(), fx.win);
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.capture_start(None, window, cx))).unwrap();
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.echo().unwrap().to_string()).contains("quick"), "C-c c refuses while a quick draft is held");
    assert!(fx.ws.read_with(cx, |w, _| matches!(w.capture_phase(), en_app::capture::CapturePhase::Closed)), "no panel opened");
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    let body = fx.ws.read_with(cx, |w, _| w.quick_form().unwrap().fields().iter().map(|f| f.value.clone()).collect::<Vec<_>>());
    assert_eq!(body, ["call Bob"]);
}

#[gpui_kit::test]
fn the_press_leaves_a_panel_draft_alone(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let draft = fx._data.path().join("capture-draft.json");
    let json = r#"{"template":"w","answers":["x"],"text":"* mine\n","origin":null,"caret":0,"filing":null}"#;
    put(&draft, json.as_bytes());
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    assert!(!fx.ws.read_with(cx, |w, _| w.quick_window_open()), "the press does not open over a panel draft");
    assert_eq!(std::fs::read_to_string(&draft).unwrap(), json);
}

#[gpui_kit::test]
fn an_untouched_form_writes_no_draft(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    assert!(!fx._data.path().join("capture-draft.json").exists());
}

#[gpui_kit::test]
fn a_refused_filing_is_shown_in_the_quick_window(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    put(&fx.root.path().join(".#tasks.org"), b"lock"); // an Emacs lock refuses the filing
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_line("pay rent", cx));
    fx.ws.update(cx, |w, cx| w.quick_submit(cx));
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.quick_window_open()), "refused: the window stays");
    assert!(fx.ws.read_with(cx, |w, _| w.quick_error().is_some()), "and says why");
}

#[gpui_kit::test]
fn filing_shows_a_toast_with_undo_and_open(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let path = fx.root.path().join("tasks.org");
    let (ws, win) = (fx.ws.clone(), fx.win);
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(&path, window, cx))).unwrap();
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_line("pay rent", cx));
    fx.ws.update(cx, |w, cx| w.quick_submit(cx));
    cx.run_until_parked();
    assert!(!fx.ws.read_with(cx, |w, _| w.quick_window_open()), "filed: the window closes");
    let t = fx.ws.read_with(cx, |w, _| w.quick_toast().cloned()).expect("a toast");
    assert!(t.undoable);
    let text = |cx: &mut TestAppContext| fx.ws.read_with(cx, |w, cx| w.view_for(&path, cx).unwrap().read(cx).text(cx).to_string());
    assert!(text(cx).contains("** pay rent\n"));
    fx.ws.update(cx, |w, cx| w.quick_toast_undo(cx));
    cx.run_until_parked();
    assert!(!text(cx).contains("pay rent"));
    assert!(fx.ws.read_with(cx, |w, _| w.quick_toast().is_none()));
    // Open raises the main window, once
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_line("again", cx));
    fx.ws.update(cx, |w, cx| w.quick_submit(cx));
    cx.run_until_parked();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.quick_toast_open(window, cx))).unwrap();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.quick_main_raised()), 1);
}

#[gpui_kit::test]
fn a_refused_key_is_said_once_and_wayland_registers_nothing(cx: &mut TestAppContext) {
    let fx = build(cx);
    let log = install(&fx, cx, true, false);
    let (ws, win) = (fx.ws.clone(), fx.win);
    let set = |cx: &mut TestAppContext, v: &str| cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting("quick_capture_key", v, window, cx))).unwrap().ok();
    set(cx, "ctrl-alt-q");
    assert!(fx.ws.read_with(cx, |w, _| w.echo().unwrap().to_string()).contains("refused"));
    let serial = fx.ws.read_with(cx, |w, _| w.echo_serial());
    fx.ws.update(cx, |w, cx| w.quick_rebind(cx));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.echo_serial()), serial, "the same refusal is not said again");
    assert_eq!(log.borrow().iter().filter(|l| l.starts_with("register ctrl-alt-q")).count(), 1);
    // Wayland: nothing is registered, the echo says so
    let fx2 = build(cx);
    let log2 = install(&fx2, cx, false, true);
    assert!(log2.borrow().is_empty());
    assert!(fx2.ws.read_with(cx, |w, _| w.echo().unwrap().to_string()).contains("unavailable"));
}

#[test]
fn the_en_ext_key_converts_for_the_os() {
    assert!(en_app::quick_window::os_hotkey("ctrl-alt-space").is_ok());
    assert!(en_app::quick_window::os_hotkey("cmd-shift-space").is_ok());
}

fn file_one(fx: &Fx, cx: &mut TestAppContext, line: &str) {
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_line(line, cx));
    fx.ws.update(cx, |w, cx| w.quick_submit(cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn toast_open_lands_on_the_new_entry(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let path = fx.root.path().join("tasks.org");
    let (ws, win) = (fx.ws.clone(), fx.win);
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(&path, window, cx))).unwrap();
    cx.run_until_parked();
    file_one(&fx, cx, "pay rent");
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.quick_toast_open(window, cx))).unwrap();
    cx.run_until_parked();
    let (text, point) = fx.ws.read_with(cx, |w, cx| {
        let e = w.view_for(&path, cx).unwrap();
        (e.read(cx).text(cx).to_string(), e.read(cx).point())
    });
    assert_eq!(point, text.find("** pay rent").unwrap(), "the caret is on the new entry, not its parent");
}

#[gpui_kit::test]
fn undo_into_a_closed_file_reverts_it_and_refuses_when_it_changed(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let path = fx.root.path().join("tasks.org");
    file_one(&fx, cx, "pay rent");
    assert!(std::fs::read_to_string(&path).unwrap().contains("** pay rent\n"));
    assert!(fx.ws.read_with(cx, |w, _| w.quick_toast().unwrap().undoable), "a closed file can be undone");
    let has_entry = |fx: &Fx, cx: &mut TestAppContext| {
        fx.ws.read_with(cx, |w, _| {
            w.index_for_test().and_then(|ix| ix.files.get(std::path::Path::new("tasks.org"))).map(|f| f.headings.iter().any(|h| h.olpath.last().map(String::as_str) == Some("pay rent")))
        })
    };
    assert_eq!(has_entry(&fx, cx), Some(true), "the filed entry is in the index");
    fx.ws.update(cx, |w, cx| w.quick_toast_undo(cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "* Z\n* INBOX\n** old\n");
    assert_eq!(has_entry(&fx, cx), Some(false), "the index no longer shows the undone entry");
    // changed since: refused, nothing written
    file_one(&fx, cx, "again");
    let changed = format!("{}** theirs\n", std::fs::read_to_string(&path).unwrap());
    put(&path, changed.as_bytes());
    fx.ws.update(cx, |w, cx| w.quick_toast_undo(cx));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), changed);
}

#[gpui_kit::test]
fn a_crash_after_the_write_does_not_file_twice(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let path = fx.root.path().join("tasks.org");
    en_app::capture_draft::set_crash_before_draft_filed(true);
    file_one(&fx, cx, "pay rent");
    en_app::capture_draft::set_crash_before_draft_filed(false);
    let draft = fx._data.path().join("capture-draft.json");
    let d: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&draft).unwrap()).unwrap();
    assert_eq!(d["filing"], "tasks.org", "the quick draft says where it may already be");
    // the restart: the file matches what was filed, so the draft is dropped, not offered again
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    let body = fx.ws.read_with(cx, |w, _| w.quick_form().unwrap().fields().iter().map(|f| f.value.clone()).collect::<Vec<_>>());
    assert_eq!(body, [""], "not restored");
    assert!(!draft.exists());
    assert_eq!(std::fs::read_to_string(&path).unwrap().matches("pay rent").count(), 1);
}

#[gpui_kit::test]
fn a_crash_between_the_save_and_the_bookkeeping_does_not_file_twice(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let path = fx.root.path().join("tasks.org");
    en_app::capture_draft::set_crash_before_written(true);
    file_one(&fx, cx, "pay rent");
    en_app::capture_draft::set_crash_before_written(false);
    let draft = fx._data.path().join("capture-draft.json");
    let d: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&draft).unwrap()).unwrap();
    assert_eq!(d["filing"], "tasks.org");
    assert!(d["filed"].is_string(), "the expected hash was stored before the write was dispatched");
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    let body = fx.ws.read_with(cx, |w, _| w.quick_form().unwrap().fields().iter().map(|f| f.value.clone()).collect::<Vec<_>>());
    assert_eq!(body, [""], "not restored");
    assert!(!draft.exists());
    assert_eq!(std::fs::read_to_string(&path).unwrap().matches("pay rent").count(), 1);
}

#[gpui_kit::test]
fn a_filing_whose_file_does_not_match_is_restored_with_a_warning(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let path = fx.root.path().join("tasks.org");
    en_app::capture_draft::set_crash_before_written(true);
    file_one(&fx, cx, "pay rent");
    en_app::capture_draft::set_crash_before_written(false);
    put(&path, b"* Z\n* INBOX\n** changed\n");
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, _| w.quick_form().is_some()));
    assert!(fx._data.path().join("capture-draft.json").exists(), "the draft is kept");
}

#[gpui_kit::test]
fn hiding_while_filing_cannot_rewrite_the_filed_text(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let path = fx.root.path().join("tasks.org");
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.quick_line("pay rent", cx));
    fx.ws.update(cx, |w, cx| w.quick_submit(cx));
    assert!(fx.ws.read_with(cx, |w, _| w.quick_form().is_none()), "the form is claimed by the filing");
    fx.ws.update(cx, |w, cx| w.quick_hide(cx));
    cx.run_until_parked();
    assert!(!fx._data.path().join("capture-draft.json").exists(), "no draft of filed text");
    assert_eq!(std::fs::read_to_string(&path).unwrap().matches("pay rent").count(), 1);
}

fn open_form(fx: &Fx, cx: &mut TestAppContext) {
    fx.ws.update(cx, |w, cx| w.quick_hotkey_pressed(cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn tag_chips_complete_from_the_index_tags(cx: &mut TestAppContext) {
    let tpl = r#"{"key":"g","name":"G","entry":"entry","target":{"File":{"file":"tasks.org"}},"text":"* %^g%?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}"#;
    let fx = build_with(cx, tpl, "g");
    install(&fx, cx, false, false);
    open_form(&fx, cx);
    let cands = fx.ws.read_with(cx, |w, _| {
        w.quick_form().unwrap().fields().iter().find_map(|f| match &f.kind {
            en_app::quick_capture::FieldKind::Tags { candidates } => Some(candidates.clone()),
            _ => None,
        })
    });
    assert_eq!(cands, Some(vec!["home".to_string(), "work".to_string(), "zeta".to_string()]));
}

#[gpui_kit::test]
fn a_date_field_shows_the_parsed_stamp_live(cx: &mut TestAppContext) {
    let tpl = r#"{"key":"d","name":"D","entry":"entry","target":{"File":{"file":"tasks.org"}},"text":"* x\nSCHEDULED: %^t\n%?","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}"#;
    let fx = build_with(cx, tpl, "d");
    install(&fx, cx, false, false);
    open_form(&fx, cx);
    let i = fx.ws.read_with(cx, |w, _| w.quick_form().unwrap().fields().iter().position(|f| matches!(f.kind, en_app::quick_capture::FieldKind::Date { .. })).unwrap());
    fx.ws.update(cx, |w, cx| w.quick_set(i, "+1d", cx));
    assert_eq!(fx.ws.update(cx, |w, cx| w.quick_date_preview(i, cx)), Some("2026-11-22 Sun".to_string()));
    fx.ws.update(cx, |w, cx| w.quick_set(i, "+99999999999999d", cx));
    assert_eq!(fx.ws.update(cx, |w, cx| w.quick_date_preview(i, cx)), None, "an unreadable date shows no stamp");
}

#[gpui_kit::test]
fn the_target_picker_changes_where_the_entry_is_filed(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    open_form(&fx, cx);
    fx.ws.update(cx, |w, cx| w.quick_target_search("other.org/box", cx));
    cx.run_until_parked();
    let hits = fx.ws.read_with(cx, |w, _| w.quick_target_hits());
    assert_eq!(hits, vec!["other.org/Box".to_string()]);
    fx.ws.update(cx, |w, cx| w.quick_target_pick(0, cx));
    fx.ws.update(cx, |w, cx| w.quick_line("moved here", cx));
    fx.ws.update(cx, |w, cx| w.quick_submit(cx));
    cx.run_until_parked();
    let other = std::fs::read_to_string(fx.root.path().join("other.org")).unwrap();
    assert!(other.contains("** moved here"), "{other}");
    let tasks = std::fs::read_to_string(fx.root.path().join("tasks.org")).unwrap();
    assert!(!tasks.contains("moved here"), "{tasks}");
}

#[gpui_kit::test]
fn a_stale_target_search_is_dropped(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    open_form(&fx, cx);
    fx.ws.update(cx, |w, cx| {
        w.quick_target_search("tasks", cx);
        w.quick_target_search("other", cx);
    });
    cx.run_until_parked();
    let hits = fx.ws.read_with(cx, |w, _| w.quick_target_hits());
    assert!(!hits.is_empty() && hits.iter().all(|h| h.starts_with("other.org")), "{hits:?}");
}

#[gpui_kit::test]
fn the_press_does_not_activate_the_main_window(cx: &mut TestAppContext) {
    let fx = build(cx);
    install(&fx, cx, false, false);
    let active = |cx: &mut TestAppContext| cx.update_window(fx.win, |_, window, _| window.is_window_active()).unwrap();
    assert!(!active(cx), "another program has the focus: the main window starts inactive");
    open_form(&fx, cx);
    assert!(fx.ws.read_with(cx, |w, _| w.quick_window_open()));
    assert!(!active(cx), "the press never activates the main window");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.quick_main_raised()), 0);
}

/// #431: a click on a tag chip toggles it and leaves the text input with the focus, so typing and Esc still work.
#[gpui_kit::test]
fn a_chip_click_toggles_and_the_input_keeps_focus(cx: &mut TestAppContext) {
    let tpl = r#"{"key":"g","name":"G","entry":"entry","target":{"File":{"file":"tasks.org"}},"text":"* %^g%?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}"#;
    let fx = build_with(cx, tpl, "g");
    install(&fx, cx, false, false);
    open_form(&fx, cx);
    let quick = cx.windows().into_iter().find(|w| *w != fx.win).expect("the quick window");
    {
        let mut vcx = VisualTestContext::from_window(quick, cx);
        vcx.run_until_parked();
        vcx.simulate_keystrokes("tab"); // the whole form
        vcx.run_until_parked();
        vcx.simulate_resize(size(px(680.), px(600.))); // the test platform does not follow the form's own resize
        vcx.run_until_parked();
        let at = vcx.debug_bounds("quick-chip-0-home").expect("the chip is drawn").center();
        vcx.simulate_click(at, Default::default());
        vcx.run_until_parked();
        vcx.simulate_input("milk");
        vcx.run_until_parked();
    }
    fx.ws.read_with(cx, |w, _| {
        let f = w.quick_form().unwrap();
        assert_eq!(f.tags(0), ["home"]);
        assert_eq!(f.fields()[1].value, "milk", "typing still goes into the input");
    });
    VisualTestContext::from_window(quick, cx).simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!fx.ws.read_with(cx, |w, _| w.quick_window_open()), "Esc still hides");
}
