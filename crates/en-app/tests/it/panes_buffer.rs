//! Plan 10, Task 4a: a file shown in two panes is one buffer, saved once.
use en_app::panes::SplitDir;
use en_app::saving::{writes, AUTOSAVE_MS};
use en_app::workspace::{Args, Workspace};
use en_editor::OrgEditor;
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, EntityInputHandler as _, TestAppContext};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MANUAL: Option<&str> = Some(r#"{"autosave":false}"#);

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

/// Opens each of `names` in order (the last is active). `settings` is the content of `settings.json`.
fn build(cx: &mut TestAppContext, settings: Option<&str>, names: &[&str]) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for n in names {
        put(&root.path().join(n), format!("* {n}\n").as_bytes());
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
    let fx = Fx { win, ws, root, _data: data };
    cx.run_until_parked();
    for n in names {
        let ws = fx.ws.clone();
        cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(n), window, cx))).unwrap();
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
    /// Splits the focused view to the right and returns both views of `n`.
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
    fn type_x(&self, ed: &Entity<OrgEditor>, cx: &mut TestAppContext) {
        ed.update(cx, |e, cx| {
            e.set_point(0, cx);
            e.insert_at_point("x", cx);
        });
        cx.run_until_parked();
    }
    fn command(&self, id: &str, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command(id, window, cx))).unwrap().unwrap();
        cx.run_until_parked();
    }
    fn wait(&self, ms: u64, cx: &mut TestAppContext) {
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }
    fn labels(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.panels_for_test(cx).iter().map(|p| p.read(cx).label(cx)).collect())
    }
    /// `file_state` of `n` as text, to compare before and after.
    fn state(&self, n: &str, cx: &mut TestAppContext) -> String {
        let p = self.path(n);
        self.ws.read_with(cx, |w, _| {
            let s = w.file_state(&p).expect("file state");
            format!("{:?}", (&s.expect, s.lossy, &s.pause, &s.lock, s.saving))
        })
    }
}

fn dirty(ed: &Entity<OrgEditor>, cx: &mut TestAppContext) -> bool {
    ed.read_with(cx, |e, cx| e.is_dirty(cx))
}

fn text(ed: &Entity<OrgEditor>, cx: &mut TestAppContext) -> String {
    ed.read_with(cx, |e, cx| e.text(cx).to_string())
}

#[gpui_kit::test]
fn split_shows_same_buffer_without_reading_disk(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org"]);
    let path = fx.path("a.org");
    let state = fx.state("a.org", cx);
    // A split that read the disk would show this.
    put(&path, b"* changed behind the app\n");
    let (a, b) = fx.split("a.org", cx);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.pane_count(cx)), 2);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.buffer_paths(cx)), vec![path.clone()]);
    let buffer = a.read_with(cx, |e, _| e.buffer().clone());
    assert_eq!(b.read_with(cx, |e, _| e.buffer().clone()), buffer);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.buffer_of(&path, cx)), Some(buffer));
    assert_eq!(text(&b, cx), "* a.org\n");
    assert_eq!(fx.state("a.org", cx), state, "the file state is the one from the open");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.editor().map(|e| e.entity_id())), Some(a.entity_id()), "focus stays");
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.view_for(&path, cx)).map(|e| e.entity_id()), Some(a.entity_id()));
    fx.type_x(&a, cx);
    assert_eq!(text(&b, cx), "x* a.org\n");
}

#[gpui_kit::test]
fn save_from_either_view_writes_once(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org"]);
    let (a, b) = fx.split("a.org", cx);
    fx.type_x(&a, cx);
    assert!(fx.labels(cx).iter().all(|l| l.ends_with(" •")), "{:?}", fx.labels(cx));
    fx.focus(&b, cx);
    let before = writes();
    fx.command("app::save", cx);
    assert_eq!(writes(), before + 1);
    assert_eq!(fx.disk("a.org"), "x* a.org\n");
    assert_eq!(fx.disk("a.org"), text(&b, cx));
    let labels = fx.labels(cx);
    assert!(labels.len() == 2 && labels.iter().all(|l| !l.contains('•')), "{labels:?}");
}

#[gpui_kit::test]
fn close_one_view_of_dirty_file_asks_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, MANUAL, &["a.org"]);
    let (a, b) = fx.split("a.org", cx);
    fx.type_x(&a, cx);
    let state = fx.state("a.org", cx);
    fx.focus(&b, cx);
    fx.command("app::close_tab", cx);
    assert!(!cx.has_pending_prompt());
    let left = fx.views("a.org", cx);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].entity_id(), a.entity_id());
    assert!(dirty(&a, cx));
    assert_eq!(fx.state("a.org", cx), state);
    assert_eq!(fx.disk("a.org"), "* a.org\n");
    // The last view asks, as plan 4 does.
    fx.command("app::close_tab", cx);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(fx.views("a.org", cx).len(), 1);
}

#[gpui_kit::test]
fn quit_counts_each_dirty_file_once(cx: &mut TestAppContext) {
    let fx = build(cx, MANUAL, &["b.org", "a.org"]);
    let (a, _) = fx.split("a.org", cx);
    fx.type_x(&a, cx);
    let b = fx.views("b.org", cx).remove(0);
    fx.type_x(&b, cx);
    let before = writes();
    fx.command("app::quit", cx);
    let msg = cx.pending_prompt().expect("a prompt is up").0;
    assert!(msg.contains("2 files have unsaved changes."), "{msg}");
    cx.simulate_prompt_answer("Save all");
    cx.run_until_parked();
    assert!(!cx.has_pending_prompt(), "one question only");
    assert_eq!(writes(), before + 2);
    assert_eq!(fx.disk("a.org"), "x* a.org\n");
    assert_eq!(fx.disk("b.org"), "x* b.org\n");
}

#[gpui_kit::test]
fn autosave_once_and_paused_by_composition_in_either_view(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org"]);
    let (a, b) = fx.split("a.org", cx);
    // Typing in pane 2: one write.
    let before = writes();
    fx.focus(&b, cx);
    fx.type_x(&b, cx);
    fx.wait(AUTOSAVE_MS, cx);
    assert_eq!(writes(), before + 1);
    assert_eq!(fx.disk("a.org"), "x* a.org\n");

    // Type in pane 2, then compose in pane 1 and leave it: nothing is written while it is marked.
    let before = writes();
    fx.type_x(&b, cx);
    fx.focus(&a, cx);
    cx.update_window(fx.win, |_, w, cx| a.update(cx, |e, cx| e.replace_and_mark_text_in_range(None, "q", Some(1..1), w, cx))).unwrap();
    cx.run_until_parked();
    fx.focus(&b, cx);
    assert!(a.read_with(cx, |e, _| e.composing()));
    fx.wait(AUTOSAVE_MS + 100, cx);
    assert_eq!(writes(), before, "paused by pane 1's composition");
    fx.focus(&a, cx);
    cx.update_window(fx.win, |_, w, cx| a.update(cx, |e, cx| e.replace_text_in_range(None, "q", w, cx))).unwrap();
    cx.run_until_parked();
    assert!(!a.read_with(cx, |e, _| e.composing()));
    fx.wait(AUTOSAVE_MS, cx);
    assert_eq!(writes(), before + 1);
    assert_eq!(fx.disk("a.org"), text(&b, cx));

    // Closing the view that typed does not cost the file its autosave.
    let before = writes();
    fx.focus(&b, cx);
    fx.type_x(&b, cx);
    let want = text(&a, cx);
    fx.command("app::close_tab", cx);
    assert_eq!(fx.views("a.org", cx).len(), 1);
    assert_eq!(writes(), before, "closing a view that is not the last saves nothing");
    fx.wait(AUTOSAVE_MS, cx);
    assert_eq!(writes(), before + 1);
    assert_eq!(fx.disk("a.org"), want);
}

#[gpui_kit::test]
fn edit_in_unfocused_view_autosaves(cx: &mut TestAppContext) {
    let fx = build(cx, None, &["a.org"]);
    let (a, b) = fx.split("a.org", cx);
    fx.focus(&a, cx);
    let before = writes();
    fx.type_x(&b, cx);
    fx.wait(AUTOSAVE_MS, cx);
    assert_eq!(writes(), before + 1);
    assert_eq!(fx.disk("a.org"), "x* a.org\n");
}

#[gpui_kit::test]
fn save_repaints_both_tabs(cx: &mut TestAppContext) {
    let fx = build(cx, MANUAL, &["a.org"]);
    let (a, _) = fx.split("a.org", cx);
    fx.type_x(&a, cx);
    let panels = fx.ws.read_with(cx, |w, cx| w.panels_for_test(cx));
    let seen = std::rc::Rc::new(std::cell::RefCell::new([0usize; 2]));
    let _subs: Vec<_> = panels
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let seen = seen.clone();
            cx.update(|cx| cx.observe(p, move |_, _| seen.borrow_mut()[i] += 1))
        })
        .collect();
    fx.command("app::save", cx);
    let n = *seen.borrow();
    assert!(n[0] > 0 && n[1] > 0, "{n:?}");
}

#[gpui_kit::test]
fn answered_close_prompt_closes_the_tab_asked_about(cx: &mut TestAppContext) {
    let fx = build(cx, MANUAL, &["a.org"]);
    let a = fx.views("a.org", cx).remove(0);
    fx.type_x(&a, cx);
    fx.command("app::close_tab", cx);
    assert!(cx.has_pending_prompt());
    // A second view appears and takes focus while the question is up.
    let (_, b) = fx.split("a.org", cx);
    fx.focus(&b, cx);
    cx.simulate_prompt_answer("Don't save");
    cx.run_until_parked();
    let left: Vec<_> = fx.views("a.org", cx).iter().map(|e| e.entity_id()).collect();
    assert_eq!(left, vec![b.entity_id()]);
    assert!(dirty(&b, cx), "the edit lives on in the other view");
}
