//! Plan 7, Task 10b: the filing engine for open buffers. A capture into an open file changes its buffer and
//! reaches disk only through `save_file`; a dirty buffer is never saved.
use en_app::capture::CapturePhase;
use en_app::outline_move::{set_before_door_write, write_log, Via};
use en_app::saving::{writes, Pause};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_store::OnDisk;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn put(path: &Path, text: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn template(key: &str, target: &str, flags: &str) -> String {
    format!(
        r#"{{"key":"{key}","name":"X","entry":"entry","target":{target},"text":"* %?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,{flags}}}"#
    )
}

fn settings(templates: &[String]) -> String {
    format!(r#"{{"capture_templates":[{}]}}"#, templates.join(","))
}

/// A `w` template into `file`'s `INBOX` heading, no padding.
fn inbox(file: &str) -> String {
    settings(&[template("w", &format!(r#"{{"Headline":{{"file":"{file}","headline":"INBOX"}}}}"#), r#""immediate_finish":false,"jump_to_captured":false"#)])
}

fn build(cx: &mut TestAppContext, files: &[(&str, &[u8])], open: &[&str], settings: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        put(&root.path().join(n), t);
    }
    put(&data.path().join("settings.json"), settings.as_bytes());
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
    let fx = Fx { win: win.into(), ws, root, _data: data };
    for n in open {
        fx.open(cx, n);
    }
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, n: &str) {
        let (ws, n) = (self.ws.clone(), n.to_string());
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> Vec<u8> {
        std::fs::read(self.path(n)).unwrap()
    }
    fn ed_of(&self, cx: &TestAppContext, rel: &str) -> Entity<en_editor::OrgEditor> {
        let full = self.path(rel);
        self.ws
            .read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned()))
            .expect("open editor")
    }
    fn buf(&self, cx: &TestAppContext, rel: &str) -> String {
        self.ed_of(cx, rel).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn dirty(&self, cx: &TestAppContext, rel: &str) -> bool {
        self.ed_of(cx, rel).read_with(cx, |e, cx| e.is_dirty(cx))
    }
    /// The user's own unsaved edit: `text` typed at `at`.
    fn type_at(&self, cx: &mut TestAppContext, rel: &str, at: usize, text: &str) {
        self.ed_of(cx, rel).update(cx, |e, cx| {
            e.set_point(at, cx);
            assert!(e.insert_at_point(text, cx));
        });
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
    fn start(&self, cx: &mut TestAppContext, key: &str, text: &str) {
        let (ws, key) = (self.ws.clone(), key.to_string());
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.capture_start(Some(&key), window, cx))).unwrap();
        cx.run_until_parked();
        if text.is_empty() {
            return;
        }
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
    fn state(&self, cx: &mut TestAppContext, rel: &str, f: impl FnOnce(&mut en_app::saving::FileState)) {
        let p = self.path(rel);
        self.ws.update(cx, |w, _| f(w.file_state_mut(&p).expect("file state")));
    }
}

fn door_writes(p: &Path) -> usize {
    write_log().iter().filter(|(q, v)| q == p && *v == Via::Door).count()
}

#[gpui_kit::test]
fn paused_or_saving_or_lossy_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], &["tasks.org"], &inbox("tasks.org"));
    let name = "tasks.org";
    let cases: Vec<(&str, Box<dyn Fn(&mut en_app::saving::FileState)>, String)> = vec![
        ("locked pause", Box::new(|s| s.pause = Some(Pause::Locked)), format!("{name} is being edited in Emacs; nothing was captured")),
        ("conflict pause", Box::new(|s| s.pause = Some(Pause::Conflict(OnDisk::Missing))), format!("{name} has unresolved changes on disk; nothing was captured")),
        ("saving", Box::new(|s| s.saving = true), format!("{name} is being saved; try again")),
        ("lossy", Box::new(|s| s.lossy = true), format!("{name} is not UTF-8 and is read-only; nothing was captured")),
    ];
    fx.start(cx, "w", "keep me");
    let panel = fx.panel_text(cx);
    for (what, set, msg) in cases {
        fx.state(cx, "tasks.org", |s| set(s));
        fx.finalize(cx);
        assert_eq!(fx.phase(cx), CapturePhase::Refused(msg.clone()), "{what}");
        assert_eq!(fx.echo(cx), msg, "{what}");
        assert!(fx.panel_open(cx), "{what}: panel stays open");
        assert_eq!(fx.panel_text(cx), panel, "{what}: text intact");
        assert_eq!(fx.buf(cx, "tasks.org"), "* INBOX\n", "{what}: buffer untouched");
        assert!(!fx.dirty(cx, "tasks.org"), "{what}");
        fx.state(cx, "tasks.org", |s| {
            s.pause = None;
            s.saving = false;
            s.lossy = false;
        });
    }
    // an Emacs lock file next to the open file
    std::os::unix::fs::symlink("nobody@host.1234:1", fx.path(".#tasks.org")).unwrap(); // gate: allowed
    fx.finalize(cx);
    assert_eq!(fx.phase(cx), CapturePhase::Refused(format!("{name} is being edited in Emacs; nothing was captured")));
    assert_eq!(fx.buf(cx, "tasks.org"), "* INBOX\n");
    assert_eq!(fx.disk("tasks.org"), b"* INBOX\n");
}

#[gpui_kit::test]
fn stale_version_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], &["tasks.org"], &inbox("tasks.org"));
    let (ed, c2) = (fx.ed_of(cx, "tasks.org"), cx.clone());
    set_before_door_write(Rc::new(move |_| {
        let mut c = c2.clone();
        ed.update(&mut c, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("typed in between\n", cx);
        });
    }));
    fx.file_one(cx, "w", "keep me");
    assert_eq!(fx.phase(cx), CapturePhase::Refused("tasks.org changed on disk; nothing was captured".into()));
    assert!(fx.panel_open(cx) && fx.panel_text(cx).contains("keep me"));
    assert_eq!(fx.buf(cx, "tasks.org"), "typed in between\n* INBOX\n", "the capture changed nothing");
    assert!(fx.dirty(cx, "tasks.org"));
    assert_eq!(fx.disk("tasks.org"), b"* INBOX\n");
}

#[gpui_kit::test]
fn open_file_never_door_written(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], &["tasks.org"], &inbox("tasks.org"));
    let before = writes();
    fx.file_one(cx, "w", "buy milk");
    assert!(fx.buf(cx, "tasks.org").contains("** buy milk\n"));
    assert_eq!(door_writes(&fx.path("tasks.org")), 0, "no door write for an open file: {:?}", write_log());
    assert_eq!(writes(), before + 1, "exactly one save, through save_file");
    assert!(write_log().contains(&(fx.path("tasks.org"), Via::Buffer)));
}

#[gpui_kit::test]
fn clean_open_target_saved(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* Z\n* INBOX\n** old\n")], &["tasks.org"], &inbox("tasks.org"));
    fx.file_one(cx, "w", "buy milk");
    let buf = fx.buf(cx, "tasks.org");
    assert!(buf.contains("** buy milk\n") && buf.starts_with("* Z\n* INBOX\n"), "{buf:?}");
    assert_eq!(fx.disk("tasks.org"), buf.as_bytes(), "the disk equals the buffer");
    assert!(!fx.dirty(cx, "tasks.org"));
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }), "{:?}", fx.phase(cx));
    assert!(!fx.panel_open(cx));
    assert_eq!(fx.echo(cx), "Captured to tasks.org under INBOX");
    // one undo step removes the entry, and the buffer is dirty again
    fx.ed_of(cx, "tasks.org").update(cx, |e, cx| e.undo(cx));
    assert_eq!(fx.buf(cx, "tasks.org"), "* Z\n* INBOX\n** old\n");
}

#[gpui_kit::test]
fn dirty_target_not_saved(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], &["tasks.org"], &inbox("tasks.org"));
    fx.type_at(cx, "tasks.org", 0, "mine\n");
    let before = writes();
    fx.file_one(cx, "w", "buy milk");
    let buf = fx.buf(cx, "tasks.org");
    assert!(buf.starts_with("mine\n* INBOX\n") && buf.contains("** buy milk\n"), "{buf:?}");
    assert_eq!(fx.disk("tasks.org"), b"* INBOX\n", "the disk is unchanged");
    assert!(fx.dirty(cx, "tasks.org"));
    assert_eq!(writes(), before, "no save happened");
    assert_eq!(door_writes(&fx.path("tasks.org")), 0);
    assert_eq!(fx.echo(cx), "Captured to tasks.org (unsaved: the file has other changes)");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }));
    assert!(!fx.panel_open(cx), "the text is in the buffer, so the panel closes");
    // the buffer's FileState still expects the old disk and has no pause
    assert!(fx.ws.read_with(cx, |w, _| w.file_state(&fx.path("tasks.org")).unwrap().pause.is_none()));
}

#[gpui_kit::test]
fn dirty_target_one_undo_step(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n")], &["tasks.org"], &inbox("tasks.org"));
    fx.type_at(cx, "tasks.org", 0, "mine\n");
    fx.file_one(cx, "w", "buy milk");
    assert!(fx.buf(cx, "tasks.org").contains("** buy milk\n"));
    fx.ed_of(cx, "tasks.org").update(cx, |e, cx| e.undo(cx));
    assert_eq!(fx.buf(cx, "tasks.org"), "mine\n* INBOX\n", "one undo removes only the entry; the user's edit stays");
    assert!(fx.dirty(cx, "tasks.org"));
}

#[gpui_kit::test]
fn crlf_buffer_takes_crlf(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\r\n** old\r\n")], &["tasks.org"], &inbox("tasks.org"));
    // multi-line text typed in the panel (LF)
    fx.start(cx, "w", "buy\n- milk\n- eggs");
    fx.finalize(cx);
    let buf = fx.buf(cx, "tasks.org");
    assert!(buf.contains("** buy\r\n- milk\r\n- eggs"), "{buf:?}");
    assert_eq!(buf.matches('\n').count(), buf.matches("\r\n").count(), "every newline is CRLF: {buf:?}");
    assert_eq!(fx.disk("tasks.org"), buf.as_bytes());
}

#[gpui_kit::test]
fn datetree_and_olp_targets(cx: &mut TestAppContext) {
    let tpls = settings(&[
        template("j", r#"{"Datetree":{"file":"j.org"}}"#, r#""immediate_finish":false,"jump_to_captured":false"#),
        template("o", r#"{"Olp":{"file":"o.org","path":["A","B"]}}"#, r#""immediate_finish":false,"jump_to_captured":false"#),
    ]);
    let fx = build(cx, &[("j.org", b"* misc\n"), ("o.org", b"* A\n** B\n** C\n")], &["j.org", "o.org"], &tpls);
    // the buffers differ from the index: the user typed above the headings
    fx.type_at(cx, "j.org", 0, "mine\n");
    fx.type_at(cx, "o.org", 0, "* Zero\n");
    fx.file_one(cx, "j", "diary");
    let j = fx.buf(cx, "j.org");
    assert!(j.starts_with("mine\n* misc\n") && j.contains("2026-11-21"), "{j:?}");
    assert!(j.trim_end().ends_with("diary") && j.contains("\n**** diary\n"), "{j:?}");
    assert_eq!(fx.disk("j.org"), b"* misc\n", "dirty: not saved");
    fx.file_one(cx, "o", "deep");
    let o = fx.buf(cx, "o.org");
    assert_eq!(o, "* Zero\n* A\n** B\n*** deep\n** C\n", "{o:?}");
}

#[gpui_kit::test]
fn heading_target_by_title_not_by_offset(cx: &mut TestAppContext) {
    let fx = build(cx, &[("tasks.org", b"* INBOX\n** old\n")], &["tasks.org"], &inbox("tasks.org"));
    // a heading inserted above in the open buffer: every cached offset of the index is wrong now
    fx.type_at(cx, "tasks.org", 0, "* Above\n** kid\n");
    fx.file_one(cx, "w", "buy milk");
    let buf = fx.buf(cx, "tasks.org");
    assert_eq!(buf, "* Above\n** kid\n* INBOX\n** old\n** buy milk\n", "{buf:?}");
    let (cx_events, _) = (fx.echo(cx), ());
    assert_eq!(cx_events, "Captured to tasks.org (unsaved: the file has other changes)");
}

#[gpui_kit::test]
fn immediate_finish_and_jump(cx: &mut TestAppContext) {
    let tpls = settings(&[
        template("i", r#"{"Headline":{"file":"a.org","headline":"INBOX"}}"#, r#""immediate_finish":true,"jump_to_captured":false"#),
        template("j", r#"{"Headline":{"file":"b.org","headline":"INBOX"}}"#, r#""immediate_finish":true,"jump_to_captured":true"#),
    ]);
    let fx = build(cx, &[("a.org", b"* INBOX\n"), ("b.org", b"* Z\n* INBOX\n"), ("c.org", b"* C\n")], &["a.org", "c.org"], &tpls);
    // `i`: files at once into the open buffer; no panel, no typing, no jump
    fx.start(cx, "i", "");
    assert!(!fx.panel_open(cx), "filed at once");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }), "{:?}", fx.phase(cx));
    assert!(fx.buf(cx, "a.org").contains("** \n") || fx.buf(cx, "a.org").len() > "* INBOX\n".len(), "{:?}", fx.buf(cx, "a.org"));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.capture_filed_count(Path::new("a.org"))), 1);
    // `j`: into a closed file, then the file opens on the new entry; the jump writes nothing
    let before = fx.disk("c.org");
    fx.start(cx, "j", "");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }), "{:?}", fx.phase(cx));
    cx.run_until_parked();
    let (path, text, point) = fx.ws.read_with(cx, |w, cx| {
        let e = w.editor().expect("an editor").read(cx);
        (e.path(cx).cloned(), e.text(cx).to_string(), e.point())
    });
    assert_eq!(path, Some(fx.path("b.org")));
    let line_start = text[..point].rfind('\n').map_or(0, |i| i + 1);
    assert!(text[line_start..].starts_with("** "), "the point is on the new entry: {text:?} at {point}");
    assert_eq!(fx.disk("c.org"), before);
    assert_eq!(door_writes(&fx.path("a.org")), 0);
}
