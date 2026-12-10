//! Plan 7, Task 13a: jump to a heading, and change a closed file's TODO state, from the agenda.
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

fn build(cx: &mut TestAppContext, files: &[(&str, &[u8])]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        put(&root.path().join(n), t);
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

const A: &str = "#+STARTUP: overview\n* Top\n** TODO Child\nSCHEDULED: <2026-11-21 Sat>\nbody\n* TODO Other\nSCHEDULED: <2026-11-22 Sun>\n";

#[gpui_kit::test]
fn jump_opens_and_shows_heading(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A.as_bytes())]);
    fx.agenda(cx);
    let row = fx.rows(cx).into_iter().find(|r| r.title == "Child").expect("row");
    let child = A.find("** TODO Child").unwrap();
    assert_eq!(row.offset, child);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.active_path(cx)), None);
    // Enter on the selected row (the first one).
    assert_eq!(fx.state(cx).selected, Some(row.key.clone()));
    fx.keys(cx, "enter");
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.active_path(cx)), Some(fx.path("a.org")));
    // Folded by `#+STARTUP: overview`, yet the caret is on the heading itself, so it was revealed.
    assert_eq!(fx.ed(cx).read_with(cx, |e, _| e.point()), child);
    // A second jump to another row of the open file moves the caret there.
    let other = fx.rows(cx).into_iter().find(|r| r.title == "Other").expect("row");
    let ws = fx.ws.clone();
    let k = other.key.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.agenda_jump(&k, window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(fx.ed(cx).read_with(cx, |e, _| e.point()), A.find("* TODO Other").unwrap());
}

#[gpui_kit::test]
fn jump_lands_on_the_nearest_equal_outline_path(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A.as_bytes())]);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Other", 0);
    // The file gains a line above while closed: the index offset no longer names a heading.
    let moved = format!("#+STARTUP: overview\n\n{}", &A["#+STARTUP: overview\n".len()..]);
    put(&fx.path("a.org"), moved.as_bytes());
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.agenda_jump(&key, window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(fx.ed(cx).read_with(cx, |e, _| e.point()), moved.find("* TODO Other").unwrap());
    // A jump is read-only: nothing is echoed and nothing is written.
    assert_eq!(fx.echo(cx), None);
    assert_eq!(fx.disk("a.org"), moved.as_bytes());
}

#[gpui_kit::test]
fn jump_other_keeps_agenda(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A.as_bytes())]);
    fx.agenda(cx);
    let before = fx.ws.read_with(cx, |w, cx| w.group_count(cx));
    fx.keys(cx, "tab");
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.group_count(cx)), before + 1, "the heading opens in a split");
    assert!(fx.ws.read_with(cx, |w, cx| w.tab_titles(cx)).iter().any(|t| t == "*Agenda*"), "the agenda stays");
    assert!(fx.ed(cx).read_with(cx, |e, cx| e.path(cx).is_some()));
    assert_eq!(fx.ed(cx).read_with(cx, |e, _| e.point()), A.find("** TODO Child").unwrap());
}

const B: &str = "* TODO Write report\nSCHEDULED: <2026-11-21 Sat 10:00>\nbody\n* TODO Pay rent\nDEADLINE: <2026-11-23 Mon>\n";

/// What `C-c C-t` in a tab produces for the heading at `at` of file `rel`.
fn in_a_tab(fx: &Fx, cx: &mut TestAppContext, rel: &str, at: usize) -> String {
    fx.open(cx, rel);
    let ed = fx.ed(cx);
    cx.update_window(fx.win, |_, window, cx| {
        ed.update(cx, |e, cx| e.set_point(at, cx));
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    fx.keys(cx, "ctrl-c ctrl-t");
    fx.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string())
}

#[gpui_kit::test]
fn state_change_closed_file(cx: &mut TestAppContext) {
    let text = format!("#+STARTUP: logdone\n{B}");
    let fx = build(cx, &[("a.org", text.as_bytes()), ("z.org", text.as_bytes())]);
    let expected = in_a_tab(&fx, cx, "z.org", text.find("* TODO Write").unwrap());
    assert!(expected.contains("* DONE Write report"), "{expected}");
    assert!(expected.contains("CLOSED: [2026-11-21 Sat 14:03]"), "{expected}");
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Write report", 0);
    let writes = write_log().len();
    // `t` on the selected row: no fast keys and no note, so no prompt.
    assert_eq!(fx.state(cx).selected, Some(key.clone()));
    fx.keys(cx, "t");
    assert_eq!(String::from_utf8(fx.disk("a.org")).unwrap(), expected);
    assert_eq!(write_log().len(), writes + 1, "one door write");
    // The index entry and the agenda row follow.
    let row = fx.rows(cx).into_iter().find(|r| r.title == "Write report");
    assert!(row.is_none_or(|r| r.done), "the row is done or gone");
    let h = fx.ws.read_with(cx, |w, _| {
        w.index_for_test().and_then(|i| i.files.get(Path::new("a.org"))).and_then(|f| f.headings.iter().find(|h| h.title == "Write report").cloned())
    });
    assert_eq!(h.expect("heading").todo.as_deref(), Some("DONE"));
}

#[gpui_kit::test]
fn note_prompt_then_load(cx: &mut TestAppContext) {
    let text = "#+TODO: TODO | DONE(@)\n* TODO Write\nSCHEDULED: <2026-11-21 Sat>\n";
    let fx = build(cx, &[("a.org", text.as_bytes())]);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Write", 0);
    let t = fx.todo(cx, &key, TodoHow::To(Some("DONE".into())));
    cx.run_until_parked();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 1, "the note prompt is open");
    assert_eq!(fx.disk("a.org"), text.as_bytes(), "nothing is written before the answer");
    // The file changes on disk while the prompt is open.
    let changed = format!("{text}* TODO Added elsewhere\n");
    put(&fx.path("a.org"), changed.as_bytes());
    let writes = write_log().len();
    cx.simulate_input(fx.win, "done it");
    cx.run_until_parked();
    fx.keys(cx, "enter");
    let o = cx.foreground_executor().block_test(t);
    assert_eq!(o, AgendaOutcome::Refused("a.org changed on disk; nothing was changed".into()));
    assert_eq!(fx.disk("a.org"), changed.as_bytes());
    assert_eq!(write_log().len(), writes);
}

#[gpui_kit::test]
fn note_is_logged_when_the_file_did_not_change(cx: &mut TestAppContext) {
    let text = "#+TODO: TODO | DONE(@)\n* TODO Write\nSCHEDULED: <2026-11-21 Sat>\n";
    let fx = build(cx, &[("a.org", text.as_bytes())]);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Write", 0);
    let t = fx.todo(cx, &key, TodoHow::To(Some("DONE".into())));
    cx.run_until_parked();
    cx.simulate_input(fx.win, "done it");
    cx.run_until_parked();
    fx.keys(cx, "enter");
    assert_eq!(cx.foreground_executor().block_test(t), AgendaOutcome::Changed);
    let disk = String::from_utf8(fx.disk("a.org")).unwrap();
    assert!(disk.contains("* DONE Write"), "{disk}");
    assert!(disk.contains("done it"), "{disk}");
}

#[gpui_kit::test]
fn stale_basis_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", B.as_bytes())]);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Pay rent", 0);
    fx.open(cx, "a.org");
    // The buffer changes after the agenda was built (a line above the heading), before the index catches up.
    fx.ed(cx).update(cx, |e, cx| {
        e.set_point(0, cx);
        e.insert_at_point("#+TITLE: x\n", cx);
    });
    let writes = write_log().len();
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Refused(STALE.into()));
    assert_eq!(fx.echo(cx).as_deref(), Some(STALE));
    assert_eq!(fx.disk("a.org"), B.as_bytes());
    assert_eq!(fx.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string()), format!("#+TITLE: x\n{B}"), "the buffer is untouched too");
    assert_eq!(write_log().len(), writes);
    // The agenda refreshes: the row now names the heading where it is.
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    let row = fx.rows(cx).into_iter().find(|r| r.title == "Pay rent").expect("row");
    assert_eq!(row.offset, format!("#+TITLE: x\n{B}").find("* TODO Pay rent").unwrap());
}

#[gpui_kit::test]
fn repeated_titles_right_heading(cx: &mut TestAppContext) {
    let text = "* TODO Same\nSCHEDULED: <2026-11-20 Fri>\n* TODO Same\nSCHEDULED: <2026-11-21 Sat>\n";
    let fx = build(cx, &[("a.org", text.as_bytes())]);
    fx.agenda(cx);
    let second = text.rfind("* TODO Same").unwrap();
    let key = fx.rows(cx).into_iter().find(|r| r.offset == second).expect("second row").key;
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Changed);
    assert_eq!(
        String::from_utf8(fx.disk("a.org")).unwrap(),
        "* TODO Same\nSCHEDULED: <2026-11-20 Fri>\n* DONE Same\nSCHEDULED: <2026-11-21 Sat>\n"
    );
}

#[gpui_kit::test]
fn disk_changed_since_index_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", B.as_bytes())]);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Pay rent", 0);
    let changed = format!("{B}* TODO Added in Emacs\n");
    put(&fx.path("a.org"), changed.as_bytes());
    let writes = write_log().len();
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Refused("a.org changed on disk; nothing was changed".into()));
    assert_eq!(fx.echo(cx).as_deref(), Some("a.org changed on disk; nothing was changed"));
    assert_eq!(fx.disk("a.org"), changed.as_bytes());
    assert_eq!(write_log().len(), writes);
}

#[gpui_kit::test]
fn locked_paused_lossy_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", B.as_bytes()), ("b.org", B.as_bytes()), ("c.org", B.as_bytes())]);
    fx.agenda(cx);
    let writes = write_log().len();
    // An Emacs lock next to the file.
    std::os::unix::fs::symlink("user@host.123:456", fx.path(".#a.org")).unwrap(); // gate: allowed
    let key = fx.key(cx, "a.org", "Pay rent", 0);
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Refused("a.org is being edited in Emacs; nothing was changed".into()));
    assert_eq!(fx.disk("a.org"), B.as_bytes());
    // Not UTF-8 (it was UTF-8 when the index read it).
    let key = fx.key(cx, "b.org", "Pay rent", 0);
    let mut bad = B.as_bytes().to_vec();
    bad.extend_from_slice(b"\xff\n");
    put(&fx.path("b.org"), &bad);
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Refused("b.org is not UTF-8 and is read-only; nothing was changed".into()));
    assert_eq!(fx.disk("b.org"), bad);
    // An open file paused on a conflict: unsaved edit, then the file rewritten behind the app's back.
    let key = fx.key(cx, "c.org", "Pay rent", 0);
    fx.open(cx, "c.org");
    let at = B.find("body").unwrap();
    fx.ed(cx).update(cx, |e, cx| {
        e.set_point(at, cx);
        e.insert_at_point("x", cx);
    });
    let external = format!("{B}* TODO more\n");
    put(&fx.path("c.org"), external.as_bytes());
    fx.ws.update(cx, |w, cx| w.file_changed(Path::new("c.org"), cx));
    cx.run_until_parked();
    assert_eq!(
        fx.todo_done(cx, &key, CYCLE),
        AgendaOutcome::Refused("c.org has unresolved changes on disk; nothing was changed".into())
    );
    assert_eq!(fx.disk("c.org"), external.as_bytes());
    assert_eq!(write_log().len(), writes, "nothing was written");
}

#[gpui_kit::test]
fn no_other_bytes_changed(cx: &mut TestAppContext) {
    let first = "* TODO First\r\nSCHEDULED: <2026-11-21 Sat>\r\n:PROPERTIES:\r\n:ID: x\r\n:END:\r\nbody\r\n";
    let rest = "* TODO Second\r\nSCHEDULED: <2026-11-22 Sun>\r\nmore\r\n";
    let head = "\u{FEFF}#+STARTUP: logdone\r\n";
    let text = format!("{head}{first}{rest}");
    let fx = build(cx, &[("a.org", text.as_bytes())]);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "First", 0);
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Changed);
    let new = String::from_utf8(fx.disk("a.org")).unwrap();
    assert!(new.starts_with(head), "the BOM and the preamble are untouched");
    assert!(new.ends_with(rest), "the following entry is untouched");
    let mid = &new[head.len()..new.len() - rest.len()];
    assert_eq!(
        mid,
        "* DONE First\r\nCLOSED: [2026-11-21 Sat 14:03] SCHEDULED: <2026-11-21 Sat>\r\n:PROPERTIES:\r\n:ID: x\r\n:END:\r\nbody\r\n",
        "only the keyword and the CLOSED stamp changed, with the file's line ending"
    );
    assert!(!new.replace("\r\n", "").contains('\n'), "every newline is CRLF");
}

#[gpui_kit::test]
fn no_row_is_refused_plainly(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", B.as_bytes())]);
    fx.agenda(cx);
    let key = RowKey { rel: PathBuf::from("nope.org"), olpath: vec!["x".into()], nth: 0, date: TODAY, kind: 0 };
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Refused("No agenda item here".into()));
    assert_eq!(fx.echo(cx).as_deref(), Some("No agenda item here"));
}

#[gpui_kit::test]
fn open_file_uses_the_c_c_c_t_path(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", B.as_bytes())]);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Pay rent", 0);
    fx.open(cx, "a.org");
    let writes = write_log().len();
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Changed);
    let text = fx.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string());
    assert!(text.contains("* DONE Pay rent"), "{text}");
    assert_eq!(fx.disk("a.org"), B.as_bytes(), "the agenda never door-writes an open file");
    assert_eq!(write_log().len(), writes);
}

#[gpui_kit::test]
fn stale_agenda_row_cannot_change_another_heading(cx: &mut TestAppContext) {
    // Over SYNC_MAX planned headings the agenda build runs on the background executor.
    let mut text = String::from("* TODO Target\nSCHEDULED: <2026-11-21 Sat>\n");
    text.extend((0..2100).map(|i| format!("* TODO t{i}\nSCHEDULED: <2026-11-21 Sat>\n")));
    let fx = build(cx, &[("a.org", text.as_bytes())]);
    fx.agenda(cx);
    let key = fx.key(cx, "a.org", "Target", 0);
    fx.open(cx, "a.org");
    // A heading is inserted above: another heading now sits at the row's old offset.
    let before = fx.ws.read_with(cx, |w, cx| w.agenda_generation(cx));
    let inserted = "* TODO Intruder\nSCHEDULED: <2026-11-21 Sat>\n";
    // The index follows the buffer; the build it requests is still in flight, so the old rows stay shown.
    fx.ws.update(cx, |w, _| w.hold_agenda_landing(true));
    fx.ed(cx).update(cx, |e, cx| {
        e.set_point(0, cx);
        e.insert_at_point(inserted, cx);
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(2500)); // autosave; the saved entry reaches the index
    cx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, cx| w.agenda_generation(cx)) > before, "the edit requested a build");
    let row = fx.rows(cx).into_iter().find(|r| r.key == key).expect("the old rows are still shown");
    assert_eq!(row.offset, 0, "the build has not landed");
    let saved = fx.disk("a.org");
    let live = fx.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string());
    let writes = write_log().len();
    assert_eq!(fx.todo_done(cx, &key, CYCLE), AgendaOutcome::Refused(STALE.into()));
    assert_eq!(fx.echo(cx).as_deref(), Some(STALE));
    assert_eq!(fx.disk("a.org"), saved, "nothing reached the disk");
    assert_eq!(fx.ed(cx).read_with(cx, |e, cx| e.text(cx).to_string()), live, "the buffer is untouched");
    assert!(live.starts_with(inserted));
    assert_eq!(write_log().len(), writes);
}
