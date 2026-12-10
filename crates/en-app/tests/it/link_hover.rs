//! Link hover wiring (#264): `link_hover` is called directly, no pixels.
use en_app::workspace::{Args, Workspace};
use gpui_kit::{point, px, AnyWindowHandle, AppContext as _, Entity, TestAppContext};
use std::path::Path;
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

const X: &str = "* H\ngo there\n** sub\nbody\n* Other\n";
const B: &str = "* S\n* TODO T :a:b:\nfirst line\nsecond line\n";
const C: &str = "* U\nother body\n";

/// `x.org` is open; `b.org` and `c.org` are on disk only. `settings` is `settings.json`.
fn build(cx: &mut TestAppContext, settings: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    for (n, t) in [("x.org", X), ("b.org", B), ("c.org", C)] {
        put(&root.path().join(n), t);
    }
    put(&data.path().join("settings.json"), settings);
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
    fx.open(cx, "x.org");
    fx
}

impl Fx {
    fn open(&self, cx: &mut TestAppContext, rel: &str) {
        let ws = self.ws.clone();
        cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| w.open_file(Path::new(rel), window, cx))).unwrap();
        cx.run_until_parked();
    }
    fn ed(&self, cx: &TestAppContext) -> Entity<en_editor::OrgEditor> {
        self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
    }
    /// Hovers `target` as a link of the editor `ed`.
    fn hover(&self, cx: &mut TestAppContext, ed: &Entity<en_editor::OrgEditor>, target: &str) {
        self.ws.update(cx, |w, cx| w.link_hover(ed, target.to_string(), point(px(10.), px(20.)), cx));
    }
    fn leave(&self, cx: &mut TestAppContext) {
        self.ws.update(cx, |w, cx| w.link_leave(cx));
    }
    fn wait(&self, cx: &mut TestAppContext, ms: u64) {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(ms));
        cx.run_until_parked();
    }
    /// The shown card's title, or its "Not found" text.
    fn title(&self, cx: &TestAppContext) -> Option<Result<String, String>> {
        self.ws.read_with(cx, |w, _| w.link_card().map(|c| c.body.as_ref().map(|p| p.title.clone()).map_err(Clone::clone)))
    }
    fn lines(&self, cx: &TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, _| w.link_card().and_then(|c| c.body.as_ref().ok()).map(|p| p.lines.clone()).unwrap_or_default())
    }
}

#[gpui_kit::test]
fn hover_shows_card_for_closed_target(cx: &mut TestAppContext) {
    let fx = build(cx, "{}");
    let ed = fx.ed(cx);
    ed.update(cx, |e, cx| {
        e.narrow_to_heading(0, cx);
        e.set_point(6, cx);
    });
    cx.run_until_parked();
    let state = |cx: &TestAppContext| {
        let e = ed.read_with(cx, |e, _| (e.point(), e.view().narrowed(), e.view().rows().to_vec()));
        let w = fx.ws.read_with(cx, |w, cx| (w.tab_paths(cx), w.can_go_back(), w.can_go_forward()));
        (e, w)
    };
    let before = state(cx);
    fx.hover(cx, &ed, "file:b.org::*T");
    fx.wait(cx, 399);
    assert_eq!(fx.title(cx), None, "not before the delay");
    fx.wait(cx, 1);
    assert_eq!(fx.title(cx), Some(Ok("T".into())));
    fx.ws.read_with(cx, |w, _| {
        let c = w.link_card().unwrap();
        let p = c.body.as_ref().unwrap();
        assert_eq!(p.todo.as_deref(), Some("TODO"));
        assert_eq!(p.tags, ["a", "b"]);
        assert_eq!(p.lines, ["first line", "second line"]);
        assert_eq!((c.editor, c.anchor), (ed.entity_id(), point(px(10.), px(20.))));
    });
    assert_eq!(state(cx), before, "hovering changes nothing");

    fx.hover(cx, &ed, "file:gone.org");
    fx.wait(cx, 400);
    let missing = fx.title(cx).expect("card").expect_err("not found");
    assert!(missing.starts_with("Not found: ") && missing.contains("gone.org"), "{missing}");
}

#[gpui_kit::test]
fn dirty_open_target_shows_buffer_text(cx: &mut TestAppContext) {
    let fx = build(cx, r#"{"default_fold":"showall"}"#);
    fx.open(cx, "b.org");
    let b = fx.ed(cx);
    b.update(cx, |e, cx| {
        e.set_point(B.find("first").unwrap(), cx);
        assert!(e.insert_at_point("unsaved ", cx));
        assert_eq!(e.text(cx), B.replace("first", "unsaved first"));
    });
    fx.open(cx, "x.org");
    let ed = fx.ed(cx);
    fx.hover(cx, &ed, "file:b.org::*T");
    fx.wait(cx, 400);
    assert_eq!(fx.lines(cx), ["unsaved first line", "second line"]);
    assert_eq!(std::fs::read_to_string(fx.root.path().join("b.org")).unwrap(), B, "still unsaved");
}

#[gpui_kit::test]
fn stale_answer_dropped(cx: &mut TestAppContext) {
    let fx = build(cx, r#"{"link_preview_delay_ms":0}"#);
    let ed = fx.ed(cx);
    fx.hover(cx, &ed, "file:b.org::*T");
    fx.hover(cx, &ed, "file:c.org::*U");
    cx.run_until_parked();
    assert_eq!(fx.title(cx), Some(Ok("U".into())));
}

#[gpui_kit::test]
fn leave_hides_card(cx: &mut TestAppContext) {
    let fx = build(cx, "{}");
    let ed = fx.ed(cx);
    fx.hover(cx, &ed, "file:b.org::*T");
    fx.wait(cx, 400);
    assert!(fx.title(cx).is_some());
    fx.leave(cx);
    assert_eq!(fx.title(cx), None);

    fx.hover(cx, &ed, "file:b.org::*T");
    fx.wait(cx, 200);
    fx.leave(cx);
    fx.wait(cx, 1000);
    assert_eq!(fx.title(cx), None, "left before the delay");
}

#[gpui_kit::test]
fn setting_off_shows_nothing(cx: &mut TestAppContext) {
    let fx = build(cx, r#"{"link_previews":false}"#);
    let ed = fx.ed(cx);
    fx.hover(cx, &ed, "file:b.org::*T");
    fx.wait(cx, 1000);
    assert_eq!(fx.title(cx), None);
}
