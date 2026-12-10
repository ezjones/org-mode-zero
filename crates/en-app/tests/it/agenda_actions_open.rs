//! Plan 7, Task 13b: change an open file's TODO state from the agenda.
use en_app::agenda_actions::AgendaOutcome;
use en_app::agenda_view::{AgendaState, ViewId};
use en_app::outline_move::write_log;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::{Date, TodoHow};
use org_index::{AgendaRow, RowKey, Span};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

const TODAY: Date = Date { year: 2026, month: 11, day: 21 };
const CYCLE: TodoHow = TodoHow::Cycle { repeated: false };
const STALE: &str = "The outline changed; nothing was changed";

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

fn build(cx: &mut TestAppContext, files: &[(&str, &[u8])], settings: Option<&str>) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        put(&root.path().join(n), t);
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
    Fx { win, ws, root, _data: data }
}

impl Fx {
    fn path(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }
    fn disk(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.path(rel)).unwrap()
    }
    fn agenda(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| {
            ws.update(cx, |w, cx| w.open_agenda(ViewId::Agenda { start: TODAY, span: Span::Week }, window, cx))
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn open(&self, cx: &mut TestAppContext, rel: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(rel), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn state(&self, cx: &TestAppContext) -> AgendaState {
        self.ws.read_with(cx, |w, cx| w.agenda_state(cx)).expect("an agenda tab")
    }
    fn rows(&self, cx: &TestAppContext) -> Vec<AgendaRow> {
        self.state(cx).days.into_iter().flat_map(|d| d.rows).collect()
    }
    /// The key of the `nth` row (in agenda order) of file `rel` titled `title`.
    fn key(&self, cx: &TestAppContext, rel: &str, title: &str, nth: usize) -> RowKey {
        self.rows(cx).into_iter().filter(|r| r.rel == Path::new(rel) && r.title == title).nth(nth).expect("row").key
    }
    fn todo(&self, cx: &mut TestAppContext, key: &RowKey, how: TodoHow) -> gpui_kit::Task<AgendaOutcome> {
        let key = key.clone();
        self.ws.update(cx, |w, cx| w.agenda_todo(&key, how, cx))
    }
    fn todo_done(&self, cx: &mut TestAppContext, key: &RowKey, how: TodoHow) -> AgendaOutcome {
        let t = self.todo(cx, key, how);
        cx.run_until_parked();
        cx.foreground_executor().block_test(t)
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
}


const B: &str = "* TODO Write report\nSCHEDULED: <2026-11-21 Sat 10:00>\nbody\n* TODO Pay rent\nDEADLINE: <2026-11-23 Mon>\n";

impl Fx {
    fn text(&self, cx: &TestAppContext) -> String {
        self.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn tab_text(&self, cx: &mut TestAppContext, rel: &str, at: usize, keys: &str) -> String {
        self.open(cx, rel);
        let ed = self.ed(cx);
        cx.update_window(self.win, |_, window, cx| {
            ed.update(cx, |e, cx| e.set_point(at, cx));
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        self.keys(cx, keys);
        self.text(cx)
    }
}

#[gpui_kit::test]
fn state_change_open_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", B.as_bytes())], None);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Pay rent", 0);
    fx.open(cx, "a.org");
    let writes = write_log().len();
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Changed);
    let text = fx.text(cx);
    assert_eq!(text, B.replace("* TODO Pay rent", "* DONE Pay rent"));
    assert_eq!(write_log().len(), writes, "no door write by the agenda");
    assert_eq!(fx.disk("a.org"), B.as_bytes(), "disk unchanged until autosave");
    // Saving follows autosave, through the door.
    cx.executor().advance_clock(Duration::from_millis(2500));
    cx.run_until_parked();
    assert_eq!(String::from_utf8(fx.disk("a.org")).unwrap(), fx.text(cx));
    assert!(!fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
    // The whole change was one undo step.
    fx.ed(cx).update(cx, |e, cx| e.undo(cx));
    assert_eq!(fx.text(cx), B);
}

#[gpui_kit::test]
fn logging_matches_c_c_c_t(cx: &mut TestAppContext) {
    let t = "#+STARTUP: logdone\n#+TODO: TODO | DONE(d!)\n* TODO Write\nSCHEDULED: <2026-11-21 Sat>\nbody\n";
    let settings = r#"{"todo_log_into_drawer":true}"#;
    let at = t.find("* TODO").unwrap();
    for (open, name) in [(true, "a.org"), (false, "b.org")] {
        let fx = build(cx, &[("a.org", t.as_bytes()), ("b.org", t.as_bytes()), ("z.org", t.as_bytes())], Some(settings));
        let expected = fx.tab_text(cx, "z.org", at, "shift-right");
        assert!(expected.contains(":LOGBOOK:") && expected.contains("- State \"DONE\""), "{expected}");
        assert!(expected.contains("CLOSED: [2026-11-21 Sat 14:03]"), "{expected}");
        fx.agenda(cx);
        let key = fx.key(cx, name, "Write", 0);
        if open {
            fx.open(cx, name);
        }
        assert_eq!(fx.todo_done(cx, &key, TodoHow::Right), AgendaOutcome::Changed);
        let got = if open { fx.text(cx) } else { String::from_utf8(fx.disk(name)).unwrap() };
        assert_eq!(got, expected, "open={open}");
    }
}

#[gpui_kit::test]
fn repeating_task_done_from_agenda(cx: &mut TestAppContext) {
    let t = "* TODO Water\nSCHEDULED: <2026-11-21 Sat +1w>\n";
    let fx = build(cx, &[("a.org", t.as_bytes()), ("z.org", t.as_bytes())], None);
    let expected = fx.tab_text(cx, "z.org", 2, "ctrl-c ctrl-t");
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Water", 0);
    fx.open(cx, "a.org");
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Changed);
    let got = fx.text(cx);
    assert_eq!(got, expected);
    assert!(got.starts_with("* TODO Water\nSCHEDULED: <2026-11-28 Sat +1w>\n:PROPERTIES:\n:LAST_REPEAT: ["), "{got}");
    assert!(got.contains("- State \"DONE\"       from \"TODO\"       ["), "{got}");
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.run_until_parked();
    let row = fx.rows(cx).into_iter().find(|r| r.rel == Path::new("a.org") && r.title == "Water" && !r.done);
    assert!(row.is_none_or(|r| r.key.date != TODAY), "the row's date moved: {:?}", fx.rows(cx));
    let echo = fx.echo(cx).unwrap_or_default();
    assert!(echo.starts_with("Entry repeats: SCHEDULED: <"), "{echo:?}");
}

#[gpui_kit::test]
fn dirty_open_file_not_saved_by_agenda(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", B.as_bytes())], Some(r#"{"autosave":false}"#));
    fx.agenda(cx);
    fx.open(cx, "a.org");
    fx.ed(cx).update(cx, |e, cx| {
        e.set_point(B.len(), cx);
        e.insert_at_point("tail\n", cx);
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    let key = fx.key(cx, "a.org", "Pay rent", 0);
    let writes = write_log().len();
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Changed);
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.is_dirty(cx)), "still dirty");
    assert!(fx.text(cx).contains("* DONE Pay rent"));
    assert_eq!(fx.disk("a.org"), B.as_bytes());
    assert_eq!(write_log().len(), writes);
}

#[gpui_kit::test]
fn state_first(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", B.as_bytes())], None);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Pay rent", 0);
    fx.open(cx, "a.org");
    fx.ws.update(cx, |w, _| w.hold_agenda_landing(true));
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Changed);
    cx.run_until_parked();
    // The agenda has not rebuilt yet, but the buffer and the index entry already changed.
    assert!(fx.text(cx).contains("* DONE Pay rent"));
    let h = fx.ws.read_with(cx, |w, _| {
        w.index_for_test().and_then(|i| i.files.get(Path::new("a.org"))).and_then(|f| f.headings.iter().find(|h| h.title == "Pay rent").cloned())
    });
    assert_eq!(h.expect("heading").todo.as_deref(), Some("DONE"));
    fx.ws.update(cx, |w, _| w.hold_agenda_landing(false));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    let row = fx.rows(cx).into_iter().find(|r| r.title == "Pay rent");
    assert!(row.is_none_or(|r| r.done), "a done row has left the open list");
}

#[gpui_kit::test]
fn buffer_changed_during_prompt_refused(cx: &mut TestAppContext) {
    let t = "#+TODO: TODO | DONE(@)\n* TODO Write\nSCHEDULED: <2026-11-21 Sat>\n";
    let fx = build(cx, &[("a.org", t.as_bytes())], None);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Write", 0);
    fx.open(cx, "a.org");
    let task = fx.todo(cx, &key, TodoHow::To(Some("DONE".into())));
    cx.run_until_parked();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 1, "the note prompt is open");
    assert_eq!(fx.text(cx), t, "nothing changes before the answer");
    // The buffer changes while the prompt is open: a heading is inserted above, so the row's offset is stale.
    let live = t.replacen("\n", "\n* TODO Intruder\n", 1);
    fx.ed(cx).update(cx, |e, cx| {
        e.set_point(t.find("* TODO").unwrap(), cx);
        e.insert_at_point("* TODO Intruder\n", cx);
    });
    cx.simulate_input(fx.win, "done it");
    cx.run_until_parked();
    fx.keys(cx, "enter");
    assert_eq!(cx.foreground_executor().block_test(task), AgendaOutcome::Refused(STALE.into()));
    assert_eq!(fx.echo(cx).as_deref(), Some(STALE));
    assert_eq!(fx.text(cx), live, "nothing was applied");
}
