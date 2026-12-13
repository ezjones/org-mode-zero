use en_app::completing::{Accepted, Candidate, Payload, Request, Source};
use en_app::minibuffer::MbRow;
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
    fn rows(&self, cx: &TestAppContext) -> Vec<MbRow> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.drawn_rows())
    }
    fn cands(&self, cx: &TestAppContext) -> Vec<(String, bool)> {
        self.rows(cx)
            .into_iter()
            .filter_map(|r| match r {
                MbRow::Cand { text, selected, .. } => Some((text, selected)),
                MbRow::Header(_) => None,
            })
            .collect()
    }
    fn prompt_line(&self, cx: &TestAppContext) -> String {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
        mb.read_with(cx, |m, _| m.prompt_line())
    }
    fn closed(&self, cx: &TestAppContext) -> bool {
        self.ws.read_with(cx, |w, _| w.minibuffer().is_none() && w.minibuffer_depth() == 0)
    }
    fn editor_focused(&self, cx: &mut TestAppContext) -> bool {
        let ed = self.ws.read_with(cx, |w, _| w.editor().cloned()).unwrap();
        cx.update_window(self.win, |_, window, cx| ed.read(cx).focus_handle().is_focused(window)).unwrap()
    }
}

#[gpui_kit::test]
fn echo_when_idle(cx: &mut TestAppContext) {
    let fx = build(cx);
    let ws = fx.ws.clone();
    cx.update(|cx| ws.update(cx, |w, cx| w.message("Hi", cx)));
    cx.run_until_parked();
    assert_eq!(fx.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string())).as_deref(), Some("Hi"));
    assert!(fx.ws.read_with(cx, |w, _| w.minibuffer().is_none()));
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("echo-area").is_some(), "the echo area is drawn");
}

#[gpui_kit::test]
fn completing_read_filters_and_accepts(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["widen", "narrow-to-subtree", "next-line"], &got));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 1);
    cx.simulate_input(fx.win, "nar");
    fx.park(cx);
    assert_eq!(fx.cands(cx).into_iter().map(|c| c.0).collect::<Vec<_>>(), ["narrow-to-subtree"]);
    assert!(fx.prompt_line(cx).starts_with("1/1 "), "{}", fx.prompt_line(cx));
    fx.keys(cx, "enter");
    let want = Candidate { text: "narrow-to-subtree".into(), annotation: None, payload: Payload::None };
    assert_eq!(*got.borrow(), [Accepted::Candidate(want)]);
    assert!(fx.closed(cx));
    assert!(fx.editor_focused(cx), "the editor has focus again");
    let recent = fx.ws.read_with(cx, |w, _| w.histories().get("test-prompt").map(|h| h.recent.clone()));
    assert_eq!(recent.unwrap()[0], "narrow-to-subtree");
}

#[gpui_kit::test]
fn reverse_layout_and_keys(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    let sel = |c: &Vec<(String, bool)>| c.iter().position(|x| x.1);
    fx.read(cx, req(&["aa", "ab", "ac"], &got));
    let c = fx.cands(cx);
    assert_eq!(c.len(), 3);
    assert_eq!(sel(&c), Some(2), "reverse: the best match is the last row");
    fx.keys(cx, "up");
    assert_eq!(sel(&fx.cands(cx)), Some(1), "up: second from the bottom");
    fx.keys(cx, "escape");
    fx.setting(cx, "minibuffer_reverse", "false");
    fx.read(cx, req(&["aa", "ab", "ac"], &got));
    assert_eq!(sel(&fx.cands(cx)), Some(0), "not reversed: the first row");
    fx.keys(cx, "down");
    assert_eq!(sel(&fx.cands(cx)), Some(1));
}

#[gpui_kit::test]
fn rows_setting_limits(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    let texts: Vec<String> = (0..40).map(|i| format!("cand{i:02}")).collect();
    let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
    fx.setting(cx, "minibuffer_rows", "10");
    fx.read(cx, req(&refs, &got));
    assert_eq!(fx.cands(cx).len(), 10);
    fx.keys(cx, "alt->");
    let c = fx.cands(cx);
    assert_eq!(c.len(), 10);
    assert_eq!(c.iter().find(|x| x.1).map(|x| x.0.as_str()), Some("cand39"), "the 40th match");
}

#[gpui_kit::test]
fn alt_enter_accepts_input(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    let mut r = req(&["aa", "bb"], &got);
    r.require_match = false;
    fx.read(cx, r);
    cx.simulate_input(fx.win, "zz");
    fx.park(cx);
    fx.keys(cx, "alt-enter");
    assert_eq!(*got.borrow(), [Accepted::Input("zz".into())]);
    assert!(fx.closed(cx));
}

#[gpui_kit::test]
fn quit_keys(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["aa", "bb"], &got));
    fx.keys(cx, "ctrl-g");
    assert!(fx.closed(cx));
    assert!(got.borrow().is_empty());
    assert!(fx.ws.read_with(cx, |w, _| w.echo().is_none()));
    fx.read(cx, req(&["aa", "bb"], &got));
    assert!(!fx.closed(cx));
    fx.keys(cx, "escape");
    assert!(fx.closed(cx));
    assert!(got.borrow().is_empty());
    assert!(fx.ws.read_with(cx, |w, _| w.echo().is_none()));
}

#[gpui_kit::test]
fn big_candidate_set_off_thread(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    let texts: Vec<String> = (0..50_000).map(|i| format!("c{i}")).collect();
    let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
    fx.read(cx, req(&refs, &got));
    cx.simulate_input(fx.win, "c4999");
    fx.park(cx);
    let c = fx.cands(cx);
    let best = c.iter().find(|x| x.1).map(|x| x.0.clone());
    assert_eq!(best.as_deref(), Some("c4999"));
    assert!(c.len() <= 15, "at most minibuffer_rows candidate rows, got {}", c.len());
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("minibuffer").is_some(), "the minibuffer is drawn");
}

fn two_sources(got: &Got) -> Request {
    let c = |t: &str| Candidate { text: t.into(), annotation: None, payload: Payload::None };
    let got = got.clone();
    Request::new(
        "Go: ",
        "test-narrow",
        vec![
            Source { name: "Tabs", narrow: Some('t'), candidates: vec![c("alpha")] },
            Source { name: "Files", narrow: Some('f'), candidates: vec![c("beta")] },
        ],
        Rc::new(move |a, _, _, _| got.borrow_mut().push(a)),
    )
}

fn input_text(fx: &Fx, cx: &TestAppContext) -> String {
    let mb = fx.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
    mb.read_with(cx, |m, cx| m.input_text(cx))
}

#[gpui_kit::test]
fn tab_inserts_and_refreshes(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["widen", "narrow-to-subtree", "next-line"], &got));
    cx.simulate_input(fx.win, "nar");
    fx.park(cx);
    fx.keys(cx, "tab");
    fx.park(cx);
    assert_eq!(input_text(&fx, cx), "narrow-to-subtree");
    assert_eq!(fx.cands(cx).len(), 1);
}

#[gpui_kit::test]
fn history_keys(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["widen", "next-line"], &got));
    cx.simulate_input(fx.win, "widen");
    fx.park(cx);
    fx.keys(cx, "enter");
    fx.read(cx, req(&["widen", "next-line"], &got));
    fx.keys(cx, "alt-p");
    fx.park(cx);
    assert_eq!(input_text(&fx, cx), "widen");
    fx.keys(cx, "alt-n");
    fx.park(cx);
    assert_eq!(input_text(&fx, cx), "");
}

#[gpui_kit::test]
fn backspace_falls_through(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["aa", "bb"], &got));
    cx.simulate_input(fx.win, "ab");
    fx.park(cx);
    fx.keys(cx, "backspace");
    assert_eq!(input_text(&fx, cx), "a");
}

#[gpui_kit::test]
fn narrow_and_widen(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, two_sources(&got));
    cx.simulate_input(fx.win, "t ");
    fx.park(cx);
    assert_eq!(fx.cands(cx).len(), 1);
    assert_eq!(input_text(&fx, cx), "");
    fx.keys(cx, "backspace");
    fx.park(cx);
    let rows = fx.rows(cx);
    assert_eq!(rows.iter().filter(|r| matches!(r, MbRow::Cand { .. })).count(), 2);
    assert_eq!(rows.iter().filter(|r| matches!(r, MbRow::Header(_))).count(), 2);
    cx.simulate_input(fx.win, "<");
    fx.park(cx);
    let texts: Vec<String> = fx.cands(cx).into_iter().map(|c| c.0).collect();
    assert!(texts.contains(&"t Tabs".to_string()) && texts.contains(&"f Files".to_string()), "{texts:?}");
}

#[gpui_kit::test]
fn recursive_minibuffer(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["aa", "bb"], &got));
    fx.read(cx, req(&["cc", "dd"], &got));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 2);
    assert!(fx.prompt_line(cx).starts_with("[2] "), "{}", fx.prompt_line(cx));
    fx.keys(cx, "ctrl-g");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 1);
    assert!(!fx.prompt_line(cx).starts_with("[2] "));
    cx.simulate_input(fx.win, "bb");
    fx.park(cx);
    assert_eq!(input_text(&fx, cx), "bb", "the outer prompt has focus");
    fx.keys(cx, "ctrl-g");
    assert!(fx.closed(cx));
}

#[gpui_kit::test]
fn ctrl_x_prefix_inside_minibuffer(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["aa", "bb"], &got));
    fx.keys(cx, "ctrl-x b");
    // `ctrl-x b` runs switch-to-buffer from inside the minibuffer: a second, recursive one opens.
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 2);
    fx.keys(cx, "escape");
    fx.keys(cx, "escape");
    fx.setting(cx, "preset", "windows");
    fx.read(cx, req(&["aa", "bb"], &got));
    cx.simulate_input(fx.win, "abc");
    fx.park(cx);
    fx.keys(cx, "ctrl-a ctrl-x");
    fx.park(cx);
    assert_eq!(input_text(&fx, cx), "");
}

fn click(vcx: &mut gpui_kit::VisualTestContext, sel: &str) {
    let sel: &'static str = Box::leak(sel.to_string().into_boxed_str());
    let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn"));
    vcx.simulate_click(b.center(), Default::default());
    vcx.run_until_parked();
}

#[gpui_kit::test]
fn click_candidate_selects_and_accepts(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["alpha", "beta", "gamma"], &got));
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let idx = fx
        .ws
        .read_with(&vcx, |w, _| w.minibuffer().cloned())
        .unwrap()
        .read_with(&vcx, |m, _| {
            m.drawn_rows()
                .into_iter()
                .filter_map(|r| match r {
                    MbRow::Cand { text, .. } => Some(text),
                    MbRow::Header(_) => None,
                })
                .position(|t| t == "beta")
                .unwrap()
        });
    click(&mut vcx, &format!("mb-content-{idx}"));
    let want = Candidate { text: "beta".into(), annotation: None, payload: Payload::None };
    assert_eq!(*got.borrow(), [Accepted::Candidate(want)]);
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 0);
}

#[gpui_kit::test]
fn click_close_button_dismisses_and_restores(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    let restored = Rc::new(RefCell::new(0usize));
    let r_flag = restored.clone();
    let mut r = req(&["alpha", "beta"], &got);
    r.restore = Some(Rc::new(move |_, _, _, _| *r_flag.borrow_mut() += 1));
    fx.read(cx, r);
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    click(&mut vcx, "mb-close");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 0);
    assert!(got.borrow().is_empty());
    assert_eq!(*restored.borrow(), 1);
}

#[gpui_kit::test]
fn click_header_in_minibuffer_keeps_focus(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, two_sources(&got));
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    // Clicking the minibuffer header/chrome must not steal focus to Workspace.
    let panel = vcx.debug_bounds("minibuffer").expect("minibuffer drawn");
    vcx.simulate_click(gpui_kit::point(panel.left() + gpui_kit::px(4.), panel.top() + gpui_kit::px(4.)), Default::default());
    vcx.run_until_parked();
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 0, "Escape still works after clicking minibuffer chrome");
}

#[gpui_kit::test]
fn click_directory_navigates_when_dir_enter(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    let mut r = req(&["sub/", "a.org"], &got);
    r.dir_enter = true;
    fx.read(cx, r);
    let mut vcx = gpui_kit::VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();
    let idx = fx
        .ws
        .read_with(&vcx, |w, _| w.minibuffer().cloned())
        .unwrap()
        .read_with(&vcx, |m, _| {
            m.drawn_rows()
                .into_iter()
                .filter_map(|r| match r {
                    MbRow::Cand { text, .. } => Some(text),
                    MbRow::Header(_) => None,
                })
                .position(|t| t == "sub/")
                .unwrap()
        });
    click(&mut vcx, &format!("mb-content-{idx}"));
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 1, "dir_enter keeps minibuffer open");
    assert_eq!(
        fx.ws.read_with(&vcx, |w, cx| w.minibuffer().unwrap().read(cx).input_text(cx)),
        "sub/",
    );
    assert!(got.borrow().is_empty());
    // Focus stays in the minibuffer so Escape still dismisses it.
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 0);
}

#[gpui_kit::test]
fn recursive_minibuffer_refocuses_outer_even_when_prior_was_editor(cx: &mut TestAppContext) {
    let fx = build(cx);
    let got: Got = Rc::default();
    fx.read(cx, req(&["aa", "bb"], &got));
    // Simulate focus having moved out of the outer minibuffer before an inner one opens.
    fx.focus_editor(cx);
    fx.read(cx, req(&["cc", "dd"], &got));
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 2);
    fx.keys(cx, "escape");
    assert_eq!(fx.ws.read_with(cx, |w, _| w.minibuffer_depth()), 1);
    fx.keys(cx, "escape");
    assert!(fx.closed(cx), "outer minibuffer received focus back and closed on Escape");
}
