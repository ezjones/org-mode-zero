//! Plan 7, Task 10a: the filing engine for closed and new files.
use en_app::capture::CapturePhase;
use en_app::outline_move::{set_before_door_write, write_log, Via};
use en_app::workspace::{Args, Workspace};
use en_editor::MotionEvent;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
    events: Rc<RefCell<Vec<MotionEvent>>>,
    _sub: gpui_kit::Subscription,
}

fn build(cx: &mut TestAppContext, files: &[(&str, &[u8])], settings: Option<&str>) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        let p = root.path().join(n);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap(); // gate: allowed
        std::fs::write(p, t).unwrap(); // gate: allowed
    }
    if let Some(s) = settings {
        put(&data.path().join("settings.json"), s);
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, _| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
    });
    let events: Rc<RefCell<Vec<MotionEvent>>> = Default::default();
    let log = events.clone();
    let sub = cx.update(|cx| cx.subscribe(&ws, move |_, ev: &MotionEvent, _| log.borrow_mut().push(ev.clone())));
    Fx { win: win.into(), ws, root, _data: data, events, _sub: sub }
}

impl Fx {
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> Vec<u8> {
        std::fs::read(self.path(n)).unwrap()
    }
    fn phase(&self, cx: &TestAppContext) -> CapturePhase {
        self.ws.read_with(cx, |w, _| w.capture_phase())
    }
    fn echo(&self, cx: &TestAppContext) -> String {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()).unwrap_or_default())
    }
    fn panel_open(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.capture_editor().is_some())
    }
    fn panel_text(&self, cx: &TestAppContext) -> String {
        let p = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
        p.read_with(cx, |e, cx| e.text(cx).to_string())
    }
    /// Opens template `key` and types `text` at the caret.
    fn start(&self, cx: &mut TestAppContext, key: &str, text: &str) {
        let (ws, key) = (self.ws.clone(), key.to_string());
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.capture_start(Some(&key), window, cx))).unwrap();
        cx.run_until_parked();
        let p = self.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel opened");
        p.update(cx, |e, cx| {
            e.insert_at_point(text, cx);
        });
        cx.run_until_parked();
    }
    fn finalize(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("capture::finalize", window, cx).unwrap())).unwrap();
        cx.run_until_parked();
    }
    fn file_one(&self, cx: &mut TestAppContext, key: &str, text: &str) {
        self.start(cx, key, text);
        self.finalize(cx);
    }
    fn filed_events(&self) -> Vec<(PathBuf, Option<usize>)> {
        self.events
            .borrow()
            .iter()
            .filter_map(|e| match e {
                MotionEvent::CaptureFiled { file, heading_offset } => Some((file.clone(), *heading_offset)),
                _ => None,
            })
            .collect()
    }
}

/// `new` is `orig` with one block inserted: they share a prefix and a suffix that together cover `orig`.
fn pure_insert(orig: &[u8], new: &[u8]) -> Vec<u8> {
    assert!(new.len() > orig.len(), "something was inserted");
    let p = orig.iter().zip(new).take_while(|(a, b)| a == b).count();
    let s = orig.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
    assert!(p + s >= orig.len(), "orig is new minus one inserted block\norig {orig:?}\nnew {new:?}");
    let ins = &new[p.min(orig.len())..new.len() - (orig.len() - p.min(orig.len()))];
    ins.to_vec()
}

#[gpui_kit::test]
fn closed_target_inserts(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* Z\n- keep\n")], None);
    fx.file_one(cx, "t", "buy milk");
    let now = String::from_utf8(fx.disk("tasks.org")).unwrap();
    assert!(now.starts_with("* Z\n- keep\n"), "{now:?}");
    assert_eq!(now.matches("* INBOX\n").count(), 1, "{now:?}");
    assert!(now.contains("** buy milk\n"), "{now:?}");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }), "{:?}", fx.phase(cx));
    assert!(!fx.panel_open(cx), "panel closed after filing");
    assert_eq!(fx.echo(cx), "Captured to tasks.org under INBOX");
    // the existing heading is reused the second time
    fx.file_one(cx, "t", "second");
    let now = String::from_utf8(fx.disk("tasks.org")).unwrap();
    assert_eq!(now.matches("* INBOX\n").count(), 1, "{now:?}");
    assert!(now.contains("** second\n"), "{now:?}");
}

#[gpui_kit::test]
fn capture_is_pure_insert(cx: &mut TestAppContext) {
    let kinds: Vec<(&str, Vec<u8>)> = vec![
        ("lf", b"* Z\n* INBOX\n** old\n".to_vec()),
        ("crlf", b"* Z\r\n* INBOX\r\n** old\r\n".to_vec()),
        ("bom", b"\xEF\xBB\xBF* Z\n* INBOX\n".to_vec()),
        ("no final newline", b"* Z\n* INBOX".to_vec()),
        ("empty", Vec::new()),
        ("no heading", b"just text\n".to_vec()),
    ];
    for (name, orig) in kinds {
        let fx = build(cx, &[("tasks.org", &orig)], None);
        fx.file_one(cx, "t", "buy milk");
        let now = fx.disk("tasks.org");
        let ins = pure_insert(&orig, &now);
        let ins = String::from_utf8(ins).unwrap();
        assert!(ins.contains("buy milk"), "{name}: {ins:?}");
        if name == "crlf" {
            assert!(!ins.replace("\r\n", "").contains('\n'), "{name}: bare LF in {ins:?}");
        } else {
            assert!(!ins.contains('\r'), "{name}: {ins:?}");
        }
        if name == "bom" {
            assert!(now.starts_with(b"\xEF\xBB\xBF* Z"), "BOM never moved");
        }
        assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }), "{name}: {:?}", fx.phase(cx));
    }
}

#[gpui_kit::test]
fn closed_target_checks_hash(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], None);
    let p = fx.path("tasks.org");
    set_before_door_write(Rc::new(move |_| std::fs::write(&p, "* INBOX\n* external\n").unwrap())); // gate: allowed
    fx.file_one(cx, "t", "buy milk");
    assert_eq!(fx.disk("tasks.org"), b"* INBOX\n* external\n");
    match fx.phase(cx) {
        CapturePhase::Refused(m) => assert_eq!(m, "tasks.org changed on disk; nothing was captured"),
        other => panic!("{other:?}"),
    }
    assert!(fx.panel_open(cx));
    assert!(fx.panel_text(cx).contains("buy milk"));
    assert!(write_log().is_empty());
    assert!(fx.filed_events().is_empty());
}

#[gpui_kit::test]
fn locked_target_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], None);
    std::os::unix::fs::symlink("nobody@host.1234:1", fx.path(".#tasks.org")).unwrap(); // gate: allowed
    fx.file_one(cx, "t", "buy milk");
    assert_eq!(fx.phase(cx), CapturePhase::Refused("tasks.org is being edited in Emacs; nothing was captured".into()));
    assert_eq!(fx.disk("tasks.org"), b"* INBOX\n");
    assert!(fx.panel_open(cx) && fx.panel_text(cx).contains("buy milk"));
    assert!(write_log().is_empty());
}

#[gpui_kit::test]
fn refused_keeps_panel_and_text(cx: &mut TestAppContext) {
    // changed on disk, locked, missing: each leaves the panel open with the text, and a retry can file it.
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], None);
    fx.start(cx, "t", "keep me");
    let text = fx.panel_text(cx);
    // 1. locked
    let lock = fx.path(".#tasks.org");
    std::os::unix::fs::symlink("nobody@host.1234:1", &lock).unwrap(); // gate: allowed
    fx.finalize(cx);
    assert!(matches!(fx.phase(cx), CapturePhase::Refused(_)));
    assert!(fx.panel_open(cx));
    assert_eq!(fx.panel_text(cx), text);
    std::fs::remove_file(&lock).unwrap(); // gate: allowed
    // 2. missing
    let t = fx.path("tasks.org");
    std::fs::rename(&t, fx.path("gone.org")).unwrap(); // gate: allowed
    fx.finalize(cx);
    assert_eq!(fx.phase(cx), CapturePhase::Refused("tasks.org does not exist; nothing was captured".into()));
    assert_eq!(fx.panel_text(cx), text);
    std::fs::rename(fx.path("gone.org"), &t).unwrap(); // gate: allowed
    // 3. the retry files it
    fx.finalize(cx);
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }), "{:?}", fx.phase(cx));
    assert!(String::from_utf8(fx.disk("tasks.org")).unwrap().contains("** keep me\n"));
    assert!(!fx.panel_open(cx));
}

#[gpui_kit::test]
fn closed_write_fails_panel_stays(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let fx = build(cx, &[("sub/tasks.org", b"* INBOX\n")], Some(&one_template("w", r#"{"Headline":{"file":"sub/tasks.org","headline":"INBOX"}}"#)));
    let dir = fx.path("sub");
    fx.start(cx, "w", "keep me");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap(); // gate: allowed
    fx.finalize(cx);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap(); // gate: allowed
    match fx.phase(cx) {
        CapturePhase::Refused(m) => assert!(m.starts_with("Could not save tasks.org") && m.ends_with("nothing was captured"), "{m}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(fx.disk("sub/tasks.org"), b"* INBOX\n");
    assert!(fx.panel_open(cx) && fx.panel_text(cx).contains("keep me"));
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["tasks.org".to_string()], "no temp file left");
    assert!(fx.filed_events().is_empty());
}

#[gpui_kit::test]
fn file_opened_during_filing(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], None);
    let (ws, win, c2) = (fx.ws.clone(), fx.win, cx.clone());
    set_before_door_write(Rc::new(move |_| {
        let mut c = c2.clone();
        c.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("tasks.org"), window, cx))).unwrap();
    }));
    fx.file_one(cx, "t", "buy milk");
    assert_eq!(fx.phase(cx), CapturePhase::Refused("tasks.org is being opened; try again".into()));
    assert_eq!(fx.disk("tasks.org"), b"* INBOX\n");
    assert!(fx.panel_open(cx) && fx.panel_text(cx).contains("buy milk"));
    assert!(write_log().is_empty());
}

#[gpui_kit::test]
fn tab_loaded_old_bytes_conflicts_on_save(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], Some(r#"{"autosave":false}"#));
    let (ws, win, c2) = (fx.ws.clone(), fx.win, cx.clone());
    // The seam runs right after the door write is dispatched and makes the tab read the old bytes first.
    en_app::capture_file::set_during_door_write(Rc::new(move |_| {
        let mut c = c2.clone();
        c.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("tasks.org"), window, cx))).unwrap();
        c.run_until_parked(); // the tab finishes reading (the old bytes) before the door write is dispatched
    }));
    fx.file_one(cx, "t", "buy milk");
    cx.run_until_parked();
    assert!(String::from_utf8(fx.disk("tasks.org")).unwrap().contains("** buy milk\n"), "the entry is on disk");
    let p = fx.path("tasks.org");
    let ed = fx.ws.read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|x| x.read(cx).path() == Some(p.as_path())).and_then(|x| x.read(cx).editor().cloned())).expect("tab");
    let loaded_old = !ed.read_with(cx, |e, cx| e.text(cx).to_string()).contains("buy milk");
    assert!(loaded_old, "the seam makes the tab read the old bytes");
    ed.update(cx, |e, cx| {
        e.insert_at_point("# mine\n", cx);
    });
    let ws = fx.ws.clone();
    let task = cx.update_window(fx.win, |_, _, cx| ws.update(cx, |w, cx| w.save_file(&p, en_app::saving::Why::Command, cx))).unwrap();
    cx.run_until_parked();
    let _ = cx.foreground_executor().block_test(task);
    let disk = String::from_utf8(fx.disk("tasks.org")).unwrap();
    assert!(disk.contains("** buy milk\n"), "the captured entry is never overwritten: {disk:?}");
    assert!(!disk.contains("# mine"), "the stale tab's save was a conflict, not a write: {disk:?}");
    assert!(matches!(fx.ws.read_with(cx, |w, _| w.file_state(&p).unwrap().pause.clone()), Some(en_app::saving::Pause::Conflict(_))));
}

fn one_template(key: &str, target: &str) -> String {
    format!(
        r#"{{"capture_templates":[{{"key":"{key}","name":"X","entry":"entry","target":{target},"text":"* %?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}}]}}"#
    )
}

#[gpui_kit::test]
fn head_new_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("dailies/old.org", b"* old\n")], None);
    fx.file_one(cx, "d", "standup");
    let new = String::from_utf8(fx.disk("dailies/2026-11-21.org")).unwrap();
    assert!(new.starts_with(":PROPERTIES:\n:ID:       "), "{new:?}");
    assert!(new.contains("\n:END:\n#+title: 2026-11-21\n\n* 14:03 standup\n"), "{new:?}");
    assert_eq!(fx.echo(cx), "Captured to 2026-11-21.org");
    // the second capture of the day goes into the same file
    fx.file_one(cx, "d", "again");
    let new = String::from_utf8(fx.disk("dailies/2026-11-21.org")).unwrap();
    assert_eq!(new.matches("#+title:").count(), 1, "{new:?}");
    assert!(new.ends_with("* 14:03 standup\n* 14:03 again\n"), "{new:?}");
}

#[gpui_kit::test]
fn head_new_file_refusals(cx: &mut TestAppContext) {
    // a missing folder
    let fx = build(cx, &[("a.org", b"* a\n")], None);
    fx.file_one(cx, "d", "standup");
    assert_eq!(fx.phase(cx), CapturePhase::Refused("dailies/ does not exist; nothing was captured".into()));
    assert!(!fx.path("dailies").exists(), "no directory is ever created");
    assert!(fx.panel_open(cx) && fx.panel_text(cx).contains("standup"));
    // names outside the org folder
    for pat in ["../x.org", "/tmp/x.org", ".hidden.org", "x.txt", "sub/../../x.org"] {
        let tpl = one_template("h", &format!(r#"{{"Head":{{"pattern":"{pat}","head":""}}}}"#));
        let fx = build(cx, &[("a.org", b"* a\n")], Some(&tpl));
        fx.file_one(cx, "h", "standup");
        assert_eq!(fx.phase(cx), CapturePhase::Refused(format!("{pat} is not a file in the org folder; nothing was captured")), "{pat}");
        let mut names: Vec<_> = std::fs::read_dir(fx.root.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, vec!["a.org".to_string()], "{pat}: nothing created");
        assert!(!fx.root.path().parent().unwrap().join("x.org").exists());
    }
}

#[gpui_kit::test]
fn missing_target_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", b"* a\n")], None);
    fx.file_one(cx, "t", "buy milk");
    assert_eq!(fx.phase(cx), CapturePhase::Refused("tasks.org does not exist; nothing was captured".into()));
    assert!(!fx.path("tasks.org").exists());
    assert!(fx.panel_open(cx));
}

#[gpui_kit::test]
fn counts_per_target(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n"), ("dailies/x.org", b"* x\n")], None);
    let count = |cx: &TestAppContext, f: &str| fx.ws.read_with(cx, |w, _| w.capture_filed_count(Path::new(f)));
    assert_eq!(count(cx, "tasks.org"), 0);
    fx.file_one(cx, "t", "one");
    assert_eq!(count(cx, "tasks.org"), 1);
    fx.file_one(cx, "t", "two");
    assert_eq!(count(cx, "tasks.org"), 2);
    fx.file_one(cx, "d", "daily");
    assert_eq!(count(cx, "tasks.org"), 2);
    assert_eq!(count(cx, "dailies/2026-11-21.org"), 1);
}

#[gpui_kit::test]
fn phase_filing_then_filed(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* Z\n* INBOX\n")], None);
    let seen: Rc<RefCell<Vec<(CapturePhase, Vec<u8>)>>> = Rc::default();
    let (s2, c2, ws, p) = (seen.clone(), cx.clone(), fx.ws.clone(), fx.path("tasks.org"));
    set_before_door_write(Rc::new(move |_| {
        s2.borrow_mut().push((ws.read_with(&c2, |w, _| w.capture_phase()), std::fs::read(&p).unwrap()));
    }));
    fx.file_one(cx, "t", "buy milk");
    let seen = seen.borrow();
    assert_eq!(seen.len(), 1);
    assert!(matches!(&seen[0].0, CapturePhase::Filing { target } if target.rel == Path::new("tasks.org")), "{:?}", seen[0].0);
    assert_eq!(seen[0].1, b"* Z\n* INBOX\n", "not yet written when Filing is set");
    let now = String::from_utf8(fx.disk("tasks.org")).unwrap();
    let inbox = now.find("* INBOX").unwrap();
    assert_eq!(fx.filed_events(), vec![(fx.path("tasks.org"), Some(inbox))]);
    match fx.phase(cx) {
        CapturePhase::Filed { target } => {
            assert_eq!(target.rel, PathBuf::from("tasks.org"));
            assert_eq!(target.olpath, vec!["INBOX".to_string()]);
            assert_eq!(target.sidebar_key, "file:tasks.org");
        }
        other => panic!("{other:?}"),
    }
}

#[gpui_kit::test]
fn no_door_write_for_index_cache_only(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], None);
    fx.file_one(cx, "t", "buy milk");
    assert_eq!(write_log(), vec![(fx.path("tasks.org"), Via::Door)], "the target file, once, through the door");
    let names: Vec<_> = std::fs::read_dir(fx.root.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["tasks.org".to_string()], "no temp or stray files");
}

#[gpui_kit::test]
fn typing_while_filing_is_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], None);
    let (ws, c2) = (fx.ws.clone(), cx.clone());
    let typed = Rc::new(std::cell::Cell::new(None));
    let t2 = typed.clone();
    en_app::capture_file::set_during_door_write(Rc::new(move |_| {
        let mut c = c2.clone();
        let ed = ws.read_with(&c, |w, _| w.capture_editor().cloned()).expect("panel is open while filing");
        t2.set(Some(ed.update(&mut c, |e, cx| e.insert_at_point(" LATE", cx))));
    }));
    fx.file_one(cx, "t", "buy milk");
    cx.run_until_parked();
    assert_eq!(typed.get(), Some(false), "the panel refuses typing while filing");
    let disk = String::from_utf8(fx.disk("tasks.org")).unwrap();
    assert!(disk.contains("** buy milk\n") && !disk.contains("LATE"), "{disk:?}");
}

#[gpui_kit::test]
fn panel_editable_again_after_refusal(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], None);
    let (ws, win, c2) = (fx.ws.clone(), fx.win, cx.clone());
    let typed = Rc::new(std::cell::Cell::new(None));
    let t2 = typed.clone();
    set_before_door_write(Rc::new(move |_| {
        let mut c = c2.clone();
        let ed = ws.read_with(&c, |w, _| w.capture_editor().cloned()).expect("panel");
        t2.set(Some(ed.update(&mut c, |e, cx| e.insert_at_point(" LATE", cx))));
        let ws2 = ws.clone();
        c.update_window(win, |_, window, cx| ws2.update(cx, |w, cx| w.open_file(Path::new("tasks.org"), window, cx))).unwrap();
    }));
    fx.file_one(cx, "t", "buy milk");
    assert!(matches!(fx.phase(cx), CapturePhase::Refused(_)));
    assert_eq!(typed.get(), Some(false));
    let before = fx.panel_text(cx);
    assert!(before.contains("buy milk") && !before.contains("LATE"), "{before:?}");
    let ed = fx.ws.read_with(cx, |w, _| w.capture_editor().cloned()).unwrap();
    assert!(ed.update(cx, |e, cx| e.insert_at_point("!", cx)), "editable again after the refusal");
    assert!(fx.panel_text(cx).contains('!'));
}
