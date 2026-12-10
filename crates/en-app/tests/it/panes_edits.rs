//! Plan 10, Task 4c: captures, refiles and agenda edits into a file shown in two panes.
use en_app::agenda_view::ViewId;
use en_app::capture::CapturePhase;
use en_app::outline_move::{set_before_door_write, write_log, Basis, DestRef, HeadingRef, MoveOutcome, Via};
use en_app::panes::SplitDir;
use en_app::saving::{writes, AUTOSAVE_MS};
use en_app::workspace::{Args, Workspace};
use en_editor::OrgEditor;
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::Date;
use org_index::Span;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const TODAY: Date = Date { year: 2026, month: 11, day: 21 };
const CAPTURE: &str = r#"{"capture_default":"w","capture_templates":[{"key":"w","name":"X","entry":"entry","target":{"File":{"file":"inbox.org"}},"text":"* %?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}]}"#;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

/// Opens each of `open` in order (the last is active).
fn build(cx: &mut TestAppContext, files: &[(&str, &str)], open: &[&str], settings: Option<&str>) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        put(&root.path().join(n), t.as_bytes());
    }
    if let Some(s) = settings {
        put(&data.path().join("settings.json"), s.as_bytes());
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
    ws.update(cx, |w, cx| {
        w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 }));
        w.set_preset(Preset::Emacs, cx);
    });
    let fx = Fx { win: win.into(), ws, root, _data: data };
    for n in open {
        let ws = fx.ws.clone();
        cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fx
}

impl Fx {
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> String {
        std::fs::read_to_string(self.path(n)).unwrap()
    }
    /// The editors showing `n`, in open order.
    fn views(&self, n: &str, cx: &mut TestAppContext) -> Vec<Entity<OrgEditor>> {
        let p = self.path(n);
        self.ws.read_with(cx, |w, cx| w.views_of(&p, cx).iter().map(|t| t.read(cx).editor().cloned().expect("editor")).collect())
    }
    /// Splits the focused view (of `n`) to the right and returns both views of `n`.
    fn split(&self, n: &str, cx: &mut TestAppContext) -> (Entity<OrgEditor>, Entity<OrgEditor>) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.split_pane(SplitDir::Right, window, cx))).unwrap();
        cx.run_until_parked();
        let v = self.views(n, cx);
        assert_eq!(v.len(), 2, "two views of {n}");
        (v[0].clone(), v[1].clone())
    }
    fn focus(&self, ed: &Entity<OrgEditor>, cx: &mut TestAppContext) {
        // Focus listeners run only in an active window.
        cx.update_window(self.win, |_, window, _| window.activate_window()).unwrap();
        cx.run_until_parked();
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        let active = self.ws.read_with(cx, |w, _| w.editor().map(|e| e.entity_id()));
        assert_eq!(active, Some(ed.entity_id()), "that view is the active one");
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn echo(&self, cx: &TestAppContext) -> String {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()).unwrap_or_default())
    }
    fn phase(&self, cx: &TestAppContext) -> CapturePhase {
        self.ws.read_with(cx, |w, _| w.capture_phase())
    }
    /// Opens the capture template and types `text` at the caret.
    fn capture(&self, cx: &mut TestAppContext, text: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.capture_start(Some("w"), window, cx))).unwrap();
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
    fn head(&self, cx: &mut TestAppContext, rel: &str, idx: usize) -> HeadingRef {
        let full = self.path(rel);
        self.ws.read_with(cx, |w, cx| w.buffer_heading_ref(&full, idx, cx)).expect("buffer ref")
    }
}

fn text(ed: &Entity<OrgEditor>, cx: &mut TestAppContext) -> String {
    ed.read_with(cx, |e, cx| e.text(cx).to_string())
}

fn folded(ed: &Entity<OrgEditor>, head: usize, cx: &mut TestAppContext) -> bool {
    ed.read_with(cx, |e, _| e.view().head_folds(head..head + 1)[0].local == org_view::Local::Folded)
}

#[gpui_kit::test]
fn capture_into_file_shown_twice(cx: &mut TestAppContext) {
    let fx = build(cx, &[("inbox.org", "* A\n")], &["inbox.org"], Some(CAPTURE));
    let (a, b) = fx.split("inbox.org", cx);
    let other = {
        let p = fx.path("inbox.org");
        fx.ws.read_with(cx, |w, cx| w.views_of(&p, cx)[1].entity_id())
    };
    fx.capture(cx, "buy milk\nbody");
    // Between the preflight and the apply, the other view of the file takes focus.
    let (ws, c) = (fx.ws.clone(), cx.clone());
    set_before_door_write(Rc::new(move |_| {
        let mut c = c.clone();
        ws.update(&mut c, |w, cx| w.panel_focused(other, cx));
    }));
    let before = writes();
    fx.finalize(cx);
    let now = fx.ws.read_with(cx, |w, cx| w.view_for(&fx.path("inbox.org"), cx).map(|e| e.entity_id()));
    assert_eq!(now, Some(b.entity_id()), "the focus did move");
    assert!(matches!(fx.phase(cx), CapturePhase::Filed { .. }), "{:?}", fx.phase(cx));
    assert_eq!(fx.echo(cx), "Captured to inbox.org");
    assert_eq!(text(&a, cx).matches("* buy milk\nbody\n").count(), 1);
    assert!(folded(&a, 1, cx) && folded(&b, 1, cx), "folded in both views");
    assert_eq!(writes(), before + 1);
    assert_eq!(fx.disk("inbox.org"), text(&a, cx));
}

#[gpui_kit::test]
fn refile_into_open_target_with_two_views(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\nbody\n* Y\n"), ("b.org", "* T\n")], &["a.org", "b.org"], None);
    let (first, second) = fx.split("b.org", cx);
    let (x, t) = (fx.head(cx, "a.org", 0), fx.head(cx, "b.org", 0));
    let other = {
        let p = fx.path("b.org");
        fx.ws.read_with(cx, |w, cx| w.views_of(&p, cx)[1].entity_id())
    };
    let task = fx.ws.update(cx, |w, cx| w.move_heading(x, DestRef::Into(t), cx));
    // Between the preflight and the apply, the other view of the target takes focus.
    fx.ws.update(cx, |w, cx| w.panel_focused(other, cx));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), MoveOutcome::Moved);
    assert_eq!(write_log(), vec![(fx.path("b.org"), Via::Buffer), (fx.path("a.org"), Via::Buffer)]);
    assert_eq!(text(&second, cx), "* T\n** X\nbody\n");
    assert!(folded(&first, 1, cx) && folded(&second, 1, cx), "folded in both views");
    fx.focus(&second, cx);
    fx.keys(cx, "ctrl-/");
    assert_eq!(text(&first, cx), "* T\n");
    assert_eq!(second.read_with(cx, |e, _| e.kill_ring().entries().first().map(|s| s.to_string())).as_deref(), Some("** X\nbody\n"));
}

#[gpui_kit::test]
fn capture_refused_when_any_view_narrowed_outside(cx: &mut TestAppContext) {
    let fx = build(cx, &[("inbox.org", "* A\n* B\n")], &["inbox.org"], Some(CAPTURE));
    let (a, b) = fx.split("inbox.org", cx);
    // The capture appends at the end of the file, outside the second view's narrowing to `A`.
    b.update(cx, |e, cx| e.narrow_to_heading(0, cx));
    cx.run_until_parked();
    fx.focus(&a, cx);
    fx.capture(cx, "buy milk");
    let before = writes();
    fx.finalize(cx);
    let m = "inbox.org is narrowed; widen it first; nothing was captured";
    assert_eq!(fx.phase(cx), CapturePhase::Refused(m.into()));
    assert_eq!(fx.echo(cx), m);
    assert_eq!(text(&a, cx), "* A\n* B\n");
    assert_eq!(fx.disk("inbox.org"), "* A\n* B\n");
    assert_eq!(writes(), before);
}

#[gpui_kit::test]
fn agenda_todo_into_open_file_with_two_views(cx: &mut TestAppContext) {
    let src = "* TODO Task\nSCHEDULED: <2026-11-21 Sat>\n";
    let fx = build(cx, &[("tasks.org", src)], &["tasks.org"], None);
    let (a, b) = fx.split("tasks.org", cx);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_agenda(ViewId::Agenda { start: TODAY, span: Span::Week }, window, cx))).unwrap();
    cx.run_until_parked();
    let before = writes();
    fx.keys(cx, "t");
    let done = "* DONE Task\n";
    assert!(text(&a, cx).starts_with(done), "{:?}", text(&a, cx));
    assert!(text(&b, cx).starts_with(done));
    cx.executor().advance_clock(Duration::from_millis(AUTOSAVE_MS + 100));
    cx.run_until_parked();
    assert_eq!(writes(), before + 1, "one save");
    assert_eq!(fx.disk("tasks.org"), text(&a, cx));
    b.update(cx, |e, cx| e.undo(cx));
    cx.run_until_parked();
    assert_eq!(text(&a, cx), src, "one undo step");
}

/// The closed side of a move: the first heading of `rel`, with its disk state as the basis.
fn closed_head(fx: &Fx, rel: &str, title: &str) -> HeadingRef {
    let path = fx.path(rel);
    let l = org_store::load(&path).unwrap();
    let mtime = l.disk.mtime.unwrap().duration_since(std::time::UNIX_EPOCH).unwrap();
    let basis = Basis::Disk { len: l.disk.len, mtime: (mtime.as_secs(), mtime.subsec_nanos()) };
    HeadingRef { path, offset: 0, olpath: vec![title.into()], basis }
}

#[gpui_kit::test]
fn refile_refused_when_target_closed_before_apply(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\nbody\n"), ("b.org", "* T\n")], &["b.org"], None);
    fx.split("b.org", cx);
    let (x, t) = (closed_head(&fx, "a.org", "X"), fx.head(cx, "b.org", 0));
    // Between the preflight and the apply, every view of the target is closed.
    let (ws, c, win) = (fx.ws.clone(), cx.clone(), fx.win);
    set_before_door_write(Rc::new(move |_| {
        let mut c = c.clone();
        for _ in 0..2 {
            let ws = ws.clone();
            c.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.close_tab(window, cx))).unwrap();
        }
    }));
    let task = fx.ws.update(cx, |w, cx| w.move_heading(x, DestRef::Into(t), cx));
    cx.run_until_parked();
    assert!(fx.views("b.org", cx).is_empty(), "the target was closed");
    assert_eq!(cx.foreground_executor().block_test(task), MoveOutcome::Refused("The outline changed; nothing was moved".into()));
    assert_eq!(write_log(), vec![]);
    assert_eq!(fx.disk("a.org"), "* X\nbody\n");
    assert_eq!(fx.disk("b.org"), "* T\n");
}

#[gpui_kit::test]
fn refile_keeps_no_closed_view_alive(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\nbody\n"), ("b.org", "* T\n")], &["b.org"], None);
    fx.split("b.org", cx);
    let (x, t) = (closed_head(&fx, "a.org", "X"), fx.head(cx, "b.org", 0));
    let held = {
        let p = fx.path("b.org");
        fx.ws.read_with(cx, |w, cx| w.view_for(&p, cx).expect("view").downgrade())
    };
    let task = fx.ws.update(cx, |w, cx| w.move_heading(x, DestRef::Into(t), cx));
    // The view the preflight used is closed while the other one remains: the move must not keep it.
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.close_tab(window, cx))).unwrap();
    // A closed view is released with the frames that drew it, before the move has run.
    cx.update_window(fx.win, |_, window, cx| {
        window.draw(cx).clear(cx);
        window.draw(cx).clear(cx);
    })
    .unwrap();
    assert!(held.upgrade().is_none(), "the move keeps the closed view alive");
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), MoveOutcome::Moved);
    let rest = fx.views("b.org", cx);
    assert_eq!(rest.len(), 1);
    assert_eq!(text(&rest[0], cx), "* T\n** X\nbody\n");
}

#[gpui_kit::test]
fn agenda_todo_refused_when_any_view_narrowed_outside(cx: &mut TestAppContext) {
    let src = "* TODO One\nSCHEDULED: <2026-11-21 Sat>\n* Two\n";
    let fx = build(cx, &[("tasks.org", src)], &["tasks.org"], None);
    let (a, b) = fx.split("tasks.org", cx);
    // The second view is narrowed away from the row's heading.
    b.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    let m = "tasks.org is narrowed; widen it first; nothing was changed";
    let before = writes();
    // Whichever view was focused last: the narrowed one, then the wide one.
    for last in [&b, &a] {
        fx.focus(last, cx);
        fx.ws.update(cx, |w, cx| w.message("-", cx));
        let ws = fx.ws.clone();
        cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_agenda(ViewId::Agenda { start: TODAY, span: Span::Week }, window, cx))).unwrap();
        cx.run_until_parked();
        fx.keys(cx, "t");
        assert_eq!(text(&a, cx), src);
        assert_eq!(fx.echo(cx), m);
    }
    cx.executor().advance_clock(Duration::from_millis(AUTOSAVE_MS + 100));
    cx.run_until_parked();
    assert_eq!(writes(), before);
    assert_eq!(fx.disk("tasks.org"), src);
}

#[gpui_kit::test]
fn datetree_capture_folds_the_entry_not_the_new_dates(cx: &mut TestAppContext) {
    let settings = CAPTURE.replace(r#"{"File":{"file":"inbox.org"}}"#, r#"{"Datetree":{"file":"j.org"}}"#);
    let fx = build(cx, &[("j.org", "* 2026\n** 2026-11 November\n")], &["j.org"], Some(&settings));
    let (a, b) = fx.split("j.org", cx);
    fx.capture(cx, "buy milk\nbody");
    fx.finalize(cx);
    assert!(text(&a, cx).contains("*** 2026-11-21 Saturday\n**** buy milk\nbody\n"), "{:?}", text(&a, cx));
    for v in [&a, &b] {
        assert!(!folded(v, 2, cx), "the created day stays open");
        assert!(folded(v, 3, cx), "the entry arrives folded");
    }
}
