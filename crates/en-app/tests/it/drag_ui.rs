use en_app::sidebar_drag::{Mark, Pointer};
use en_app::sidebar_rows::RowKind;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::{Path, PathBuf};

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    ws: Entity<Workspace>,
    win: AnyWindowHandle,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext, files: &[(&str, &str)], open: &[&str]) -> Fx {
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
    let fx = Fx { ws, win: win.into(), root, _data: data };
    cx.run_until_parked();
    for n in open {
        fx.open(cx, n);
    }
    fx.ws.update(cx, |w, cx| w.expand_all(cx));
    cx.run_until_parked();
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, n: &str) {
        let ws = self.ws.clone();
        let n = n.to_string();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(&n), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn path(&self, n: &str) -> PathBuf {
        self.root.path().join(n)
    }
    fn disk(&self, n: &str) -> String {
        std::fs::read_to_string(self.path(n)).unwrap()
    }
    fn ed_of(&self, cx: &TestAppContext, rel: &str) -> Entity<en_editor::OrgEditor> {
        let full = self.path(rel);
        self.ws
            .read_with(cx, |w, cx| w.panels_for_test(cx).into_iter().find(|p| p.read(cx).path() == Some(full.as_path())).and_then(|p| p.read(cx).editor().cloned()))
            .expect("open editor")
    }
    /// The `nth` row (0-based) whose label is `label`: (index, key).
    fn row(&self, cx: &TestAppContext, label: &str, nth: usize) -> (usize, String) {
        self.ws.read_with(cx, |w, _| {
            let (i, r) = w.sidebar_rows().iter().enumerate().filter(|(_, r)| r.label == label).nth(nth).unwrap_or_else(|| panic!("no row {label} #{nth}"));
            (i, r.key.clone())
        })
    }
    fn start(&self, cx: &mut TestAppContext, key: &str) {
        self.ws.update(cx, |w, cx| w.sidebar_drag_start(key, cx));
        cx.run_until_parked();
    }
    fn hover(&self, cx: &mut TestAppContext, key: &str, ix: usize, frac: f32) {
        self.ws.update(cx, |w, cx| w.sidebar_hover(key, Some(ix), Pointer::Row { index: ix, frac }, cx));
    }
    fn drop_on(&self, cx: &mut TestAppContext, ix: usize) {
        self.ws.update(cx, |w, cx| w.sidebar_drop(Some(ix), cx));
        cx.run_until_parked();
    }
    fn mark(&self, cx: &TestAppContext) -> Mark {
        self.ws.read_with(cx, |w, _| w.sidebar_mark())
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
}

#[gpui_kit::test]
fn drag_heading_within_closed_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n* C\n")], &[]);
    let (_, c) = fx.row(cx, "C", 0);
    let (b_ix, _) = fx.row(cx, "B", 0);
    fx.start(cx, &c);
    fx.hover(cx, &c, b_ix, 0.1);
    fx.drop_on(cx, b_ix);
    assert_eq!(fx.disk("a.org"), "* A\n* C\n* B\n");
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved C"));
    assert_eq!(fx.mark(cx), Mark::None);
}

#[gpui_kit::test]
fn drag_heading_into_heading_of_other_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &[]);
    let (_, x) = fx.row(cx, "X", 0);
    let (t_ix, _) = fx.row(cx, "T", 0);
    fx.start(cx, &x);
    fx.hover(cx, &x, t_ix, 0.5);
    assert_eq!(fx.mark(cx), Mark::Into { row: t_ix });
    fx.drop_on(cx, t_ix);
    assert_eq!((fx.disk("a.org"), fx.disk("b.org")), ("* Y\n".into(), "* T\n** X\n".into()));
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved X to b.org"));
}

#[gpui_kit::test]
fn drag_heading_onto_file_row(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* X\n* Y\n"), ("b.org", "* T\n")], &[]);
    let (_, x) = fx.row(cx, "X", 0);
    let (b_ix, _) = fx.row(cx, "b.org", 0);
    fx.start(cx, &x);
    fx.hover(cx, &x, b_ix, 0.5);
    fx.drop_on(cx, b_ix);
    assert_eq!((fx.disk("a.org"), fx.disk("b.org")), ("* Y\n".into(), "* T\n* X\n".into()));
}

#[gpui_kit::test]
fn drag_in_dirty_buffer_with_repeated_titles(cx: &mut TestAppContext) {
    let text = "* 2026-11-01\n** Notes\nalpha\n* 2026-11-02\n** Notes\nbeta\n* 2026-11-03\n";
    let fx = build(cx, &[("j.org", text)], &["j.org"]);
    fx.ed_of(cx, "j.org").update(cx, |e, cx| {
        e.insert_at_point("* New\n", cx);
    });
    cx.run_until_parked();
    assert!(fx.ed_of(cx, "j.org").read_with(cx, |e, cx| e.is_dirty(cx)));
    // The rows still show the saved text; the drag starts on the second Notes of those rows.
    let (_, second) = fx.row(cx, "Notes", 1);
    fx.start(cx, &second);
    let (new_ix, _) = fx.row(cx, "New", 0);
    fx.hover(cx, &second, new_ix, 0.1);
    fx.drop_on(cx, new_ix);
    let buf = fx.ed_of(cx, "j.org").read_with(cx, |e, cx| e.text(cx).to_string());
    assert_eq!(buf, "* Notes\nbeta\n* New\n* 2026-11-01\n** Notes\nalpha\n* 2026-11-02\n* 2026-11-03\n");
}

#[gpui_kit::test]
fn drop_without_hover_does_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n")], &[]);
    let (_, b) = fx.row(cx, "B", 0);
    let (a_ix, _) = fx.row(cx, "A", 0);
    fx.start(cx, &b);
    fx.drop_on(cx, a_ix);
    assert_eq!(fx.disk("a.org"), "* A\n* B\n");
    assert_eq!(fx.echo(cx), None);
    assert_eq!(fx.mark(cx), Mark::None);
}

#[gpui_kit::test]
fn escape_cancels(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n")], &[]);
    let (_, b) = fx.row(cx, "B", 0);
    let (a_ix, _) = fx.row(cx, "A", 0);
    fx.start(cx, &b);
    fx.hover(cx, &b, a_ix, 0.1);
    assert_ne!(fx.mark(cx), Mark::None);
    fx.ws.update(cx, |w, cx| w.sidebar_drag_cancel(cx));
    assert_eq!(fx.mark(cx), Mark::None);
    fx.drop_on(cx, a_ix);
    assert_eq!(fx.disk("a.org"), "* A\n* B\n");
    assert_eq!(fx.echo(cx), None);
}

#[gpui_kit::test]
fn escape_then_hover_and_drop_moves_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n* C\n")], &[]);
    let (_, c) = fx.row(cx, "C", 0);
    let (b_ix, _) = fx.row(cx, "B", 0);
    fx.start(cx, &c);
    fx.hover(cx, &c, b_ix, 0.1);
    assert!(fx.ws.update(cx, |w, cx| w.sidebar_drag_escape(cx)));
    // GPUI's drag goes on while the button is held: more moves, then the release.
    fx.hover(cx, &c, b_ix, 0.1);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.sidebar_drag_row()), None);
    assert_eq!(fx.mark(cx), Mark::None);
    fx.drop_on(cx, b_ix);
    assert_eq!(fx.disk("a.org"), "* A\n* B\n* C\n");
    assert_eq!(fx.echo(cx), None);
    assert_eq!(fx.ws.read_with(cx, |w, _| w.sidebar_drag_row()), None);
}

#[gpui_kit::test]
fn fresh_drag_after_escape_moves_normally(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n* C\n")], &[]);
    let (_, c) = fx.row(cx, "C", 0);
    let (b_ix, _) = fx.row(cx, "B", 0);
    fx.start(cx, &c);
    fx.hover(cx, &c, b_ix, 0.1);
    fx.ws.update(cx, |w, cx| w.sidebar_drag_escape(cx));
    fx.drop_on(cx, b_ix);
    assert_eq!(fx.disk("a.org"), "* A\n* B\n* C\n");
    fx.start(cx, &c);
    fx.hover(cx, &c, b_ix, 0.1);
    fx.drop_on(cx, b_ix);
    assert_eq!(fx.disk("a.org"), "* A\n* C\n* B\n");
}

#[gpui_kit::test]
fn marks_follow_hover(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n** A1\n* B\n")], &[]);
    let (_, b) = fx.row(cx, "B", 0);
    let (a1_ix, _) = fx.row(cx, "A1", 0);
    fx.start(cx, &b);
    fx.hover(cx, &b, a1_ix, 0.1);
    assert_eq!(fx.mark(cx), Mark::Line { boundary: a1_ix, depth: 2 });
    fx.hover(cx, &b, a1_ix, 0.5);
    assert_eq!(fx.mark(cx), Mark::Into { row: a1_ix });
    // Over the dragged row itself there is no target.
    let (b_ix, _) = fx.row(cx, "B", 0);
    fx.hover(cx, &b, b_ix, 0.5);
    assert_eq!(fx.mark(cx), Mark::None);
    // Released over a different row than the plan was drawn for does nothing.
    fx.hover(cx, &b, a1_ix, 0.5);
    let (a_ix, _) = fx.row(cx, "A", 0);
    fx.drop_on(cx, a_ix);
    assert_eq!(fx.disk("a.org"), "* A\n** A1\n* B\n");
    assert_eq!(fx.mark(cx), Mark::None);
}

#[gpui_kit::test]
fn click_still_opens_heading(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* A\n* B\n")], &[]);
    let (ix, _) = fx.row(cx, "B", 0);
    let off = fx.ws.read_with(cx, |w, _| match &w.sidebar_rows()[ix].kind {
        RowKind::Heading { offset, .. } => *offset,
        _ => panic!("not a heading"),
    });
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.click_row(ix, window, cx))).unwrap();
    cx.run_until_parked();
    assert_eq!(fx.ed_of(cx, "a.org").read_with(cx, |e, _| e.point()), off);
}
