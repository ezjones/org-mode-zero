//! Plan 11, Task 10b: the reader tab and its compile pipeline.
use en_app::export_preview::ExportPreview;
use en_app::export_preview_model::{Zoom, CACHE_PAGES, PREVIEW_DEBOUNCE_MS};
use en_app::export_run::{ExportRun, PathPicker};
use en_app::workspace::{Args, Workspace};
use en_editor::{EditKind, OrgEditor};
use gpui_kit::{
    point, px, AnyWindowHandle, App, AppContext as _, Context, Entity, Modifiers, MouseButton, MouseDownEvent, ScrollDelta, ScrollEvent, Task, TestAppContext,
    VisualTestContext, Window,
};
use org_core::Splice;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    out: tempfile::TempDir,
    data: tempfile::TempDir,
}

fn open(cx: &mut TestAppContext, source: &str) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), source).unwrap(); // gate: allowed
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
    fx.open_tab(cx);
    fx
}

impl Fx {
    fn on_ws<R>(&self, cx: &mut TestAppContext, f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R) -> R {
        let ws = self.ws.clone();
        let r = cx.update_window(self.win, |_, window, cx| ws.update(cx, |w, cx| f(w, window, cx))).unwrap();
        cx.run_until_parked();
        r
    }
    /// Shows `a.org`'s editor tab and focuses it.
    fn open_tab(&self, cx: &mut TestAppContext) {
        self.on_ws(cx, |w, window, cx| w.open_file(Path::new("a.org"), window, cx));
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
    fn editor_text(&self, cx: &mut TestAppContext) -> String {
        self.editor(cx).read_with(cx, |e, cx| e.text(cx).to_string())
    }
    fn run(&self, cx: &mut TestAppContext, command: &str) {
        self.on_ws(cx, |w, window, cx| w.run_command(command, window, cx)).unwrap();
    }
    fn reader(&self, cx: &mut TestAppContext) -> Entity<ExportPreview> {
        self.ws.read_with(cx, |w, cx| w.reader(cx)).expect("the reader is the active tab")
    }
    fn titles(&self, cx: &mut TestAppContext) -> Vec<String> {
        self.ws.read_with(cx, |w, cx| w.tab_titles(cx))
    }
    fn type_at(&self, cx: &mut TestAppContext, at: usize, text: &str) {
        self.editor(cx).update(cx, |e, cx| e.set_point(at, cx));
        cx.simulate_input(self.win, text);
        cx.run_until_parked();
    }
}

fn wait(cx: &mut TestAppContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    cx.run_until_parked();
}

fn text_of(r: &Entity<ExportPreview>, cx: &mut TestAppContext) -> String {
    r.read_with(cx, |r, _| r.page_texts().join("\n"))
}

#[gpui_kit::test]
fn opens_with_chosen_template_and_page_text(cx: &mut TestAppContext) {
    let fx = open(cx, "#+EXPORT_TEMPLATE: article\n* One\naardvark paragraph\n");
    fx.run(cx, "app::export_preview");

    let reader = fx.reader(cx);
    assert_eq!(fx.titles(cx), ["a.org", "Reader: a"]);
    assert_eq!(reader.read_with(cx, |r, _| r.template_id().map(str::to_string)).as_deref(), Some("article"));
    assert!(reader.read_with(cx, |r, _| r.page_count()) >= 1);
    assert!(!reader.read_with(cx, |r, _| r.is_updating()));
    let text = text_of(&reader, cx);
    assert!(text.contains("aardvark"), "{text}");

    // A second open of the same file and scope focuses the reader there is.
    fx.open_tab(cx);
    fx.run(cx, "app::export_preview");
    assert_eq!(fx.reader(cx), reader);
    assert_eq!(fx.titles(cx), ["a.org", "Reader: a"]);
}

#[gpui_kit::test]
fn edit_recompiles_once_after_debounce(cx: &mut TestAppContext) {
    // No heading: nothing is folded over the caret.
    let source = "first\n";
    let fx = open(cx, source);
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    fx.open_tab(cx);
    let state = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| (r.generation().0, r.compiles_started(), r.is_updating()));
    let (gen0, started0, _) = state(cx);
    let end = source.len() - 1;

    reader.update(cx, |r, _| r.hold_compile());
    for (i, c) in ["q", "u", "x"].into_iter().enumerate() {
        fx.type_at(cx, end + i, c);
        wait(cx, 50);
    }
    assert_eq!(state(cx), (gen0, started0, false), "nothing starts while the typing goes on");
    wait(cx, PREVIEW_DEBOUNCE_MS);
    assert_eq!(state(cx), (gen0 + 1, started0 + 1, true));
    assert!(!text_of(&reader, cx).contains("firstqux"), "not landed yet");

    // Three more debounces while that compile is held: no second compile.
    for (i, c) in ["z", "e", "d"].into_iter().enumerate() {
        fx.type_at(cx, end + 3 + i, c);
        wait(cx, PREVIEW_DEBOUNCE_MS);
        assert_eq!((state(cx).1, state(cx).2), (started0 + 1, true));
    }
    reader.update(cx, |r, cx| r.release_compile(cx));
    cx.run_until_parked();
    assert_eq!((state(cx).1, state(cx).2), (started0 + 2, false), "exactly one more, on the newest text");
    let text = text_of(&reader, cx);
    assert!(text.contains("firstquxzed"), "{text}");
    wait(cx, PREVIEW_DEBOUNCE_MS);
    assert_eq!(state(cx).1, started0 + 2);
}

/// Answers every dialog with the same path.
struct Fixed(PathBuf);

impl PathPicker for Fixed {
    fn pick(&self, _: &Path, _: &str, _: &mut App) -> Task<Result<Option<PathBuf>, String>> {
        Task::ready(Ok(Some(self.0.clone())))
    }
}

#[gpui_kit::test]
fn narrowed_tab_previews_and_exports_subtree(cx: &mut TestAppContext) {
    let fx = open(cx, "#+TITLE: Book\n* One\naardvark\n** Two\nbadger\n* Three\ncamel\n");
    let target = fx.out.path().join("out.pdf");
    let picker = Rc::new(Fixed(target.clone()));
    fx.ws.update(cx, |w, _| w.set_export_picker(picker));
    let narrowed = fx.editor(cx);
    narrowed.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    assert_eq!(fx.titles(cx), ["a.org", "Reader: a \u{203a} Two"]);
    let text = text_of(&reader, cx);
    assert!(text.contains("badger") && !text.contains("aardvark") && !text.contains("camel"), "{text}");

    cx.simulate_keystrokes(fx.win, "enter");
    cx.run_until_parked();
    let shown = reader.read_with(cx, |r, _| r.document()).expect("a landed document");
    assert_eq!(std::fs::read(&target).expect("enter exports"), shown.to_pdf().unwrap());

    // A heading inserted above `** Two`, through a second view: the narrowed one cannot reach there.
    fx.open_tab(cx);
    fx.run(cx, "pane::split_below");
    fx.run(cx, "pane::other");
    let other = fx.editor(cx);
    assert_ne!(other, narrowed);
    other.update(cx, |e, cx| e.widen_view(cx));
    cx.update_window(fx.win, |_, window, cx| {
        let h = other.read(cx).focus_handle().clone();
        h.focus(window, cx);
    })
    .unwrap();
    cx.run_until_parked();
    // Above the narrowed range (not at its first byte, where an insert lands inside it).
    let at = other.read_with(cx, |e, cx| e.text(cx).find("aardvark").unwrap());
    let before = reader.read_with(cx, |r, _| r.compiles_started());
    let insert = Splice { from: at, to: at, insert: "** Intruder\ndingo\n".into() };
    assert!(other.update(cx, |e, cx| e.apply(vec![insert], at, EditKind::Op, cx)));
    cx.run_until_parked();
    wait(cx, PREVIEW_DEBOUNCE_MS);
    assert_eq!(reader.read_with(cx, |r, _| r.compiles_started()), before + 1);
    let text = text_of(&reader, cx);
    assert!(text.contains("badger") && !text.contains("dingo") && !text.contains("Intruder"), "{text}");
}

#[gpui_kit::test]
fn reader_follows_edits_in_either_pane(cx: &mut TestAppContext) {
    // No heading: nothing is folded over the caret.
    let fx = open(cx, "start\n");
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    fx.open_tab(cx);
    fx.run(cx, "pane::split_below");
    let first = fx.editor(cx);
    // The split leaves keys on the pane, not the view, until the view is focused.
    let focus = |ed: &Entity<OrgEditor>, cx: &mut TestAppContext| {
        cx.update_window(fx.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };

    focus(&first, cx);
    fx.type_at(cx, 0, "aardvark ");
    wait(cx, PREVIEW_DEBOUNCE_MS);
    let text = text_of(&reader, cx);
    assert!(text.contains("aardvark"), "{text}");

    fx.run(cx, "pane::other");
    let other = fx.editor(cx);
    assert_ne!(other, first);
    focus(&other, cx);
    fx.type_at(cx, 0, "badger ");
    wait(cx, PREVIEW_DEBOUNCE_MS);
    let text = text_of(&reader, cx);
    assert!(text.contains("aardvark") && text.contains("badger"), "{text}");
}

fn keys(fx: &Fx, cx: &mut TestAppContext, keys: &str) {
    cx.simulate_keystrokes(fx.win, keys);
    cx.run_until_parked();
}

fn drawn(fx: &Fx, cx: &mut TestAppContext, selector: &'static str) -> bool {
    VisualTestContext::from_window(fx.win, cx).debug_bounds(selector).is_some()
}

#[gpui_kit::test]
fn reader_asks_before_replacing_then_cycles_format_and_closes(cx: &mut TestAppContext) {
    let fx = open(cx, "* One\naardvark\n");
    let target = fx.out.path().join("out.pdf");
    std::fs::write(&target, b"old").unwrap(); // gate: allowed
    let picker = Rc::new(Fixed(target.clone()));
    fx.ws.update(cx, |w, _| w.set_export_picker(picker));
    fx.run(cx, "app::export_preview");
    let state = |cx: &mut TestAppContext| fx.ws.read_with(cx, |w, _| w.export_run().clone());

    keys(&fx, cx, "enter");
    assert!(matches!(state(cx), ExportRun::Confirm { .. }), "{:?}", state(cx));
    assert!(drawn(&fx, cx, "export-bar"), "the question shows with the reader focused");
    keys(&fx, cx, "ctrl-g");
    assert_eq!(state(cx), ExportRun::Idle);
    assert_eq!(std::fs::read(&target).unwrap(), b"old");

    keys(&fx, cx, "enter");
    fx.on_ws(cx, en_app::export_run::replace);
    assert_eq!(state(cx), ExportRun::Done(Ok(target.clone())));
    assert!(std::fs::read(&target).unwrap().starts_with(b"%PDF"));

    // `f`: the template's next format is what `enter` writes now.
    let other = fx.out.path().join("next");
    let picker = Rc::new(Fixed(other.clone()));
    fx.ws.update(cx, |w, _| w.set_export_picker(picker));
    keys(&fx, cx, "f");
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let button = vcx.debug_bounds("export-preview-export").expect("the Export button is drawn");
    vcx.simulate_click(button.center(), Default::default());
    vcx.run_until_parked();
    assert!(!std::fs::read(&other).expect("written").starts_with(b"%PDF"));

    keys(&fx, cx, "q");
    assert_eq!(fx.titles(cx), ["a.org"]);
}

#[gpui_kit::test]
fn changed_narrowing_disables_export(cx: &mut TestAppContext) {
    let fx = open(cx, "* One\naardvark\n** Two\nbadger\n");
    let target = fx.out.path().join("out.pdf");
    let picker = Rc::new(Fixed(target.clone()));
    fx.ws.update(cx, |w, _| w.set_export_picker(picker));
    let view = fx.editor(cx);
    view.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    fx.run(cx, "app::export_preview");
    assert!(!drawn(&fx, cx, "export-preview-notice"));

    // Widening is no edit: the reader hears of it all the same.
    view.update(cx, |e, cx| e.widen_view(cx));
    cx.run_until_parked();
    assert!(drawn(&fx, cx, "export-preview-notice"));
    keys(&fx, cx, "enter");
    let echo = fx.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()));
    assert_eq!(echo.as_deref(), Some("Narrowing changed: reopen the reader"));
    assert!(!target.exists());

    view.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    assert!(!drawn(&fx, cx, "export-preview-notice"));
    view.update(cx, |e, cx| e.widen_view(cx));
    cx.run_until_parked();
    view.update(cx, |e, cx| e.narrow_to_heading(0, cx));
    cx.run_until_parked();
    wait(cx, PREVIEW_DEBOUNCE_MS);
    assert_eq!(fx.titles(cx), ["a.org", "Reader: a \u{203a} One"]);

    // Another subtree, with no widening between: `enter` would write it, so the pages must show it.
    let reader = fx.reader(cx);
    let before = reader.read_with(cx, |r, _| r.compiles_started());
    view.update(cx, |e, cx| e.narrow_to_heading(1, cx));
    cx.run_until_parked();
    assert_eq!(view.read_with(cx, |e, cx| e.narrowed_heading(cx)), Some(1));
    wait(cx, PREVIEW_DEBOUNCE_MS);
    assert_eq!(reader.read_with(cx, |r, _| r.compiles_started()), before + 1);
    assert_eq!(fx.titles(cx), ["a.org", "Reader: a \u{203a} Two"]);
}

/// Enough plain paragraphs for well over ten pages.
fn ten_pages() -> String {
    "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi.\n\n".repeat(600)
}

#[gpui_kit::test]
fn paging_keys_move_by_page(cx: &mut TestAppContext) {
    let fx = open(cx, &ten_pages());
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    let n = reader.read_with(cx, |r, _| r.page_count());
    assert!(n >= 10, "{n} pages");
    let at = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| r.indicator());
    let requests = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| r.raster_requests().to_vec());
    assert_eq!(at(cx), format!("p. 1 / {n}"));
    let first = requests(cx);
    assert!(!first.is_empty() && first.iter().all(|(page, _)| *page < n / 2), "only the pages in view: {first:?}");

    keys(&fx, cx, "space");
    keys(&fx, cx, "pagedown");
    assert_eq!(at(cx), format!("p. 3 / {n}"));
    keys(&fx, cx, "shift-space");
    assert_eq!(at(cx), format!("p. 2 / {n}"));
    keys(&fx, cx, "end");
    assert_eq!(at(cx), format!("p. {n} / {n}"));
    assert!(requests(cx).iter().any(|(page, _)| *page == n - 1));
    keys(&fx, cx, "home");
    assert_eq!(at(cx), format!("p. 1 / {n}"));

    // The indicator follows the wheel too.
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let pane = vcx.debug_bounds("export-preview-pages").expect("the pages are drawn");
    let down = ScrollDelta::Pixels(point(px(0.), px(-100_000.)));
    vcx.simulate_event(ScrollEvent { position: pane.center(), delta: down, ..Default::default() });
    vcx.run_until_parked();
    assert_eq!(at(cx), format!("p. {n} / {n}"));
    keys(&fx, cx, "home");

    let old = first[0].1;
    let before = requests(cx).len();
    keys(&fx, cx, "+");
    let new = requests(cx).split_off(before);
    assert!(new.iter().any(|(page, _)| *page == 0), "the visible pages again: {new:?}");
    assert!(new.iter().all(|(_, s)| (s - old * 1.25).abs() < 1e-3), "at 125% of {old}: {new:?}");
    assert!(reader.read_with(cx, |r, _| r.cached_pages()) <= CACHE_PAGES);
}

#[gpui_kit::test]
fn close_drops_everything(cx: &mut TestAppContext) {
    let fx = open(cx, &ten_pages());
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    assert!(reader.read_with(cx, |r, _| r.cached_pages()) > 0, "pages were rastered");

    reader.update(cx, |r, _| r.hold_compile());
    fx.open_tab(cx);
    fx.type_at(cx, 0, "q");
    wait(cx, PREVIEW_DEBOUNCE_MS);
    assert!(reader.read_with(cx, |r, _| r.is_updating()));
    fx.run(cx, "app::export_preview");
    let requested = reader.read_with(cx, |r, _| r.raster_requests().len());
    fx.on_ws(cx, |w, window, cx| w.close_tab(window, cx));
    assert_eq!(fx.titles(cx), ["a.org"]);

    reader.update(cx, |r, cx| r.release_compile(cx));
    wait(cx, PREVIEW_DEBOUNCE_MS);
    reader.read_with(cx, |r, _| {
        assert_eq!((r.cached_pages(), r.page_count(), r.is_updating()), (0, 0, false));
        assert_eq!(r.raster_requests().len(), requested);
    });
}

/// Plan 4's typing measurement (`en-editor/tests/it/perf.rs`), with the reader open and compiled.
#[gpui_kit::test]
#[ignore]
fn typing_with_preview_open_keeps_budget(cx: &mut TestAppContext) {
    // Unfolded, as plan 4 times it: the fixture asks for an overview.
    let text = org_fixtures::journal(3_500_000, 7).replacen("#+STARTUP: overview", "#+STARTUP: showall", 1);
    let mid = text.len() / 2;
    let heading = mid + text[mid..].find("\n* ").unwrap() + 1;
    let body = heading + text[heading..].find('\n').unwrap() + 1;
    let at = body + text[body..].find('\n').unwrap();
    let fx = open(cx, &text);
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    assert!(reader.read_with(cx, |r, _| r.page_count() > 0 && !r.is_updating()));
    fx.open_tab(cx);
    let ed = fx.editor(cx);
    ed.update(cx, |e, cx| e.set_point(at, cx));
    cx.run_until_parked();
    let mut v = Vec::new();
    for _ in 0..20 {
        let v0 = ed.read_with(cx, |e, cx| e.version(cx));
        let t = std::time::Instant::now();
        let ok = cx.update_window(fx.win, |_, _, cx| ed.update(cx, |e, cx| e.insert_at_point("x", cx))).unwrap();
        cx.run_until_parked();
        v.push(t.elapsed().as_secs_f64() * 1000.0);
        assert!(ok, "insert was refused");
        assert_eq!(ed.read_with(cx, |e, cx| e.version(cx)), v0 + 1, "the insert did not land");
    }
    v.sort_by(f64::total_cmp);
    let t = v[v.len() / 2];
    eprintln!("typing with the reader open {t:.1} ms (median of 20)");
    assert!(t < 16., "typing took {t:.1} ms");
}

/// Three chapters of some pages each; every chapter opens with a paragraph of its own.
fn three_chapters() -> String {
    let filler = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi.\n\n".repeat(150);
    ["One", "Two", "Three"].map(|c| format!("* {c}\nopener of {c}.\n\n{filler}")).concat()
}

#[gpui_kit::test]
fn contents_click_jumps_and_place_survives_edit_above(cx: &mut TestAppContext) {
    let source = three_chapters();
    // Unfolded, so the insert lands where it is put.
    let fx = open(cx, &format!("#+STARTUP: showall\n{source}"));
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    assert!(!drawn(&fx, cx, "export-preview-contents"));
    keys(&fx, cx, "c");
    assert!(drawn(&fx, cx, "export-preview-contents"));
    let titles: Vec<String> = reader.read_with(cx, |r, _| r.contents().iter().map(|h| h.title.clone()).collect());
    assert_eq!(titles, ["One", "Two", "Three"]);

    reader.update(cx, |r, cx| r.contents_jump(2, cx));
    cx.run_until_parked();
    let page = reader.read_with(cx, |r, _| r.top_page());
    let holds = reader.read_with(cx, |r, _| r.page_texts()[page].contains("opener of Three"));
    assert!(holds, "page {page} is not chapter three's");
    assert_eq!(reader.read_with(cx, |r, _| r.top_heading()).as_deref(), Some("Three"));

    // Some pages more in chapter one.
    fx.open_tab(cx);
    let ed = fx.editor(cx);
    let at = ed.read_with(cx, |e, cx| e.text(cx).find("alpha").unwrap());
    let insert = Splice { from: at, to: at, insert: "inserted words that push the rest down.\n\n".repeat(150) };
    assert!(ed.update(cx, |e, cx| e.apply(vec![insert], at, EditKind::Op, cx)));
    cx.run_until_parked();
    wait(cx, PREVIEW_DEBOUNCE_MS);
    fx.run(cx, "app::export_preview");
    assert_eq!(fx.reader(cx), reader);
    assert!(reader.read_with(cx, |r, _| r.top_page()) > page, "the chapter moved down, and the view with it");
    assert_eq!(reader.read_with(cx, |r, _| r.top_heading()).as_deref(), Some("Three"));

    // Full window is the zen command, from the reader too.
    keys(&fx, cx, "alt-enter");
    assert!(fx.ws.read_with(cx, |w, _| w.zen()));
}

#[gpui_kit::test]
fn place_is_remembered_per_file_and_template(cx: &mut TestAppContext) {
    let fx = open(cx, &three_chapters());
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    let places = fx.data.path().join("reader-places.json");
    reader.update(cx, |r, cx| r.contents_jump(1, cx));
    keys(&fx, cx, "w");
    reader.update(cx, |r, cx| r.contents_jump(1, cx));
    cx.run_until_parked();
    assert!(!places.exists(), "not written per scroll");
    fx.on_ws(cx, |w, window, cx| w.close_tab(window, cx));

    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&places).expect("written on close")).unwrap();
    let key = format!("{}\tdocument", fx.root.path().join("a.org").display());
    assert_eq!(json[&key]["zoom"], "fit-width", "{json}");
    assert!(json[&key]["anchor"].as_str().is_some_and(|a| !a.is_empty()), "{json}");

    fx.open_tab(cx);
    fx.run(cx, "app::export_preview");
    let again = fx.reader(cx);
    assert_ne!(again, reader);
    assert_eq!(again.read_with(cx, |r, _| r.top_heading()).as_deref(), Some("Two"));
    assert_eq!(again.read_with(cx, |r, _| r.zoom()), Zoom::FitWidth);
}

#[gpui_kit::test]
fn jump_back_opens_the_source_at_the_block(cx: &mut TestAppContext) {
    let source = three_chapters();
    let fx = open(cx, &source);
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    let at = source.find("opener of Two").unwrap();
    reader.update(cx, |r, cx| r.show_source(at, cx));
    cx.run_until_parked();
    keys(&fx, cx, "o");

    assert!(fx.ws.read_with(cx, |w, cx| w.reader(cx)).is_none(), "the editor's tab is active");
    let ed = fx.editor(cx);
    assert!(cx.update_window(fx.win, |_, window, cx| ed.read(cx).focus_handle().is_focused(window)).unwrap());
    assert_eq!(ed.read_with(cx, |e, _| e.point()), at);
}

fn pick(reader: &Entity<ExportPreview>, cx: &mut TestAppContext, id: &str) {
    assert!(reader.update(cx, |r, cx| r.pick_template(id, cx)), "{id} was not picked");
    cx.run_until_parked();
    assert_eq!(reader.read_with(cx, |r, _| r.template_id().map(str::to_string)).as_deref(), Some(id));
}

#[gpui_kit::test]
fn gallery_lists_kind_and_pick_remembers(cx: &mut TestAppContext) {
    let source = "* Ada\n** Engineer\n:PROPERTIES:\n:DATES: 2020\n:END:\n** Author\n:PROPERTIES:\n:ORG: Press\n:END:\n";
    let fx = open(cx, source);
    let ed = fx.editor(cx);
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    let ids = |cx: &mut TestAppContext, all| reader.read_with(cx, |r, _| r.gallery_ids(all));

    assert_eq!(ids(cx, false), ["resume-classic", "resume-modern"], "the document's kind only");
    let all = ids(cx, true);
    assert_eq!(all.first().map(String::as_str), Some("resume-classic"), "{all:?}");
    assert_eq!(all.len(), org_export::builtins().len(), "{all:?}");
    assert!(all.iter().any(|id| id == "document"), "{all:?}");

    // `t` opens the gallery: page 1 in each listed template lands, and `q`/Escape leaves only the gallery.
    let gallery = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| (r.gallery_open(), r.thumbnail_ids()));
    keys(&fx, cx, "t");
    assert_eq!(gallery(cx), (true, vec!["resume-classic".to_string(), "resume-modern".to_string()]));
    fx.run(cx, "preview::close");
    assert!(!gallery(cx).0);
    assert_eq!(fx.reader(cx), reader, "the tab stays");
    keys(&fx, cx, "t");

    pick(&reader, cx, "document");
    assert!(!gallery(cx).0, "a pick closes the gallery");
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(fx.data.path().join("export-templates.json")).unwrap()).unwrap();
    let file = fx.root.path().join("a.org");
    assert_eq!(json[file.to_str().unwrap()], "document", "{json}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), source);
    assert_eq!(ids(cx, false), ["resume-classic", "resume-modern"], "the kind is the document's, not the pick's");
}

#[gpui_kit::test]
fn pin_inserts_one_undoable_line(cx: &mut TestAppContext) {
    let source = "#+TITLE: T\r\nsome text\r\n";
    let pinned = |id: &str| format!("#+TITLE: T\r\n#+EXPORT_TEMPLATE: {id}\r\nsome text\r\n");
    let fx = open(cx, source);
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    pick(&reader, cx, "novel");
    fx.open_tab(cx);

    fx.run(cx, "app::export_pin_template");
    assert_eq!(fx.editor_text(cx), pinned("novel"));
    fx.run(cx, "editor::undo");
    assert_eq!(fx.editor_text(cx), source, "one step");

    // Again, then another template: the value is replaced, even though the file now names one.
    fx.run(cx, "app::export_pin_template");
    pick(&reader, cx, "article");
    fx.run(cx, "app::export_pin_template");
    assert_eq!(fx.editor_text(cx), pinned("article"));

    // A narrowed view is refused.
    let ed = fx.editor(cx);
    ed.update(cx, |e, cx| e.set_point(0, cx));
    let at = fx.editor_text(cx).len();
    let heading = Splice { from: at, to: at, insert: "* One\r\n".into() };
    assert!(ed.update(cx, |e, cx| e.apply(vec![heading], 0, EditKind::Op, cx)));
    ed.update(cx, |e, cx| e.narrow_to_heading(0, cx));
    cx.run_until_parked();
    pick(&reader, cx, "novel");
    let before = fx.editor_text(cx);
    fx.run(cx, "app::export_pin_template");
    assert_eq!(fx.editor_text(cx), before);
    let echo = fx.ws.read_with(cx, |w, _| w.echo().map(|s| s.to_string()));
    assert_eq!(echo.as_deref(), Some("Widen to pin the template"));
}

/// A user template's folder under `<data dir>/templates/`: the manifest and `template.typ`.
fn user_folder(data: &Path, id: &str, api: u32, typ: &str) -> PathBuf {
    let dir = data.join("templates").join(id);
    std::fs::create_dir_all(&dir).unwrap(); // gate: allowed
    let toml = format!("api = {api}\nlabel = \"{id}\"\nkind = \"document\"\npage = \"a4\"\n");
    std::fs::write(dir.join("template.toml"), toml).unwrap(); // gate: allowed
    std::fs::write(dir.join("template.typ"), typ).unwrap(); // gate: allowed
    dir
}

const PLAIN_TYP: &str = "#let template(doc, body) = { body }\n";

#[gpui_kit::test]
fn user_template_appears_and_compiles(cx: &mut TestAppContext) {
    let fx = open(cx, "some plain text\n");
    let typ = "#import \"parts/mark.typ\": mark\n#let template(doc, body) = { mark\n body }\n";
    let plain = user_folder(fx.data.path(), "plain", 1, typ);
    std::fs::create_dir_all(plain.join("parts")).unwrap(); // gate: allowed
    std::fs::write(plain.join("parts/mark.typ"), "#let mark = [narwhal]\n").unwrap(); // gate: allowed
    // Never in a built-in's place.
    user_folder(fx.data.path(), "document", 1, PLAIN_TYP);
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);

    let ids = reader.read_with(cx, |r, _| r.gallery_ids(false));
    assert_eq!(ids, ["document", "user:document", "plain"]);
    pick(&reader, cx, "plain");
    assert!(reader.read_with(cx, |r, _| r.page_count()) >= 1);
    let text = text_of(&reader, cx);
    assert!(text.contains("narwhal") && text.contains("some plain text"), "{text}");

    // The first compile of the next reader takes the remembered one.
    fx.on_ws(cx, |w, window, cx| w.close_tab(window, cx));
    fx.open_tab(cx);
    fx.run(cx, "app::export_preview");
    let again = fx.reader(cx);
    assert_eq!(again.read_with(cx, |r, _| r.template_id().map(str::to_string)).as_deref(), Some("plain"));
    assert!(text_of(&again, cx).contains("narwhal"));
}

#[gpui_kit::test]
fn bad_user_templates_never_default(cx: &mut TestAppContext) {
    let fx = open(cx, "#+EXPORT_TEMPLATE: newer\nsome plain text\n");
    let data = fx.data.path();
    user_folder(data, "newer", 2, PLAIN_TYP);
    user_folder(data, "broken", 1, "#let template(doc, body) = {\n");
    // Good and of the document's kind: listed, never a default.
    #[allow(unused_variables)]
    let good = user_folder(data, "good", 1, PLAIN_TYP);
    #[allow(unused_mut)]
    let mut bad = vec!["newer", "broken"];
    #[cfg(unix)]
    let outside = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        let secret = outside.path().join("secret.typ");
        std::fs::write(&secret, "#let template(doc, body) = { [SECRETTEMPLATE] }\n").unwrap(); // gate: allowed
        let x = user_folder(data, "x", 1, PLAIN_TYP);
        std::fs::remove_file(x.join("template.typ")).unwrap(); // gate: allowed
        std::os::unix::fs::symlink(&secret, x.join("template.typ")).unwrap(); // gate: allowed
        std::os::unix::fs::symlink(&secret, good.join("extra.typ")).unwrap(); // gate: allowed
        // A whole valid template, linked in as a folder.
        let elsewhere = user_folder(outside.path(), "y", 1, PLAIN_TYP);
        std::os::unix::fs::symlink(elsewhere, data.join("templates/y")).unwrap(); // gate: allowed
        bad.extend(["x", "y"]);
    }
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    let shown = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| r.template_id().map(str::to_string));
    assert_eq!(shown(cx).as_deref(), Some("document"));

    let ids = reader.read_with(cx, |r, _| r.gallery_ids(false));
    assert!(ids.iter().any(|id| id == "good"), "{ids:?}");
    for id in bad {
        assert!(ids.iter().any(|i| i == id), "{id} is not listed: {ids:?}");
        let error = reader.read_with(cx, |r, _| r.gallery_error(id)).unwrap_or_else(|| panic!("{id} shows no error"));
        if id == "y" {
            assert_eq!(error, "linked template folders are not read");
        }
        assert!(!reader.update(cx, |r, cx| r.pick_template(id, cx)), "{id} was picked");
    }
    assert_eq!(shown(cx).as_deref(), Some("document"));

    // The outside file is in nothing that was loaded.
    for t in en_app::user_templates::load_all(data).into_iter().flatten() {
        let org_export::TypstSrc::User { main, files } = t.typst else { panic!("{} is not a user template", t.id) };
        assert!(!main.contains("SECRETTEMPLATE"), "{}", t.id);
        assert!(files.iter().all(|(_, bytes)| !String::from_utf8_lossy(bytes).contains("SECRETTEMPLATE")), "{}", t.id);
        assert!(t.id != "x" && t.id != "y", "{}", t.id);
    }
}

/// A click in the middle of the thing drawn as `selector`.
fn click(fx: &Fx, cx: &mut TestAppContext, selector: &'static str) {
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let at = vcx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is drawn")).center();
    vcx.simulate_click(at, Default::default());
    vcx.run_until_parked();
}

#[gpui_kit::test]
fn header_zoom_controls_click(cx: &mut TestAppContext) {
    let fx = open(cx, "one paragraph\n");
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    let zoom = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| r.zoom());
    assert_eq!(zoom(cx), Zoom::Scale(1.0));
    for (selector, want) in [
        ("export-preview-zoom-in", Zoom::Scale(1.25)),
        ("export-preview-zoom-out", Zoom::Scale(1.0)),
        ("export-preview-zoom-label", Zoom::FitWidth),
        ("export-preview-zoom-label", Zoom::FitPage),
        ("export-preview-zoom-label", Zoom::FitWidth),
    ] {
        // The keys are elsewhere: the control brings them to the reader.
        cx.update_window(fx.win, |_, window, cx| window.blur(cx)).unwrap();
        cx.run_until_parked();
        click(&fx, cx, selector);
        assert_eq!(zoom(cx), want, "after {selector}");
    }
}

#[gpui_kit::test]
fn mouse_down_on_a_page_focuses_the_reader(cx: &mut TestAppContext) {
    let fx = open(cx, "one paragraph\n");
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    let focused = |cx: &mut TestAppContext| {
        cx.update_window(fx.win, |_, window, cx| reader.read(cx).focus.is_focused(window)).unwrap()
    };
    cx.update_window(fx.win, |_, window, cx| window.blur(cx)).unwrap();
    cx.run_until_parked();
    assert!(!focused(cx));

    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let pane = vcx.debug_bounds("export-preview-pages").expect("the pages are drawn");
    // Near the top of the pane, on the first page.
    let at = point(pane.center().x, pane.origin.y + px(40.));
    vcx.simulate_mouse_down(at, MouseButton::Left, Default::default());
    vcx.simulate_mouse_up(at, MouseButton::Left, Default::default());
    vcx.run_until_parked();
    assert!(focused(cx));
    keys(&fx, cx, "ctrl-=");
    assert_eq!(reader.read_with(cx, |r, _| r.zoom()), Zoom::Scale(1.25));
    keys(&fx, cx, "ctrl-0");
    assert_eq!(reader.read_with(cx, |r, _| r.zoom()), Zoom::FitWidth);

    // A double click still goes to the source.
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    vcx.simulate_event(MouseDownEvent { position: at, button: MouseButton::Left, click_count: 2, ..Default::default() });
    vcx.run_until_parked();
    assert!(fx.ws.read_with(cx, |w, cx| w.reader(cx)).is_none(), "the editor's tab is active");
}

#[gpui_kit::test]
fn ctrl_wheel_steps_the_zoom_without_scrolling(cx: &mut TestAppContext) {
    let fx = open(cx, &ten_pages());
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    let zoom = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| r.zoom());
    let at = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| r.indicator());
    let first = at(cx);
    let wheel = |cx: &mut TestAppContext, dy: f32, held: bool| {
        let modifiers = if held { cx.update(|cx| Modifiers::secondary_key(cx)) } else { Modifiers::default() };
        let mut vcx = VisualTestContext::from_window(fx.win, cx);
        let pane = vcx.debug_bounds("export-preview-pages").expect("the pages are drawn");
        let delta = ScrollDelta::Pixels(point(px(0.), px(dy)));
        vcx.simulate_event(ScrollEvent { position: pane.center(), delta, modifiers, ..Default::default() });
        vcx.run_until_parked();
    };

    wheel(cx, 100_000., true);
    assert_eq!(zoom(cx), Zoom::Scale(1.25));
    wheel(cx, -100_000., true);
    assert_eq!(zoom(cx), Zoom::Scale(1.0));
    assert_eq!(at(cx), first, "the pages did not scroll");
    wheel(cx, -100_000., false);
    assert_eq!(zoom(cx), Zoom::Scale(1.0));
    assert_ne!(at(cx), first, "a plain wheel still scrolls");
}

#[gpui_kit::test]
fn zoom_works_over_a_reader_in_the_unfocused_pane(cx: &mut TestAppContext) {
    let fx = open(cx, "one paragraph\n");
    fx.run(cx, "app::export_preview");
    let reader = fx.reader(cx);
    // An inactive window reports no focus change, and the panes learn of a press only through one.
    cx.update_window(fx.win, |_, window, _| window.activate_window()).unwrap();
    cx.run_until_parked();
    // The reader in one pane, a view of the source in the other.
    fx.open_tab(cx);
    fx.run(cx, "pane::split_below");
    fx.run(cx, "pane::other");
    fx.run(cx, "app::export_preview");
    assert_eq!(fx.reader(cx), reader);
    fx.run(cx, "pane::other");
    let ed = fx.editor(cx);
    let to_editor = |cx: &mut TestAppContext| {
        cx.update_window(fx.win, |_, window, cx| {
            let h = ed.read(cx).focus_handle().clone();
            h.focus(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(fx.ws.read_with(cx, |w, cx| w.reader(cx)).is_none(), "the editor's pane is the focused one");
    };
    let zoom = |cx: &mut TestAppContext| reader.read_with(cx, |r, _| r.zoom());

    to_editor(cx);
    let held = cx.update(|cx| Modifiers::secondary_key(cx));
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let pane = vcx.debug_bounds("export-preview-pages").expect("the pages are drawn");
    let delta = ScrollDelta::Pixels(point(px(0.), px(40.)));
    vcx.simulate_event(ScrollEvent { position: pane.center(), delta, modifiers: held, ..Default::default() });
    vcx.run_until_parked();
    assert_eq!(zoom(cx), Zoom::Scale(1.25), "one wheel event");

    to_editor(cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let plus = vcx.debug_bounds("export-preview-zoom-in").expect("+ is drawn").center();
    vcx.simulate_mouse_down(plus, MouseButton::Left, Default::default());
    vcx.run_until_parked();
    vcx.simulate_mouse_up(plus, MouseButton::Left, Default::default());
    vcx.run_until_parked();
    assert_eq!(zoom(cx), Zoom::Scale(1.5), "one click");

    // Down and up with nothing run between.
    to_editor(cx);
    click(&fx, cx, "export-preview-zoom-out");
    assert_eq!(zoom(cx), Zoom::Scale(1.25), "a quick click");

    to_editor(cx);
    let mut vcx = VisualTestContext::from_window(fx.win, cx);
    let pane = vcx.debug_bounds("export-preview-pages").expect("the pages are drawn");
    vcx.simulate_click(point(pane.center().x, pane.origin.y + px(20.)), Default::default());
    vcx.run_until_parked();
    keys(&fx, cx, "ctrl-=");
    assert_eq!(zoom(cx), Zoom::Scale(1.5), "keys after a press on the page");
    // The reader's pane is the focused one, so the workspace has no active editor to ask.
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), "one paragraph\n");
}
