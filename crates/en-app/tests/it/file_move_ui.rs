use en_app::completing::{Accepted, Candidate, Payload, Request, Source};
use en_app::file_move::links_to;
use en_app::minibuffer::MbRow;
use en_app::sidebar_drag::{Mark, Pointer};
use en_app::sidebar_rows::RowKind;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, AppContext as _, Entity, TestAppContext};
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
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

const A: &str = "* Hello\n** Child\n";

fn build(cx: &mut TestAppContext, files: &[(&str, &str)]) -> Fx {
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
    let fx = Fx { win: win.into(), ws, root, _data: data };
    cx.run_until_parked();
    fx.ws.update(cx, |w, cx| w.expand_all(cx));
    cx.run_until_parked();
    fx
}

impl Fx {
    fn p(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }
    fn disk(&self, rel: &str) -> String {
        std::fs::read_to_string(self.p(rel)).unwrap()
    }
    fn echo(&self, cx: &TestAppContext) -> Option<String> {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()))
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
    /// The row index with this key.
    fn ix(&self, cx: &TestAppContext, key: &str) -> usize {
        self.ws.read_with(cx, |w, _| w.sidebar_rows().iter().position(|r| r.key == key).unwrap_or_else(|| panic!("no row {key}")))
    }
    fn folder_ix(&self, cx: &TestAppContext, dir: &str) -> usize {
        self.ws.read_with(cx, |w, _| {
            w.sidebar_rows().iter().position(|r| matches!(&r.kind, RowKind::Folder { rel, .. } if rel == Path::new(dir))).expect("folder row")
        })
    }
    fn mark(&self, cx: &TestAppContext) -> Mark {
        self.ws.read_with(cx, |w, _| w.sidebar_mark())
    }
    fn mb_texts(&self, cx: &TestAppContext) -> Vec<String> {
        let mb = self.ws.read_with(cx, |w, _| w.minibuffer().cloned()).expect("minibuffer");
        mb.read_with(cx, |m, _| m.drawn_rows()).into_iter().filter_map(|r| if let MbRow::Cand { text, .. } = r { Some(text) } else { None }).collect()
    }
    fn active(&self, cx: &TestAppContext) -> Option<PathBuf> {
        self.ws.read_with(cx, |w, cx| w.active_path(cx))
    }
}

#[gpui_kit::test]
fn drag_file_onto_folder(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")]);
    let key = "file:a.org".to_string();
    let sub = fx.folder_ix(cx, "sub");
    fx.ws.update(cx, |w, cx| w.sidebar_drag_start(&key, cx));
    fx.ws.update(cx, |w, cx| w.sidebar_hover(&key, Some(sub), Pointer::Row { index: sub, frac: 0.5 }, cx));
    assert_eq!(fx.mark(cx), Mark::Into { row: sub });
    fx.ws.update(cx, |w, cx| w.sidebar_drop(Some(sub), cx));
    cx.run_until_parked();
    assert_eq!(fx.disk("sub/a.org"), A);
    assert!(!fx.p("a.org").exists());
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved a.org to sub/"));
    assert_eq!(fx.mark(cx), Mark::None);
}

#[gpui_kit::test]
fn drag_file_below_rows_to_root(cx: &mut TestAppContext) {
    let fx = build(cx, &[("sub/b.org", "* B\n"), ("c.org", "* C\n")]);
    let key = "file:sub/b.org".to_string();
    fx.ws.update(cx, |w, cx| w.sidebar_drag_start(&key, cx));
    fx.ws.update(cx, |w, cx| w.sidebar_hover(&key, None, Pointer::Below, cx));
    assert!(matches!(fx.mark(cx), Mark::Line { depth: 0, .. }));
    fx.ws.update(cx, |w, cx| w.sidebar_drop(None, cx));
    cx.run_until_parked();
    assert_eq!(fx.disk("b.org"), "* B\n");
    assert!(!fx.p("sub/b.org").exists());
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved b.org to the top folder"));
    fx.ix(cx, "file:b.org"); // the file's row follows it to the top folder
}

#[gpui_kit::test]
fn embark_move_file(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", A), ("sub/b.org", "* B\n")]);
    let got: Rc<std::cell::RefCell<Vec<Accepted>>> = Rc::default();
    let g = got.clone();
    let cand = Candidate { text: "a.org".into(), annotation: None, payload: Payload::Path(fx.p("a.org")) };
    let req = Request::new("Find file: ", "test-embark", vec![Source { name: "", narrow: None, candidates: vec![cand] }], Rc::new(move |a, _, _, _| g.borrow_mut().push(a)));
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.completing_read(req, window, cx))).unwrap();
    cx.run_until_parked();
    fx.keys(cx, "ctrl-.");
    fx.keys(cx, "m");
    let cands = fx.mb_texts(cx);
    assert!(cands.iter().any(|c| c == "sub/"), "{cands:?}");
    cx.simulate_input(fx.win, "sub/");
    fx.park(cx);
    fx.keys(cx, "enter");
    assert_eq!(fx.disk("sub/a.org"), A);
    assert!(!fx.p("a.org").exists());
    assert!(got.borrow().is_empty(), "the original request was not accepted");
}

#[gpui_kit::test]
fn links_to_counts_and_lists(cx: &mut TestAppContext) {
    let b = "see [[file:a.org][x]] now\n";
    let c = "* H\n[[file:./a.org::*H]]\n";
    let fx = build(cx, &[("a.org", "* H\n"), ("b.org", b), ("c.org", c), ("sub/s.org", "* S\n")]);
    fx.ws.update(cx, |w, cx| w.move_file_to(&fx.p("a.org"), &fx.p("sub"), cx));
    cx.run_until_parked();
    assert_eq!(fx.echo(cx).as_deref(), Some("2 file: links still point to the old place of a.org (M-x list-links-to-moved-file)"));
    let ws = fx.ws.clone();
    cx.update_window(fx.win, |_, window, cx| ws.update(cx, |w, cx| w.run_command("app::links_to_moved", window, cx))).unwrap().unwrap();
    cx.run_until_parked();
    let mut cands = fx.mb_texts(cx);
    cands.sort();
    assert_eq!(cands, vec!["b.org:1  see [[file:a.org][x]] now".to_string(), "c.org:2  [[file:./a.org::*H]]".to_string()]);
    fx.keys(cx, "enter");
    cx.run_until_parked();
    assert_eq!(fx.active(cx), Some(fx.p("b.org")));
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    assert_eq!(ed.read_with(cx, |e, _| e.point()), b.find("[[").unwrap());
}

#[test]
fn links_to_pure() {
    let (root, home) = (Path::new("/r"), Path::new("/h"));
    let mut c = en_search::text::Corpus::new();
    c.set_file(Path::new("x.org"), "x", "[[file:notes/a.org]]\n[[file:~/../r/notes/a.org][home]]\n[[file:/r/notes/a.org]]\n".into());
    c.set_file(Path::new("notes/y.org"), "y", "[[file:./a.org]]\nno link\n[[file:../notes/a.org::*H]] and [[file:b.org]]\n".into());
    c.set_file(Path::new("z.org"), "z", "[[file:notes/other.org]] [[https://x/notes/a.org]] [[id:notes/a.org]] [[*a.org]]\n".into());
    let hits = links_to(&c, root, home, Path::new("/r/notes/a.org"));
    let got: Vec<(String, usize)> = hits.iter().map(|h| (h.rel.to_string_lossy().into_owned(), h.line)).collect();
    assert_eq!(
        got,
        vec![("notes/y.org".to_string(), 1), ("notes/y.org".to_string(), 3), ("x.org".to_string(), 1), ("x.org".to_string(), 2), ("x.org".to_string(), 3)]
    );
    assert_eq!(hits[0].offset, 0);
    assert_eq!(hits[0].text, "[[file:./a.org]]");
}

#[gpui_kit::test]
fn no_links_no_echo_suffix(cx: &mut TestAppContext) {
    let fx = build(cx, &[("a.org", "* H\n"), ("b.org", "[[file:other.org]]\n"), ("sub/s.org", "* S\n")]);
    fx.ws.update(cx, |w, cx| w.move_file_to(&fx.p("a.org"), &fx.p("sub"), cx));
    cx.run_until_parked();
    assert_eq!(fx.echo(cx).as_deref(), Some("Moved a.org to sub/"));
}
