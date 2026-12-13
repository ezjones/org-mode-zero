//! Plan 11, Task 10h: sample documents and "New from Template".
use en_app::export_run::PathPicker;
use en_app::minibuffer::MbRow;
use en_app::workspace::{Args, Workspace};
use en_editor::OrgEditor;
use gpui_kit::{AnyWindowHandle, App, AppContext as _, Context, Entity, Task, TestAppContext, VisualTestContext, Window};
use org_export::builtin;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// Answers every dialog with the same path.
struct Fixed(PathBuf);

impl PathPicker for Fixed {
    fn pick(&self, _: &Path, _: &str, _: &mut App) -> Task<Result<Option<PathBuf>, String>> {
        Task::ready(Ok(Some(self.0.clone())))
    }
}

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    out: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn open(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    Fx { win, ws, root, out, _data: data }
}

impl Fx {
    fn on_ws<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R) -> R {
        let ws = self.ws.clone();
        let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| f(w, window, cx))).unwrap();
        cx.run_until_parked();
        r
    }
    fn run(&self, cx: &mut TestAppContext, command: &str) {
        self.on_ws(cx, |w, window, cx| w.run_command(command, window, cx)).unwrap();
    }
    /// Runs `command` and picks the template labelled `label` in its minibuffer.
    fn choose(&self, cx: &mut TestAppContext, command: &str, label: &str) {
        self.run(cx, command);
        assert!(self.ws.read_with(cx, |w, _| w.minibuffer().is_some()), "no template question: {}", self.echo(cx));
        cx.simulate_input(self.win, label);
        cx.run_until_parked();
        cx.simulate_keystrokes(self.win, "enter");
        cx.run_until_parked();
    }
    fn new_at(&self, cx: &mut TestAppContext, label: &str, path: PathBuf) {
        self.ws.update(cx, |w, _| w.set_export_picker(Rc::new(Fixed(path))));
        self.choose(cx, "app::new_from_template", label);
    }
    fn echo(&self, cx: &mut TestAppContext) -> String {
        self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()).unwrap_or_default())
    }
    /// The editor tab titled `title`.
    fn tab(&self, cx: &mut TestAppContext, title: &str) -> Entity<OrgEditor> {
        self.ws
            .read_with(cx, |w, cx| {
                w.panels_for_test(cx).iter().find(|p| p.read(cx).label(cx) == title).and_then(|p| p.read(cx).editor().cloned())
            })
            .unwrap_or_else(|| panic!("no tab {title}"))
    }
    /// The active tab's reader: its template, page count and missing images.
    fn reader(&self, cx: &mut TestAppContext) -> (String, usize, Vec<String>) {
        self.ws.read_with(cx, |w, cx| {
            let r = w.reader(cx).expect("a reader");
            let r = r.read(cx);
            (r.template_id().unwrap_or_default().to_string(), r.page_count(), r.missing_images().to_vec())
        })
    }
}

fn sample(id: &str) -> String {
    builtin(id).unwrap().sample.unwrap()
}

/// Every entry under `dir`, relative, in order.
fn listing(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                todo.push(path.clone());
            }
            out.push(path.strip_prefix(dir).unwrap().to_path_buf());
        }
    }
    out.sort();
    out
}

#[gpui_kit::test]
fn new_from_template_creates_once(cx: &mut TestAppContext) {
    let fx = open(cx);
    let book = fx.root.path().join("book.org");

    // The name gets `.org`.
    fx.new_at(cx, "Novel", fx.root.path().join("book"));
    assert_eq!(std::fs::read(&book).unwrap(), sample("novel").as_bytes());
    assert_eq!(listing(fx.root.path()), [PathBuf::from("book.org")]);
    assert_eq!(fx.echo(cx), "Created book.org");
    assert_eq!(fx.tab(cx, "book.org").read_with(cx, |e, cx| e.text(cx).to_string()), sample("novel"));
    let (template, pages, _) = fx.reader(cx);
    assert_eq!(template, "novel");
    assert!(pages > 0);

    // Never over an existing file.
    std::fs::write(&book, "mine\n").unwrap(); // gate: allowed
    fx.new_at(cx, "Novel", book.clone());
    assert_eq!(fx.echo(cx), "book.org exists; nothing was written");
    assert_eq!(std::fs::read(&book).unwrap(), b"mine\n");

    // Outside the root, and names the index ignores.
    fx.new_at(cx, "Novel", fx.out.path().join("away.org"));
    assert_eq!(fx.echo(cx), "New files go inside your Org folder");
    assert!(listing(fx.out.path()).is_empty());
    for name in [".hidden.org", "#x#", "x~", "x.emacsnext-tmp"] {
        fx.new_at(cx, "Novel", fx.root.path().join(name));
        assert!(fx.echo(cx).ends_with("nothing was written"), "{name}: {}", fx.echo(cx));
    }
    assert_eq!(listing(fx.root.path()), [PathBuf::from("book.org")]);

    // A sample with images: only the Org file, and the echo says so.
    fx.new_at(cx, "Article", fx.root.path().join("paper.org"));
    assert_eq!(fx.echo(cx), "Created paper.org (sample images are not copied)");
    assert_eq!(listing(fx.root.path()), [PathBuf::from("book.org"), PathBuf::from("paper.org")]);
    let (template, _, missing) = fx.reader(cx);
    assert_eq!(template, "article");
    assert_eq!(missing, ["images/tide-mill.png: not found"]);
}

#[gpui_kit::test]
fn sample_tab_is_read_only(cx: &mut TestAppContext) {
    let fx = open(cx);

    fx.choose(cx, "app::sample_documents", "Article");

    let (template, pages, missing) = fx.reader(cx);
    assert_eq!(template, "article");
    assert!(pages > 0);
    assert!(missing.is_empty(), "{missing:?}");

    let ed = fx.tab(cx, "Sample: Article");
    cx.update_window(fx.win, |_, window, cx| {
        let h = ed.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.simulate_input(fx.win, "typed");
    cx.run_until_parked();
    ed.read_with(cx, |e, cx| {
        assert_eq!(e.text(cx), sample("article"));
        assert!(e.read_only(cx) && !e.is_dirty(cx) && e.path(cx).is_none());
    });
    for command in ["app::save", "app::save_anyway"] {
        fx.run(cx, command);
        assert_eq!(fx.echo(cx), "A sample is read-only: use File \u{203a} New from Template to make your own");
    }
    fx.run(cx, "app::export_pin_template");
    assert_eq!(fx.echo(cx), "No file to pin a template in");
    cx.executor().advance_clock(std::time::Duration::from_secs(10));
    cx.run_until_parked();
    assert!(listing(fx.root.path()).is_empty());
}

fn click(vcx: &mut VisualTestContext, sel: &str) {
    let sel: &'static str = Box::leak(sel.to_string().into_boxed_str());
    let b = vcx.debug_bounds(sel).unwrap_or_else(|| panic!("{sel} drawn"));
    vcx.simulate_click(b.center(), Default::default());
    vcx.run_until_parked();
}

fn cand_index(fx: &Fx, vcx: &VisualTestContext, label: &str) -> usize {
    let mb = fx.ws.read_with(vcx, |w, _| w.minibuffer().cloned()).expect("minibuffer open");
    mb.read_with(vcx, |m, _| {
        m.drawn_rows()
            .into_iter()
            .filter_map(|r| match r {
                MbRow::Cand { text, .. } => Some(text),
                MbRow::Header(_) => None,
            })
            .position(|t| t == label)
            .unwrap_or_else(|| panic!("no candidate {label}"))
    })
}

#[gpui_kit::test]
fn new_from_template_click_with_mouse(cx: &mut TestAppContext) {
    let fx = open(cx);
    let book = fx.root.path().join("clicked.org");
    fx.ws.update(cx, |w, _| w.set_export_picker(Rc::new(Fixed(book.clone()))));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();

    click(&mut vcx, "menu-File");
    click(&mut vcx, "menu-item-New from Template\u{2026}");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 1, "template picker opened");

    let idx = cand_index(&fx, &vcx, "Novel");
    click(&mut vcx, &format!("mb-content-{idx}"));

    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 0, "picker closed after click");
    assert_eq!(std::fs::read(&book).unwrap(), sample("novel").as_bytes());
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.echo().map(|s| s.to_string()).unwrap_or_default()), "Created clicked.org");
}

#[gpui_kit::test]
fn new_from_template_reopen_from_menu_does_not_stack(cx: &mut TestAppContext) {
    let fx = open(cx);
    let book = fx.root.path().join("reopened.org");
    fx.ws.update(cx, |w, _| w.set_export_picker(Rc::new(Fixed(book.clone()))));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();

    click(&mut vcx, "menu-File");
    click(&mut vcx, "menu-item-New from Template\u{2026}");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 1);

    // Invoking File > New from Template a second time replaces the open picker instead of stacking one over it.
    click(&mut vcx, "menu-File");
    click(&mut vcx, "menu-item-New from Template\u{2026}");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 1, "no duplicate stacked picker");

    let idx = cand_index(&fx, &vcx, "Novel");
    click(&mut vcx, &format!("mb-content-{idx}"));
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 0, "no old picker left behind");
    assert_eq!(std::fs::read(&book).unwrap(), sample("novel").as_bytes());
}

#[gpui_kit::test]
fn menu_dismiss_restores_focus_to_open_minibuffer(cx: &mut TestAppContext) {
    let fx = open(cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.run_until_parked();

    click(&mut vcx, "menu-File");
    click(&mut vcx, "menu-item-New from Template\u{2026}");
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 1);

    // Opening and cancelling a menu must not strand the minibuffer unfocused.
    click(&mut vcx, "menu-File");
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.opened_menu()), None);
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 1);

    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert_eq!(fx.ws.read_with(&vcx, |w, _| w.minibuffer_depth()), 0, "Escape still dismisses the minibuffer");
}
