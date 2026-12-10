//! Plan 10, Task 8: dragging a heading from one pane to another refiles it. The handlers are called directly.
use en_app::outline_move::{write_log, Basis, DestRef, MoveOutcome, Via};
use en_app::pane_drag::resolve;
use en_app::dock::TabPanel;
use en_app::panes::SplitDir;
use en_app::workspace::{Args, Workspace};
use en_editor::{EditorEvent, Mark, OrgEditor};
use en_ext::Preset;
use gpui_kit::{point, px, AnyWindowHandle, AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
use std::path::{Path, PathBuf};

const STALE: &str = "The outline changed; nothing was moved";
const BOUNDARY: &str = "Cannot move past superior level or boundary";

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

/// A workspace over `files`, everything unfolded, with `first` open in the one pane.
fn build(cx: &mut TestAppContext, files: &[(&str, &str)], first: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in files {
        put(&root.path().join(n), t.as_bytes());
    }
    put(&data.path().join("settings.json"), br#"{"default_fold":"showall"}"#);
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, cx| w.set_preset(Preset::Emacs, cx));
    let fx = Fx { win: win.into(), ws, root, _data: data };
    let (ws, first) = (fx.ws.clone(), first.to_string());
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&first), window, cx))).unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> String {
        std::fs::read_to_string(self.path(n)).unwrap()
    }
    /// The panels showing `n`, in open order, with their editors.
    fn panes(&self, n: &str, cx: &mut TestAppContext) -> Vec<(Entity<TabPanel>, Entity<OrgEditor>)> {
        let p = self.path(n);
        self.ws.read_with(cx, |w, cx| w.views_of(&p, cx).into_iter().map(|t| (t.clone(), t.read(cx).editor().cloned().expect("editor"))).collect())
    }
    fn split_right(&self, cx: &mut TestAppContext) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.split_pane(SplitDir::Right, window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn show_in_other(&self, n: &str, cx: &mut TestAppContext) {
        let (ws, p) = (self.ws.clone(), self.path(n));
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.show_in_other_pane(&p, None, window, cx))).unwrap();
        cx.run_until_parked();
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
    fn start(&self, panel: &Entity<TabPanel>, heading: usize, cx: &mut TestAppContext) {
        assert!(self.ws.update(cx, |w, cx| w.pane_drag_start(panel, heading, cx)), "the drag starts");
    }
    fn hover(&self, panel: &Entity<TabPanel>, row: usize, frac: f32, cx: &mut TestAppContext) {
        self.ws.update(cx, |w, cx| w.pane_hover(panel, row, frac, cx));
        cx.run_until_parked();
    }
    fn drop_on(&self, panel: &Entity<TabPanel>, row: usize, cx: &mut TestAppContext) -> MoveOutcome {
        let t = self.ws.update(cx, |w, cx| w.pane_drop(panel, row, cx));
        cx.run_until_parked();
        cx.foreground_executor().block_test(t)
    }
    fn echo(&self, cx: &TestAppContext) -> String {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()).unwrap_or_default())
    }
}

fn text(ed: &Entity<OrgEditor>, cx: &mut TestAppContext) -> String {
    ed.read_with(cx, |e, cx| e.text(cx).to_string())
}

fn mark(ed: &Entity<OrgEditor>, cx: &mut TestAppContext) -> Option<Mark> {
    ed.read_with(cx, |e, _| e.drop_mark())
}

fn folded(ed: &Entity<OrgEditor>, head: usize, cx: &mut TestAppContext) -> bool {
    ed.read_with(cx, |e, _| e.view().head_folds(head..head + 1)[0].local == org_view::Local::Folded)
}

/// The view row showing the line that is exactly `line`.
fn row_of(ed: &Entity<OrgEditor>, line: &str, cx: &mut TestAppContext) -> usize {
    ed.read_with(cx, |e, cx| {
        let at = e.text(cx).split_inclusive('\n').scan(0, |at, l| {
            let start = *at;
            *at += l.len();
            Some((start, l.trim_end()))
        });
        let off = at.into_iter().find(|(_, l)| *l == line).map(|(o, _)| o).expect("line in text");
        let lines = e.buffer().read(cx).lines();
        let row = e.view().row_of_point(lines, off);
        assert_eq!(lines.lines[e.view().rows()[row].line].start, off, "{line} is shown");
        row
    })
}

fn undo_len(ed: &Entity<OrgEditor>, cx: &mut TestAppContext) -> usize {
    ed.read_with(cx, |e, cx| e.buffer().read(cx).undo_len())
}

#[gpui_kit::test]
fn drag_between_two_files_refiles(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\nbody\n* Y\n"), ("b.org", "* T\n")], "a.org");
    fx.show_in_other("b.org", cx);
    let (pa, a) = fx.panes("a.org", cx).remove(0);
    let (pb, b) = fx.panes("b.org", cx).remove(0);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.pane_count(cx)), 2);
    fx.focus(&a, cx);

    fx.start(&pa, 0, cx);
    let t = row_of(&b, "* T", cx);
    fx.hover(&pb, t, 0.5, cx);
    assert_eq!(mark(&b, cx), Some(Mark::Into { row: t }));
    // The drop is heard from pane 2's editor while pane 1 is focused.
    b.update(cx, |_, cx| cx.emit(EditorEvent::HeadingDrop { row: t }));
    cx.run_until_parked();

    assert_eq!(text(&b, cx), "* T\n** X\nbody\n");
    assert!(folded(&b, 1, cx), "X arrives folded");
    assert_eq!(text(&a, cx), "* Y\n");
    assert_eq!((fx.disk("a.org"), fx.disk("b.org")), ("* Y\n".into(), "* T\n** X\nbody\n".into()));
    assert_eq!(write_log(), vec![(fx.path("b.org"), Via::Buffer), (fx.path("a.org"), Via::Buffer)]);
    assert_eq!(fx.echo(cx), "Moved X to b.org");
    assert_eq!(mark(&b, cx), None);
}

#[gpui_kit::test]
fn drag_within_same_buffer_two_views_moves_once(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n** a1\n* B\n** b1\n* C\nbody\n")], "a.org");
    fx.split_right(cx);
    let mut panes = fx.panes("a.org", cx);
    let ((p1, one), (p2, two)) = (panes.remove(0), panes.remove(0));
    // The first view folds A (point 0); the second leaves it open.
    fx.focus(&one, cx);
    cx.simulate_keystrokes(fx.win, "tab");
    cx.run_until_parked();
    assert!(folded(&one, 0, cx) && !folded(&two, 0, cx));
    let undos = undo_len(&one, cx);

    fx.start(&p1, 4, cx);
    let a = row_of(&two, "* A", cx);
    fx.hover(&p2, a, 0.1, cx);
    assert_eq!(fx.drop_on(&p2, a, cx), MoveOutcome::Moved);
    let moved = "* C\nbody\n* A\n** a1\n* B\n** b1\n";
    assert_eq!((text(&one, cx), text(&two, cx)), (moved.to_string(), moved.to_string()));
    assert_eq!(undo_len(&one, cx), undos + 1, "one undo step");
    assert!(folded(&one, 1, cx) && !folded(&two, 1, cx), "each view keeps its folds");
    assert_eq!(fx.echo(cx), "Moved C");

    // The any-view rule: the second view is narrowed to B; moving A, outside it, is refused although the focused
    // view, the one the move is applied in, is not narrowed.
    two.update(cx, |e, cx| e.narrow_to_heading(3, cx));
    cx.run_until_parked();
    fx.focus(&one, cx);
    fx.start(&p1, 1, cx);
    let c = row_of(&one, "* C", cx);
    fx.hover(&p1, c, 0.1, cx);
    assert_eq!(fx.drop_on(&p1, c, cx), MoveOutcome::Refused(BOUNDARY.into()));
    assert_eq!(text(&one, cx), moved);
    assert_eq!(undo_len(&one, cx), undos + 1);
    assert_eq!(fx.echo(cx), BOUNDARY);
}

#[gpui_kit::test]
fn drop_on_own_subtree_is_no_target(cx: &mut TestAppContext) {
    const A: &str = "* X\n** child\n* Y\n";
    let fx = build(cx, &[("a.org", A)], "a.org");
    let (p, ed) = fx.panes("a.org", cx).remove(0);
    fx.start(&p, 0, cx);
    let (x, child, y) = (row_of(&ed, "* X", cx), row_of(&ed, "** child", cx), row_of(&ed, "* Y", cx));
    // Elsewhere there is a target, so the missing mark below means something.
    fx.hover(&p, y, 0.5, cx);
    assert_eq!(mark(&ed, cx), Some(Mark::Into { row: y }));
    for row in [child, x] {
        fx.hover(&p, row, 0.5, cx);
        assert_eq!(mark(&ed, cx), None, "row {row}");
    }
    let from = fx.ws.read_with(cx, |w, cx| w.buffer_heading_ref(&fx.path("a.org"), 0, cx)).expect("ref");
    let path = fx.path("a.org");
    ed.read_with(cx, |e, cx| {
        let at = |h| resolve(&from, e.document(cx), &path, h, 0.5, Basis::Buffer(e.version(cx)));
        assert_eq!((at(0), at(1)), (None, None));
        assert!(matches!(at(2), Some(DestRef::Into(h)) if h.offset == A.find("* Y").unwrap()));
    });
    assert_eq!(fx.drop_on(&p, child, cx), MoveOutcome::Unchanged);
    assert_eq!(text(&ed, cx), A);
    assert_eq!(fx.disk("a.org"), A);
    assert!(write_log().is_empty());
}

#[gpui_kit::test]
fn stale_drag_refused(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], "a.org");
    fx.show_in_other("b.org", cx);
    let (pa, a) = fx.panes("a.org", cx).remove(0);
    let (pb, b) = fx.panes("b.org", cx).remove(0);
    fx.start(&pa, 0, cx);
    a.update(cx, |e, cx| e.insert_at_point("z", cx));
    cx.run_until_parked();
    let typed = text(&a, cx);
    let t = row_of(&b, "* T", cx);
    fx.hover(&pb, t, 0.5, cx);
    assert_eq!(fx.drop_on(&pb, t, cx), MoveOutcome::Refused(STALE.into()));
    assert_eq!(fx.echo(cx), STALE);
    assert_eq!((text(&a, cx), text(&b, cx)), (typed, "* T\n".to_string()));
    assert_eq!((fx.disk("a.org"), fx.disk("b.org")), ("* X\n* Y\n".into(), "* T\n".into()));
    assert!(write_log().is_empty());
}

#[gpui_kit::test]
fn bullet_click_still_narrows(cx: &mut TestAppContext) {
    const A: &str = "* A\n** A1\nbody\n* B\n";
    let fx = build(cx, &[("a.org", A)], "a.org");
    let (_, ed) = fx.panes("a.org", cx).remove(0);
    let a1 = row_of(&ed, "** A1", cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    // The bullet is drawn on hover.
    let o = ed.read_with(&vcx, |e, _| e.drawn_rows()[a1].origin);
    vcx.simulate_mouse_move(point(o.x + px(8.), o.y + px(6.)), None, Modifiers::none());
    vcx.run_until_parked();
    let sel: &'static str = Box::leak(format!("heading-bullet-{a1}").into_boxed_str());
    let b = vcx.debug_bounds(sel).expect("bullet drawn");
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
    let range = A.find("** A1").unwrap()..A.find("* B").unwrap();
    assert_eq!(ed.read_with(&vcx, |e, _| e.view().narrowed()), Some(range));
    assert_eq!(ed.read_with(&vcx, |e, cx| e.text(cx).to_string()), A);
    assert!(write_log().is_empty());
}
