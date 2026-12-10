//! Plan 7 review 1 (#197), finding 1: two door writes to one closed file never overlap.
use en_app::agenda_actions::AgendaOutcome;
use en_app::agenda_view::ViewId;
use en_app::capture::CapturePhase;
use en_app::workspace::{Args, Workspace};
use en_ext::Preset;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use org_core::{Date, TodoHow};
use org_index::{RowKey, Span};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

const TODAY: Date = Date { year: 2026, month: 11, day: 21 };
const SETTINGS: &str = r#"{"capture_templates":[{"key":"t","name":"X","entry":"entry","target":{"Headline":{"file":"a.org","headline":"INBOX"}},"text":"* %?\n","prepend":false,"empty_lines_before":0,"empty_lines_after":0,"immediate_finish":false,"jump_to_captured":false}]}"#;
const A: &str = "* TODO Write\nSCHEDULED: <2026-11-21 Sat>\n* INBOX\n";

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

fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), A.as_bytes());
    put(&data.path().join("settings.json"), SETTINGS.as_bytes());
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
    Fx { win: win.into(), ws, root, _data: data }
}

impl Fx {
    fn disk(&self) -> String {
        String::from_utf8(std::fs::read(self.root.path().join("a.org")).unwrap()).unwrap()
    }
    fn key(&self, cx: &TestAppContext) -> RowKey {
        let s = self.ws.read_with(cx, |w, cx| w.agenda_state(cx)).expect("agenda");
        s.days.into_iter().flat_map(|d| d.rows).find(|r| r.title == "Write").expect("row").key
    }
    fn todo(&self, cx: &mut TestAppContext) -> gpui_kit::Task<AgendaOutcome> {
        let key = self.key(cx);
        self.ws.update(cx, |w, cx| w.agenda_todo(&key, TodoHow::Cycle { repeated: false }, cx))
    }
}

#[gpui_kit::test]
fn agenda_write_refused_while_a_capture_write_is_in_flight(cx: &mut TestAppContext) {
    let fx = build(cx);
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_agenda(ViewId::Agenda { start: TODAY, span: Span::Week }, window, cx))).unwrap();
    cx.run_until_parked();
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.capture_start(Some("t"), window, cx))).unwrap();
    cx.run_until_parked();
    let p = fx.ws.read_with(cx, |w, _| w.capture_editor().cloned()).expect("panel");
    p.update(cx, |e, cx| {
        e.insert_at_point("buy milk", cx);
    });
    cx.run_until_parked();
    // The capture's door write is held here; the agenda change starts meanwhile.
    let held: Rc<RefCell<Option<gpui_kit::Task<AgendaOutcome>>>> = Rc::default();
    let (h2, ws2, c2, win) = (held.clone(), fx.ws.clone(), cx.clone(), fx.win);
    let key = fx.key(cx);
    en_app::capture_file::set_during_door_write(Rc::new(move |_| {
        let mut c = c2.clone();
        let key = key.clone();
        let t = c.update_window(win, |_, _, cx| ws2.update(cx, |w, cx| w.agenda_todo(&key, TodoHow::Cycle { repeated: false }, cx))).unwrap();
        *h2.borrow_mut() = Some(t);
        c.run_until_parked();
    }));
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("capture::finalize", window, cx).unwrap())).unwrap();
    cx.run_until_parked();
    let task = held.borrow_mut().take().expect("the seam ran");
    let out = cx.foreground_executor().block_test(task);
    assert_eq!(out, AgendaOutcome::Refused("a.org is being saved; try again".into()));
    assert!(matches!(fx.ws.read_with(cx, |w, _| w.capture_phase()), CapturePhase::Filed { .. }));
    assert_eq!(fx.disk(), "* TODO Write\nSCHEDULED: <2026-11-21 Sat>\n* INBOX\n** buy milk\n");
    // The write landed, so the path is free again: the retry changes the file and keeps the capture.
    let out = fx.todo(cx);
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(out), AgendaOutcome::Changed);
    let d = fx.disk();
    assert!(d.contains("** buy milk\n") && d.contains("* DONE Write"), "{d}");
}
