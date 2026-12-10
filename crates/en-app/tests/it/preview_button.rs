//! #410: the top bar's Preview button and the reader's Export format menu.
use en_app::export_run::PathPicker;
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, App, AppContext as _, Context, Entity, Task, TestAppContext, VisualTestContext, Window};
use org_export::Format;
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    _root: tempfile::TempDir,
    out: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn open(cx: &mut TestAppContext, with_tab: bool) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), "* One\naardvark\n").unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args { root: Some(root.path().to_path_buf()), data_dir: Some(data.path().to_path_buf()), ..Default::default() };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    let fx = Fx { win, ws, _root: root, out, _data: data };
    if with_tab {
        fx.on_ws(cx, |w, window, cx| w.open_file(Path::new("a.org"), window, cx));
    }
    fx
}

impl Fx {
    fn on_ws<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R) -> R {
        let ws = self.ws.clone();
        let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| f(w, window, cx))).unwrap();
        cx.run_until_parked();
        r
    }
    fn titles(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.tab_titles(cx))
    }
    fn click(&self, cx: &mut TestAppContext, selector: &'static str) {
        let mut vcx = VisualTestContext::from_window(self.win, cx);
        let at = vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is drawn")).center();
        vcx.simulate_click(at, Default::default());
        vcx.run_until_parked();
    }
}

struct Fixed(PathBuf);

impl PathPicker for Fixed {
    fn pick(&self, _: &Path, _: &str, _: &mut App) -> Task<Result<Option<PathBuf>, String>> {
        Task::ready(Ok(Some(self.0.clone())))
    }
}

#[gpui_kit::test]
fn button_opens_then_closes_the_reader(cx: &mut TestAppContext) {
    let fx = open(cx, true);
    assert_eq!(fx.titles(cx), ["a.org"]);
    fx.click(cx, "preview-button");
    assert_eq!(fx.titles(cx), ["a.org", "Reader: a"]);
    fx.click(cx, "preview-button");
    assert_eq!(fx.titles(cx), ["a.org"]);
}

#[gpui_kit::test]
fn button_does_nothing_without_a_file_tab(cx: &mut TestAppContext) {
    let fx = open(cx, false);
    fx.click(cx, "preview-button");
    assert!(fx.ws.read_with(cx, |w, cx| w.reader(cx)).is_none());
    assert!(fx.titles(cx).iter().all(|t| !t.starts_with("Reader")), "{:?}", fx.titles(cx));
}

#[gpui_kit::test]
fn zen_hides_the_button(cx: &mut TestAppContext) {
    let fx = open(cx, true);
    fx.on_ws(cx, |w, window, cx| w.run_command("app::toggle_zen", window, cx)).unwrap();
    assert!(VisualTestContext::from_window(fx.win, cx).debug_bounds("preview-button").is_none());
}

#[gpui_kit::test]
fn format_menu_exports_word_and_remembers_it(cx: &mut TestAppContext) {
    let fx = open(cx, true);
    let target = fx.out.path().join("out.docx");
    fx.ws.update(cx, |w, _| w.set_export_picker(Rc::new(Fixed(target.clone()))));
    fx.click(cx, "preview-button");
    let reader = fx.ws.read_with(cx, |w, cx| w.reader(cx)).expect("reader");
    assert_eq!(reader.read_with(cx, |r, _| r.format()), Format::Pdf);
    fx.click(cx, "export-preview-format-menu");
    fx.click(cx, "export-preview-format-docx");
    assert_eq!(reader.read_with(cx, |r, _| r.format()), Format::Docx);
    let bytes = std::fs::read(&target).expect("written");
    assert!(bytes.starts_with(b"PK"), "a .docx is a zip");
}
