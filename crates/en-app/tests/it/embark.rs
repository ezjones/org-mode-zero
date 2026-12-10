use en_app::completing::{Accepted, Candidate, Payload, Request, Source};
use en_app::embark::actions;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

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
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    cx.update_window(win, |_, window, cx| ed.read(cx).focus_handle().clone().focus(window, cx)).unwrap();
    cx.run_until_parked();
    fx
}

impl Fx {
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
    fn mb(&self, cx: &TestAppContext) -> Entity<en_app::minibuffer::Minibuffer> {
        self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer open")
    }
    fn embark_open(&self, cx: &TestAppContext) -> bool {
        self.mb(cx).read_with(cx, |m, _| m.embark_open())
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
    }
}

fn cand(text: &str, payload: Payload) -> Candidate {
    Candidate { text: text.into(), annotation: None, payload }
}

fn req(cands: Vec<Candidate>) -> Request {
    let got: Rc<RefCell<Vec<Accepted>>> = Rc::default();
    Request::new(
        "M-x ",
        "test-embark",
        vec![Source { name: "", narrow: None, candidates: cands }],
        Rc::new(move |a, _, _, _| got.borrow_mut().push(a)),
    )
}

fn keys_of(p: &Payload) -> Vec<char> {
    actions(p).iter().map(|a| a.key).collect()
}

#[test]
fn actions_per_payload() {
    assert_eq!(keys_of(&Payload::Command("app::about")), ['r', 'h']);
    let h = |id: Option<&str>| Payload::Heading { path: PathBuf::from("/x/a.org"), offset: 0, id: id.map(String::from) };
    assert_eq!(keys_of(&h(None)), ['o', 's', 'n', 'v', 'w', 'c']);
    assert_eq!(keys_of(&h(Some("abc"))), ['o', 's', 'n', 'v', 'w', 'i', 'c']);
    assert_eq!(keys_of(&Payload::Path(PathBuf::from("/x/a.org"))), ['o', 's', 'v', 'w', 'f', 'm', 'i']);
    assert_eq!(keys_of(&Payload::Tab(0)), ['o', 'k']);
    assert_eq!(keys_of(&Payload::Theme("doom-one")), ['a']);
    assert_eq!(keys_of(&Payload::Setting("show_markup")), ['a']);
    assert!(keys_of(&Payload::None).is_empty());
}

fn labels_of(p: &Payload) -> Vec<&'static str> {
    actions(p).iter().map(|a| a.label).collect()
}

#[test]
fn labels_are_title_case_for_every_payload() {
    let fm = en_app::reveal::label(en_app::reveal::current_os());
    assert_eq!(
        labels_of(&Payload::Path(PathBuf::from("/x/a.org"))),
        ["Open", "Open in Split", "Show in Sidebar", "Copy Path", fm, "Move to Folder\u{2026}", "Icon and Colour\u{2026}"]
    );
    let h = |id: Option<&str>| Payload::Heading { path: PathBuf::from("/x/a.org"), offset: 0, id: id.map(String::from) };
    assert_eq!(labels_of(&h(Some("abc"))), ["Open", "Open in Split", "Narrow", "Show in Sidebar", "Copy Path", "Copy ID", "Icon and Colour\u{2026}"]);
    assert_eq!(labels_of(&Payload::Command("app::about")), ["Run", "Describe"]);
    assert_eq!(labels_of(&Payload::Line { path: PathBuf::from("/x/a.org"), offset: 0 }), ["Open"]);
    assert_eq!(labels_of(&Payload::Tab(0)), ["Open", "Close"]);
    assert_eq!(labels_of(&Payload::Theme("doom-one")), ["Apply"]);
}

#[gpui_kit::test]
fn ctrl_dot_lists_and_runs(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.read(cx, req(vec![cand("about", Payload::Command("app::about"))]));
    assert!(!fx.embark_open(cx));
    fx.keys(cx, "ctrl-.");
    assert!(fx.embark_open(cx));
    assert_eq!(fx.mb(cx).read_with(cx, |m, _| m.embark_rows()), [('r', "Run"), ('h', "Describe")]);
    fx.keys(cx, "r");
    fx.park(cx);
    assert!(fx.ws.read_with(cx, |w, _| w.minibuffer().is_none()), "the minibuffer closed");
    let echo = fx.echo(cx).expect("echo");
    assert!(echo.starts_with("Org Mode Zero "), "{echo}");
}

#[gpui_kit::test]
fn escape_closes_only_the_popup(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.read(cx, req(vec![cand("about", Payload::Command("app::about"))]));
    fx.keys(cx, "ctrl-.");
    assert!(fx.embark_open(cx));
    fx.keys(cx, "escape");
    assert!(fx.ws.read_with(cx, |w, _| w.minibuffer().is_some()), "the minibuffer stays");
    assert!(!fx.embark_open(cx));
    fx.keys(cx, "ctrl-.");
    fx.keys(cx, "ctrl-g");
    assert!(fx.ws.read_with(cx, |w, _| w.minibuffer().is_some()));
    assert!(!fx.embark_open(cx));
}

#[gpui_kit::test]
fn copy_path_writes_clipboard(cx: &mut TestAppContext) {
    let fx = build(cx);
    fx.read(cx, req(vec![cand("a.org", Payload::Path(PathBuf::from("/x/a.org")))]));
    fx.keys(cx, "ctrl-.");
    fx.keys(cx, "w");
    fx.park(cx);
    assert!(fx.ws.read_with(cx, |w, _| w.minibuffer().is_none()));
    let text = cx.read_from_clipboard().and_then(|i| i.text());
    assert_eq!(text.as_deref(), Some("/x/a.org"));
}

#[gpui_kit::test]
fn ctrl_comma_collects(cx: &mut TestAppContext) {
    let fx = build(cx);
    let tabs_before = fx.ws.read_with(cx, |w, cx| w.tab_titles(cx));
    fx.read(
        cx,
        req(vec![
            cand("alpha", Payload::Command("app::about")),
            cand("alps", Payload::Command("app::about")),
            cand("beta", Payload::Command("app::about")),
        ]),
    );
    cx.simulate_input(fx.win, "al");
    fx.park(cx);
    fx.keys(cx, "ctrl-,");
    fx.park(cx);
    assert!(fx.ws.read_with(cx, |w, _| w.minibuffer().is_none()));
    let view = fx.ws.read_with(cx, |w, cx| w.collect_view(cx)).expect("a Collect tab is active");
    assert_eq!(view.read_with(cx, |v, _| v.title().to_string()), "*Collect: M-x*");
    let mut texts: Vec<String> = view.read_with(cx, |v, _| v.rows().iter().map(|c| c.text.clone()).collect());
    texts.sort();
    assert_eq!(texts, ["alpha", "alps"]);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.active_path(cx)), None);
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.tab_titles(cx)).len(), tabs_before.len() + 1);
    fx.keys(cx, "ctrl-x k");
    assert_eq!(fx.ws.read_with(cx, |w, cx| w.tab_titles(cx)), tabs_before);
    assert!(fx.ws.read_with(cx, |w, cx| w.collect_view(cx)).is_none());
}
