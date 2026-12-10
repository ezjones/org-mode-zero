use en_app::demo::{self, Pace, Step};
use en_app::saving::{SaveResult, Why};
use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, Entity, TestAppContext};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct Fx {
    win: AnyWindowHandle,
    ws: Entity<Workspace>,
    root: tempfile::TempDir,
    _data: tempfile::TempDir,
}

fn build(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("a.org"), b"#+STARTUP: showall\n* A\nbody\n").unwrap(); // gate: allowed
    cx.update(|cx| {
        en_app::init(cx);
        en_app::bind_keys(cx);
    });
    let args = Args {
        root: Some(root.path().to_path_buf()),
        data_dir: Some(data.path().to_path_buf()),
        demo_script: Some(PathBuf::from("demo.txt")),
        ..Default::default()
    };
    let (win, ws) = cx
        .update(|cx| gpui_kit::open_window(gpui_kit::WindowOptions::default(), cx, |window, cx| Workspace::build(args, window, cx)))
        .expect("open window");
    cx.run_until_parked();
    Fx { win, ws, root, _data: data }
}

fn run(fx: &Fx, steps: Vec<Step>, cx: &mut TestAppContext) -> Result<Vec<(String, u64)>, String> {
    let out = Rc::new(RefCell::new(None));
    let (win, ws, sink) = (fx.win, fx.ws.clone(), out.clone());
    cx.spawn(move |mut cx| async move {
        let r = demo::run(win, ws, steps, Pace::none(), &mut cx).await;
        *sink.borrow_mut() = Some(r);
    })
    .detach();
    cx.run_until_parked();
    let r = out.borrow_mut().take().expect("the script finished");
    r
}

#[gpui_kit::test]
fn script_runs_its_lines_in_order(cx: &mut TestAppContext) {
    let fx = build(cx);
    let steps = demo::parse("# a comment\n\nopen a.org\nwait 0\ncmd editor::doc_end\ntype qrs\nmark end\n").unwrap();
    let marks = run(&fx, steps, cx).unwrap();
    cx.run_until_parked();
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].0, "end");
    let ed = fx.ws.read_with(cx, |w, _| w.editor().cloned()).expect("editor");
    assert_eq!(ed.read_with(cx, |e, cx| e.text(cx).to_string()), "#+STARTUP: showall\n* A\nbodyqrs\n");
}

#[gpui_kit::test]
fn unknown_line_is_refused_before_anything_runs(_cx: &mut TestAppContext) {
    for bad in [
        "open a.org\ndance now\n",
        "open a.org\nwait soon\n",
        "cmd no::such_command\n",
        "open /etc/passwd\n",
        "open ../x.org\n",
        "mark\n",
        "cmd app::save\n",
    ] {
        assert!(demo::parse(bad).is_err(), "{bad:?} must be refused");
    }
    let e = demo::parse("open a.org\nwait 5\nbogus\n").unwrap_err();
    assert!(e.contains("line 3"), "{e}");
}

#[gpui_kit::test]
fn save_is_refused_during_a_demo_run(cx: &mut TestAppContext) {
    let fx = build(cx);
    let steps = demo::parse("open a.org\ncmd editor::doc_end\ntype qrs\n").unwrap();
    run(&fx, steps, cx).unwrap();
    let path = fx.root.path().join("a.org");
    let r = fx.ws.update(cx, |w, cx| w.save_file(Path::new(&path), Why::Command, cx));
    cx.run_until_parked();
    let r = cx.foreground_executor().block_test(r);
    assert!(matches!(r, SaveResult::Refused(_)), "{r:?}");
    // The autosave idle timer and a blur never write either.
    cx.executor().advance_clock(std::time::Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(std::fs::read(&path).unwrap(), b"#+STARTUP: showall\n* A\nbody\n");
}

/// Every script under docs/demo/scripts parses (so every `cmd` id is registered), opens only files that exist in
/// docs/demo, has unique marks, and the tour is a minute or so long.
#[test]
fn shipped_scripts_parse_and_open_real_files() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/demo");
    let mut seen = 0;
    for entry in std::fs::read_dir(demo.join("scripts")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "demo") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let steps = demo::parse(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut marks = std::collections::HashSet::new();
        let mut waits = 0;
        for s in &steps {
            match s {
                Step::Open(p) => assert!(demo.join(p).is_file(), "{name}: {} is not in docs/demo", p.display()),
                Step::Mark(m) => assert!(marks.insert(m.clone()), "{name}: mark {m} twice"),
                Step::Wait(ms) => waits += ms,
                _ => {}
            }
        }
        assert!(!marks.is_empty(), "{name} has no mark");
        if name == "tour.demo" {
            assert!((60_000..=90_000).contains(&waits), "tour waits {waits} ms");
        }
        seen += 1;
    }
    assert!(seen >= 11, "only {seen} scripts");
}
