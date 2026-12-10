use en_app::completing::{Accepted, Candidate, Payload, Request, Source};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

type Got = Rc<RefCell<Vec<Accepted>>>;

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, text).unwrap(); // gate: allowed
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), "* Home\nThe roof leaks.\n");
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.path().to_path_buf()),
        data_dir: Some(data.path().to_path_buf()),
        ..Default::default()
    };
    let (win, ws) = cx
        .update(|cx| {
            gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| {
                Workspace::build(args, window, cx)
            })
        })
        .expect("open window");
    let fx = Fx { win, ws, _root: root, _data: data };
    cx.run_until_parked();
    let ws = fx.ws.clone();
    cx.update_window(win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new("a.org"), window, cx))).unwrap();
    cx.run_until_parked();
    fx.focus_editor(cx);
    fx
}

fn req(texts: &[&str], got: &Got) -> Request {
    let candidates = texts
        .iter()
        .map(|t| Candidate { text: t.to_string(), annotation: None, payload: Payload::None })
        .collect();
    let got = got.clone();
    Request::new(
        "M-x ",
        "test-prompt",
        vec![Source { name: "", narrow: None, candidates }],
        Rc::new(move |a, _, _, _| got.borrow_mut().push(a)),
    )
}

impl Fx {
    fn focus_editor(&self, cx: &mut TestAppContext) {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
        cx.update_window(self.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    }
    fn keys(&self, cx: &mut TestAppContext, keys: &str) {
        cx.simulate_keystrokes(self.win, keys);
        cx.run_until_parked();
    }
    fn park(&self, cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
    }
    fn read(&self, cx: &mut TestAppContext, r: Request) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.completing_read(r, window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn setting(&self, cx: &mut TestAppContext, k: &str, v: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.set_setting(k, v, window, cx)))
            .unwrap()
            .unwrap();
        cx.run_until_parked();
    }
    fn closed(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.minibuffer().is_none() && w.minibuffer_depth() == 0)
    }
}


fn preq(texts: &[&str], log: &Rc<RefCell<Vec<Option<String>>>>, restores: &Rc<RefCell<usize>>) -> Request {
    let got: Got = Rc::default();
    let mut r = req(texts, &got);
    let log = log.clone();
    r.preview = Some(Rc::new(move |c, _, _, _| log.borrow_mut().push(c.map(|c| c.text))));
    let restores = restores.clone();
    r.restore = Some(Rc::new(move |_, _, _, _| *restores.borrow_mut() += 1));
    r
}

#[gpui_kit::test]
fn preview_after_rest_and_restore_once(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.setting(cx, "minibuffer_reverse", "false");
    let log = Rc::new(RefCell::new(Vec::new()));
    let restores = Rc::new(RefCell::new(0usize));
    fx.read(cx, preq(&["a", "b", "c"], &log, &restores));
    assert!(log.borrow().is_empty(), "no preview before the selection has rested");
    fx.park(cx);
    assert_eq!(*log.borrow(), vec![Some("a".to_string())]);
    fx.keys(cx, "down");
    fx.keys(cx, "down");
    fx.park(cx);
    assert_eq!(*log.borrow(), vec![Some("a".to_string()), Some("c".to_string())], "one call for the two moves");
    fx.keys(cx, "ctrl-g");
    assert_eq!(*restores.borrow(), 1);
    fx.park(cx);
    assert_eq!(*restores.borrow(), 1);
    assert_eq!(log.borrow().len(), 2, "no preview after the minibuffer closed");
    let (log2, restores2) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(0usize)));
    fx.read(cx, preq(&["a", "b", "c"], &log2, &restores2));
    fx.park(cx);
    fx.keys(cx, "enter");
    assert!(fx.closed(cx));
    assert_eq!(*restores2.borrow(), 0, "accept does not restore");
    assert_eq!(*restores.borrow(), 1);
    // Nothing matches: the hook gets None.
    let (log3, restores3) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(0usize)));
    let mut r = preq(&["a", "b"], &log3, &restores3);
    r.require_match = false;
    fx.read(cx, r);
    fx.park(cx);
    fx.keys(cx, "z");
    fx.park(cx);
    assert_eq!(log3.borrow().last(), Some(&None));
    fx.keys(cx, "ctrl-g");
}

#[gpui_kit::test]
fn annotation_right_aligned(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.setting(cx, "minibuffer_reverse", "false");
    let got: Got = Rc::default();
    let mut r = req(&["narrow-to-subtree"], &got);
    r.sources[0].candidates[0].annotation = Some("C-x n s  Narrow to the subtree".to_string());
    fx.read(cx, r);
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let content = vcx.debug_bounds("mb-content-0").expect("row content drawn");
    let ann = vcx.debug_bounds("mb-annotation-0").expect("annotation drawn");
    let text = vcx.debug_bounds("mb-text-0").expect("candidate text drawn");
    let d = (content.right() - ann.right()).abs();
    assert!(d <= gpui_kit::px(1.), "annotation right edge off by {d:?}");
    assert!(text.right() <= ann.left(), "text and annotation overlap");
}
