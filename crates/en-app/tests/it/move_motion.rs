//! Plan 8, Task 8 (part A): a moved heading slides in the editor and in the sidebar. Assertions are
//! on events, effect requests, the running count and row heights, never pixels.
use en_app::motion::tokens::{self, FAST, MID};
use en_app::motion::Motion;
use en_app::outline_move::{DestRef, MoveOutcome};
use en_app::sidebar::ROW_H;
use en_app::workspace::{Args, Workspace};
use en_editor::{MotionEvent, MoveFxKind, OrgEditor};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, Subscription, TestAppContext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

fn put(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, files: &[(&str, &str)], motion: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (name, text) in files {
        put(&root.path().join(name), text);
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
    let w = ws.clone();
    cx.update_window(win, |_, window, cx| w.update(cx, |w, cx| w.set_setting("motion", motion, window, cx).unwrap())).unwrap();
    cx.run_until_parked();
    Fx { win, ws, root, _data: data }
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, name: &str) -> Entity<OrgEditor> {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(name), window, cx))).unwrap();
        cx.run_until_parked();
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        cx.update_window(self.win, |_, window, cx| ed.read(cx).focus_handle().clone().focus(window, cx)).unwrap();
        cx.run_until_parked();
        ed
    }
    /// Moves heading `idx` of the open file `name` after heading `after`, as refile and drag do.
    fn move_after(&self, cx: &mut TestAppContext, name: &str, idx: usize, after: usize) {
        let path = self.root.path().join(name);
        let task = self.ws.update(cx, |w, cx| {
            let from = w.buffer_heading_ref(&path, idx, cx).unwrap();
            let to = DestRef::After(w.buffer_heading_ref(&path, after, cx).unwrap());
            w.move_heading(from, to, cx)
        });
        cx.run_until_parked();
        drop(task);
    }
    fn expand(&self, cx: &mut TestAppContext) {
        self.ws.update(cx, |w, cx| w.expand_all(cx));
        settle(self, cx, 1000);
    }
    /// The sidebar rows whose height is not the full one, by label.
    fn short_rows(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| {
            w.sidebar_rows().iter().zip(w.sidebar_row_heights(cx)).filter(|(_, h)| *h < ROW_H).map(|(r, _)| r.label.clone()).collect()
        })
    }
}

fn settle(fx: &Fx, cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update_window(fx.win, |_, w, cx| w.simulate_next_frame(cx)).unwrap();
        cx.run_until_parked();
    }
}

type Events = Rc<RefCell<Vec<(PathBuf, usize, usize)>>>;

fn moves<T: gpui_kit::EventEmitter<MotionEvent> + 'static>(cx: &mut TestAppContext, e: &Entity<T>, log: &Events) -> Subscription {
    let log = log.clone();
    cx.update(|cx| {
        cx.subscribe(e, move |_, ev: &MotionEvent, _| {
            if let MotionEvent::HeadingMoved { file, from, to } = ev {
                log.borrow_mut().push((file.clone(), *from, *to));
            }
        })
    })
}

fn running(cx: &mut TestAppContext) -> usize {
    cx.update(|cx| Motion::running(cx))
}

#[gpui_kit::test]
fn heading_moved_slides_in_editor(cx: &mut TestAppContext) {
    const TOP: &str = "#+STARTUP: showall\n";
    let n = TOP.len();
    let text = format!("{TOP}* A\na\n* B\n");
    let fx = build(cx, &[("x.org", text.as_str()), ("y.org", "* Y\n")], "full");
    let y = fx.open(cx, "y.org");
    let x = fx.open(cx, "x.org");
    let seen: Events = Default::default();
    let _s = (moves(cx, &x, &seen), moves(cx, &y, &seen));
    let path = fx.root.path().join("x.org");
    fx.move_after(cx, "x.org", 0, 1);
    assert_eq!(x.read_with(cx, |e, cx| e.text(cx).to_string()), format!("{TOP}* B\n* A\na\n"), "text final at the key");
    assert_eq!(*seen.borrow(), [(path.clone(), n, n + 4)]);
    let log = x.read_with(cx, |e, _| e.move_fx_log());
    assert_eq!(log.iter().map(|r| (r.row, r.kind)).collect::<Vec<_>>(), [(2, MoveFxKind::Slide), (3, MoveFxKind::Slide)], "the subtree's rows only");
    assert!(log.iter().all(|r| r.dy < 0), "it came from above: {log:?}");
    assert!(running(cx) >= 1);
    settle(&fx, cx, MID.max(FAST) + 20);
    assert_eq!(running(cx), 0);

    // Refused (a stale reference): no event.
    let stale = fx.ws.read_with(cx, |w, cx| w.buffer_heading_ref(&path, 1, cx).unwrap());
    x.update(cx, |e, cx| e.set_point(n, cx));
    x.update(cx, |e, cx| e.insert_at_point("\n", cx));
    let first = fx.ws.read_with(cx, |w, cx| w.buffer_heading_ref(&path, 0, cx).unwrap());
    let task = fx.ws.update(cx, |w, cx| w.move_heading(stale, DestRef::Before(first), cx));
    cx.run_until_parked();
    assert_eq!(cx.foreground_executor().block_test(task), MoveOutcome::Refused("The outline changed; nothing was moved".into()));
    assert_eq!(seen.borrow().len(), 1, "no event for a refused move");

    // Across files, both open: one event, for the target; it drops in.
    settle(&fx, cx, 2000);
    seen.borrow_mut().clear();
    let y_path = fx.root.path().join("y.org");
    let task = fx.ws.update(cx, |w, cx| {
        let from = w.buffer_heading_ref(&path, 1, cx).unwrap();
        let to = DestRef::After(w.buffer_heading_ref(&y_path, 0, cx).unwrap());
        w.move_heading(from, to, cx)
    });
    cx.run_until_parked();
    drop(task);
    assert_eq!(*seen.borrow(), [(y_path, 4, 4)]);
    let y = fx.open(cx, "y.org");
    let log = y.read_with(cx, |e, _| e.move_fx_log());
    assert!(!log.is_empty() && log.iter().all(|r| r.kind == MoveFxKind::DropIn && r.dy.unsigned_abs() == (tokens::DROP_PX * 2.0) as u32), "{log:?}");
}

#[gpui_kit::test]
fn alt_down_on_a_heading_emits_and_slides(cx: &mut TestAppContext) {
    const TOP: &str = "#+STARTUP: showall\n";
    let n = TOP.len();
    let text = format!("{TOP}* A\na\n* B\n");
    let fx = build(cx, &[("x.org", text.as_str())], "full");
    let x = fx.open(cx, "x.org");
    let seen: Events = Default::default();
    let _s = moves(cx, &x, &seen);
    x.update(cx, |e, cx| e.set_point(n, cx));
    cx.simulate_keystrokes(fx.win, "alt-down");
    cx.run_until_parked();
    assert_eq!(x.read_with(cx, |e, cx| e.text(cx).to_string()), format!("{TOP}* B\n* A\na\n"));
    assert_eq!(*seen.borrow(), [(fx.root.path().join("x.org"), n, n + 4)]);
    let log = x.read_with(cx, |e, _| e.move_fx_log());
    assert!(!log.is_empty() && log.iter().all(|r| r.kind == MoveFxKind::Slide), "{log:?}");

    // Refused (no next sibling): no event.
    settle(&fx, cx, 1000);
    cx.simulate_keystrokes(fx.win, "alt-down");
    cx.run_until_parked();
    assert_eq!(x.read_with(cx, |e, cx| e.text(cx).to_string()), format!("{TOP}* B\n* A\na\n"));
    assert_eq!(seen.borrow().len(), 1, "no event for a refused move");
}

#[gpui_kit::test]
fn heading_moved_sidebar_rows_slide(cx: &mut TestAppContext) {
    let big: String = format!("* Big\n{}* After\n", "** k\n".repeat(tokens::SNAP_ROWS + 5));
    let fx = build(cx, &[("x.org", "* A\n* B\n* C\n"), ("big.org", &big), ("z.org", "* P\n* Q\n")], "full");
    fx.open(cx, "x.org");
    fx.expand(cx);
    fx.move_after(cx, "x.org", 0, 1);
    assert_eq!(fx.short_rows(cx), ["B", "A"], "only the rows between the old and new place");
    settle(&fx, cx, 1000);
    assert!(fx.short_rows(cx).is_empty());

    // A closed file: moved on disk, one event from the workspace, the rows slide.
    let seen: Events = Default::default();
    let _s = moves(cx, &fx.ws, &seen);
    let task = fx.ws.update(cx, |w, cx| {
        let from = w.indexed_heading_ref(Path::new("z.org"), 0, cx).unwrap();
        let to = DestRef::After(w.indexed_heading_ref(Path::new("z.org"), 4, cx).unwrap());
        w.move_heading(from, to, cx)
    });
    cx.run_until_parked();
    drop(task);
    assert_eq!(*seen.borrow(), [(fx.root.path().join("z.org"), 0, 4)]);
    assert_eq!(fx.short_rows(cx), ["Q", "P"]);
    settle(&fx, cx, 1000);

    // More than SNAP_ROWS rows between: snap.
    let b = fx.open(cx, "big.org");
    let last = b.read_with(cx, |e, cx| e.document(cx).outline.headlines.len() - 1);
    fx.move_after(cx, "big.org", 0, last);
    assert!(b.read_with(cx, |e, cx| e.text(cx).starts_with("* After\n")));
    assert!(fx.short_rows(cx).is_empty(), "too many rows: no slide");

    // Reduced: no movement.
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting("motion", "reduced", window, cx).unwrap())).unwrap();
    fx.open(cx, "x.org");
    fx.move_after(cx, "x.org", 0, 1);
    assert!(fx.short_rows(cx).is_empty());
}
