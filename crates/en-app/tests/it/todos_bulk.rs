//! Issue #422: the TODOs view's bulk bar. Mark DONE over ticked rows: one undo step per file, a narrowed
//! file refused while the others proceed.
use en_app::agenda_bulk::{BulkOp, BulkSummary};
use en_app::agenda_view::ViewId;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;
use std::rc::Rc;

const A: &str = "* TODO One\nbody\n* TODO Two\nSCHEDULED: <2026-11-22 Sun>\n* NOTE Plain\n";
const N: &str = "* TODO Narrow one\n* TODO Narrow two\n";
const T: &str = "* Target\n";
const C: &str = "* TODO Closed one\n* TODO Closed two\n";

fn put(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap(); // gate: allowed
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
    for (n, t) in [("a.org", A), ("n.org", N), ("c.org", C), ("t.org", T)] {
        put(&root.path().join(n), t);
    }
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws): (AnyWindowHandle, _) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    ws.update(cx, |w, _| w.set_clock(Rc::new(|| org_core::Stamp { year: 2026, month: 11, day: 21, weekday: 5, hour: 14, minute: 3 })));
    let fx = Fx { win, ws, root, _data: data };
    for f in ["a.org", "n.org"] {
        fx.open(cx, f);
    }
    // Narrow n.org to its first heading.
    fx.open(cx, "n.org");
    fx.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap().update(cx, |e, cx| e.narrow_to_heading(0, cx));
    cx.run_until_parked();
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_agenda(ViewId::Todo, window, cx))).unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, rel: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(rel), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn ed(&self, cx: &mut TestAppContext, rel: &str) -> Entity<en_editor::OrgEditor> {
        self.open(cx, rel);
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("open")
    }
    fn buf(&self, cx: &mut TestAppContext, rel: &str) -> String {
        self.ed(cx, rel).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn tick(&self, cx: &mut TestAppContext, titles: &[&str]) {
        let rows = self.ws.read_with(cx, |w, cx| w.todo_model(cx)).unwrap().flat();
        for t in titles {
            let r = rows.iter().find(|r| r.title == *t).unwrap_or_else(|| panic!("row {t}"));
            let k = r.key.clone();
            self.ws.update(cx, |w, cx| w.todo_toggle_checked(k, cx));
        }
    }
    fn run(&self, cx: &mut TestAppContext, op: BulkOp) -> BulkSummary {
        let t = self.ws.update(cx, |w, cx| w.todo_bulk(op, cx));
        cx.run_until_parked();
        cx.foreground_executor().block_test(t)
    }
}

#[gpui_kit::test]
fn bulk_done_is_one_undo_step_per_file(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.tick(cx, &["One", "Two"]);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.todo_checked(cx).len()), 2);
    let s = fx.run(cx, BulkOp::Done);
    assert_eq!((s.changed, s.files), (2, 1));
    let after = fx.buf(cx, "a.org");
    assert!(after.contains("* DONE One\n") && after.contains("* DONE Two\n"), "{after}");
    assert!(fx.ws.read_with(cx, |w, _| w.echo().map(|e| e.to_string())).unwrap_or_default().contains("Marked 2 DONE in 1 file"));
    fx.ed(cx, "a.org").update(cx, |e, cx| e.undo(cx));
    assert_eq!(fx.buf(cx, "a.org"), A, "one undo restores every heading of the file");
}

#[gpui_kit::test]
fn narrowed_file_is_refused_while_others_proceed(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.tick(cx, &["Narrow one", "Narrow two", "Closed one", "Closed two"]);
    let s = fx.run(cx, BulkOp::Done);
    assert_eq!((s.changed, s.files, s.refused.len()), (2, 1, 1), "{s:?}");
    assert_eq!(fx.buf(cx, "n.org"), N, "the narrowed file is untouched");
    assert_eq!(std::fs::read_to_string(fx.root.path().join("c.org")).unwrap(), "* DONE Closed one\n* DONE Closed two\n");
}

#[gpui_kit::test]
fn bulk_refile_moves_every_ticked_heading(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.tick(cx, &["One", "Two"]);
    let dest = fx.ws.read_with(cx, |w, cx| w.indexed_heading_ref(Path::new("t.org"), 0, cx)).expect("target ref");
    let dest = en_app::outline_move::DestRef::Into(dest);
    let t = fx.ws.update(cx, |w, cx| w.todo_bulk_refile(dest, cx));
    cx.run_until_parked();
    let s = cx.foreground_executor().block_test(t);
    assert_eq!((s.changed, s.refused.len()), (2, 0), "{s:?}");
    let src = fx.buf(cx, "a.org");
    assert!(!src.contains("One") && !src.contains("Two") && src.contains("Plain"), "{src}");
    let tgt = fx.buf(cx, "t.org");
    assert!(tgt.starts_with("* Target\n** TODO ") && tgt.contains("One\nbody\n") && tgt.contains("Two\nSCHEDULED"), "{tgt}");
    assert!(fx.ws.read_with(cx, |w, _| w.echo().map(|e| e.to_string())).unwrap_or_default().contains("Refiled 2"));
}
