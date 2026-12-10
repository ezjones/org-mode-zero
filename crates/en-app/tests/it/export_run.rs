//! Plan 11, Task 9: the export flow and the images it loads.
use en_app::export_assets::collect_assets;
use org_core::{Defaults, Document};
use org_export::ir::{org_to_ir, Export, Kind, Node, Scope};
use std::path::Path;

fn put(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap(); // gate: allowed
    std::fs::write(path, bytes).unwrap(); // gate: allowed
}

fn ir(text: &str, scope: Scope) -> Export {
    org_to_ir(&Document::parse(text.to_string(), &Defaults::default()), scope, "a")
}

/// A 1x1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00,
    0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63,
    0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60,
    0x82,
];

#[test]
fn assets_load_only_images_under_the_caps() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    put(&dir.join("pic.png"), PNG); // gate: allowed
    put(&dir.join("fake.png"), b"SECRETIMAGE"); // gate: allowed
    put(&dir.join("secret.txt"), b"SECRETIMAGE"); // gate: allowed
    // A sparse file with a PNG's first bytes: only its size is wrong.
    put(&dir.join("big.png"), PNG); // gate: allowed
    let big = std::fs::File::options().write(true).open(dir.join("big.png")).unwrap(); // gate: allowed
    big.set_len(21 << 20).unwrap(); // gate: allowed

    let mut e = ir("[[file:pic.png]]\n\n[[file:fake.png]]\n\n[[file:big.png]]\n\n[[file:missing.png]]\n", Scope::File);
    // Org never makes an image of a `.txt` link, so the node is added by hand: the loader checks for itself.
    // Another host's share is added by hand too.
    for src in ["secret.txt", "//server/share/x.png"] {
        e.root.children.push(Node {
            kind: Kind::Image(src.to_string()),
            text: String::new(),
            children: Vec::new(),
            anchor: None,
            lang: None,
            src: 0..0,
            tags: Vec::new(),
            props: Vec::new(),
        });
    }

    let (assets, not_loaded) = collect_assets(&e, &dir.join("a.org"));
    assert_eq!(assets.images.keys().collect::<Vec<_>>(), ["pic.png"]);
    assert_eq!(assets.images["pic.png"], PNG);
    assert_eq!(not_loaded, ["fake.png: not an image", "big.png: too large", "missing.png: not found", "secret.txt: not an image", "//server/share/x.png: network paths are not loaded"]);
}

mod flow {
    use super::{ir, put};
    use en_app::app_data::AppData;
    use en_app::export_job::{choose_template, remembered_dir};
    use en_app::export_run::{self, ExportRun, PathPicker};
    use en_app::workspace::{Args, Workspace};
    use en_editor::OrgEditor;
    use gpui_kit::{AnyWindowHandle, App, AppContext as _, Context, Entity, Task, TestAppContext, Window};
    use org_export::ir::Scope;
    use org_export::{build, builtins, Assets, Format};
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    const SOURCE: &str = "#+TITLE: Book\n* One\nfirst\n** Two\nsecond\n*** Deep\ndeeper\n* Three\nthird\n";

    /// Answers every dialog with the same path and records what it was asked.
    struct Fixed {
        path: PathBuf,
        asked: RefCell<Vec<(PathBuf, String)>>,
    }

    impl PathPicker for Fixed {
        fn pick(&self, start_dir: &Path, suggested_name: &str, _: &mut App) -> Task<Result<Option<PathBuf>, String>> {
            self.asked.borrow_mut().push((start_dir.to_path_buf(), suggested_name.to_string()));
            Task::ready(Ok(Some(self.path.clone())))
        }
    }

    struct Fx {
        win: AnyWindowHandle,
        ws: Entity<Workspace>,
        root: tempfile::TempDir,
        out: tempfile::TempDir,
        data: tempfile::TempDir,
    }

    fn open(cx: &mut TestAppContext) -> Fx {
        let root = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        put(&root.path().join("a.org"), SOURCE.as_bytes()); // gate: allowed
        cx.update(|cx| {
            en_app::init(cx);
            en_app::bind_keys(cx);
        });
        let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
        let (win, ws) = cx
            .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
            .expect("open window");
        cx.run_until_parked();
        let fx = Fx { win, ws, root, out, data };
        fx.open_tab(cx, "a.org");
        fx
    }

    impl Fx {
        fn on_ws<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R) -> R {
            let ws = self.ws.clone();
            let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| f(w, window, cx))).unwrap();
            cx.run_until_parked();
            r
        }
        fn open_tab(&self, cx: &mut TestAppContext, name: &str) {
            self.on_ws(cx, |w, window, cx| w.open_file(Path::new(name), window, cx));
            let ed = self.editor(cx);
            cx.update_window(self.win, |_, window, cx| {
                let h = ed.read(cx).focus_handle().clone();
                h.focus(window, cx);
            })
            .unwrap();
            cx.run_until_parked();
        }
        fn editor(&self, cx: &mut TestAppContext) -> Entity<OrgEditor> {
            self.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor")
        }
        fn picker(&self, cx: &mut TestAppContext, path: PathBuf) -> Rc<Fixed> {
            let picker = Rc::new(Fixed { path, asked: RefCell::default() });
            let p = picker.clone();
            self.ws.update(cx, |w, _| w.set_export_picker(p));
            picker
        }
        fn run(&self, cx: &mut TestAppContext, command: &str) {
            self.on_ws(cx, |w, window, cx| w.run_command(command, window, cx)).unwrap();
        }
        fn state(&self, cx: &mut TestAppContext) -> ExportRun {
            self.ws.read_with(cx, |w, _| w.export_run().clone())
        }
        fn echo(&self, cx: &mut TestAppContext) -> String {
            self.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()).unwrap_or_default())
        }
        fn source(&self) -> PathBuf {
            self.root.path().join("a.org")
        }
    }

    /// What the flow must write: the template is the default choice, with no images.
    fn expected(text: &str, scope: Scope, format: Format) -> Vec<u8> {
        let e = ir(text, scope);
        let all = builtins();
        build(&e, format, choose_template(&e, None, &all), &Assets::default()).unwrap()
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[gpui_kit::test]
    fn exports_narrowed_subtree_to_markdown(cx: &mut TestAppContext) {
        let fx = open(cx);
        let target = fx.out.path().join("out.md");
        let picker = fx.picker(cx, target.clone());
        let mtime = std::fs::metadata(fx.source()).unwrap().modified().unwrap();
        fx.editor(cx).update(cx, |e, cx| e.narrow_to_heading(1, cx));
        cx.run_until_parked();

        fx.run(cx, "app::export_markdown");

        let want = expected(SOURCE, Scope::Subtree(1), Format::Markdown);
        let text = String::from_utf8_lossy(&want);
        assert!(text.contains("second") && text.contains("deeper") && !text.contains("first") && !text.contains("third"), "{text}");
        assert_eq!(std::fs::read(&target).unwrap(), want);
        assert_eq!(std::fs::read(fx.source()).unwrap(), SOURCE.as_bytes());
        assert_eq!(std::fs::metadata(fx.source()).unwrap().modified().unwrap(), mtime);
        assert_eq!(fx.state(cx), ExportRun::Done(Ok(target.clone())));
        let echo = fx.echo(cx);
        assert!(echo.starts_with("Exported out.md (Markdown, "), "{echo}");
        assert!(echo.ends_with(&format!(") to {}", fx.out.path().display())), "{echo}");
        // Asked once, in the source's folder; the folder picked is remembered.
        let asked = picker.asked.borrow().clone();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, fx.root.path());
        assert!(asked[0].1.ends_with(".md"), "{}", asked[0].1);
        let data = AppData::new(fx.data.path().to_path_buf(), &[]).unwrap();
        assert_eq!(remembered_dir(&data, &fx.source()).as_deref(), Some(fx.out.path()));
    }

    #[gpui_kit::test]
    fn existing_target_asks_then_replaces(cx: &mut TestAppContext) {
        let fx = open(cx);
        let target = fx.out.path().join("out.html");
        put(&target, b"old"); // gate: allowed
        fx.picker(cx, target.clone());

        fx.run(cx, "app::export_html");
        assert!(matches!(fx.state(cx), ExportRun::Confirm { ref path, .. } if *path == target), "{:?}", fx.state(cx));
        let bar = fx.ws.read_with(cx, |w, _| w.export_bar().unwrap_or_default());
        assert!(bar.contains("out.html") && bar.ends_with("exists. Replace it?"), "{bar}");
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        // One run at a time.
        fx.run(cx, "app::export_html");
        assert_eq!(fx.echo(cx), "An export is running");

        fx.on_ws(cx, export_run::cancel);
        assert_eq!(fx.state(cx), ExportRun::Idle);
        assert_eq!(fx.ws.read_with(cx, |w, _| w.export_bar()), None);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");

        fx.run(cx, "app::export_html");
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        fx.on_ws(cx, export_run::replace);
        assert_eq!(fx.state(cx), ExportRun::Done(Ok(target.clone())));
        assert_eq!(std::fs::read(&target).unwrap(), expected(SOURCE, Scope::File, Format::Html));
        assert_eq!(names(fx.out.path()), ["out.html"]);
    }

    #[gpui_kit::test]
    fn refusals_echo_and_write_nothing(cx: &mut TestAppContext) {
        let fx = open(cx);
        let picker = fx.picker(cx, fx.source());

        fx.run(cx, "app::export_markdown");
        assert_eq!(fx.echo(cx), "Export never writes an Org file");
        assert_eq!(fx.state(cx), ExportRun::Done(Err("Export never writes an Org file".to_string())));
        assert_eq!(std::fs::read(fx.source()).unwrap(), SOURCE.as_bytes());

        let lossy: &[u8] = b"* A\n\xff\n";
        put(&fx.root.path().join("bad.org"), lossy); // gate: allowed
        fx.open_tab(cx, "bad.org");
        let asked = picker.asked.borrow().len();
        fx.run(cx, "app::export_markdown");
        assert_eq!(fx.echo(cx), "Not UTF-8: export is off for this file");
        assert_eq!(picker.asked.borrow().len(), asked, "no dialog for a lossy tab");
        assert_eq!(std::fs::read(fx.root.path().join("bad.org")).unwrap(), lossy);
        assert_eq!(names(fx.root.path()), ["a.org", "bad.org"]);
        assert!(names(fx.out.path()).is_empty());
    }

    #[gpui_kit::test]
    fn unsaved_edits_are_exported_and_buffer_stays_dirty(cx: &mut TestAppContext) {
        let fx = open(cx);
        let target = fx.out.path().join("out.html");
        fx.picker(cx, target.clone());
        let at = SOURCE.find("first").unwrap();
        fx.editor(cx).update(cx, |e, cx| e.set_point(at, cx));
        cx.simulate_input(fx.win, "NEWWORD ");
        cx.run_until_parked();

        fx.run(cx, "app::export_html");

        let out = std::fs::read_to_string(&target).unwrap();
        assert!(out.contains("NEWWORD"), "{out}");
        assert!(fx.editor(cx).read_with(cx, |e, cx| e.is_dirty(cx)));
        assert_eq!(std::fs::read(fx.source()).unwrap(), SOURCE.as_bytes());
    }
}
