use en_app::workspace::{Args, Workspace};
use gpui_kit::{AnyWindowHandle, Entity, TestAppContext, VisualTestContext};
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

fn open(cx: &mut TestAppContext) -> Fx {
    let root = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    put(&root.path().join("a.org"), "* A\nroof\n");
    put(&root.path().join("b.org"), "* B\n");
    put(&root.path().join("c.org"), "x\n");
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
    cx.run_until_parked();
    Fx {
        win,
        ws,
        root,
        _data: data,
    }
}

fn hits(vcx: &mut VisualTestContext, ws: &Entity<Workspace>, q: &str) -> usize {
    ws.read_with(vcx, |w, _| {
        en_search::text::query(w.corpus().unwrap(), q, 10).len()
    })
}

#[gpui_kit::test]
fn corpus_builds_after_index(cx: &mut TestAppContext) {
    let fx = open(cx);
    let vcx = &mut VisualTestContext::from_window(fx.win, cx);
    fx.ws.read_with(vcx, |w, _| {
        assert_eq!(w.corpus().unwrap().len(), 3);
        assert_eq!(w.corpus_status(), "Search: 3 files");
    });
}

#[gpui_kit::test]
fn root_switch_rebuilds(cx: &mut TestAppContext) {
    let fx = open(cx);
    let vcx = &mut VisualTestContext::from_window(fx.win, cx);
    let other = tempfile::tempdir().unwrap();
    put(&other.path().join("o.org"), "* O\nslate\n");
    let old_ticket = fx.ws.read_with(vcx, |w, _| w.corpus_ticket());
    let dir: PathBuf = other.path().to_path_buf();
    fx.ws.update(vcx, |w, cx| w.open_folder_at(dir, cx));
    fx.ws
        .read_with(vcx, |w, _| assert!(w.corpus().is_none(), "cleared at once"));
    vcx.run_until_parked();
    fx.ws.read_with(vcx, |w, _| {
        let c = w.corpus().unwrap();
        assert_eq!(c.len(), 1);
        assert!(c.text(Path::new("a.org")).is_none());
    });
    // A result from the old ticket is ignored.
    let mut stale = en_search::text::Corpus::new();
    stale.set_file(Path::new("a.org"), "A", "roof\n".into());
    fx.ws
        .update(vcx, |w, cx| w.corpus_done(old_ticket, Arc::new(stale), cx));
    fx.ws.read_with(vcx, |w, _| {
        assert_eq!(w.corpus().unwrap().len(), 1);
        assert!(w.corpus().unwrap().text(Path::new("a.org")).is_none());
    });
}

#[gpui_kit::test]
fn watcher_update_replaces(cx: &mut TestAppContext) {
    let fx = open(cx);
    let vcx = &mut VisualTestContext::from_window(fx.win, cx);
    assert_eq!(hits(vcx, &fx.ws, "roof"), 1);
    put(&fx.root.path().join("a.org"), "* A\nslate\n");
    fx.ws
        .update(vcx, |w, cx| w.file_changed(Path::new("a.org"), cx));
    vcx.run_until_parked();
    assert_eq!(hits(vcx, &fx.ws, "slate"), 1);
    assert_eq!(hits(vcx, &fx.ws, "roof"), 0);
    std::fs::remove_file(fx.root.path().join("b.org")).unwrap(); // gate: allowed (tempdir)
    fx.ws
        .update(vcx, |w, cx| w.file_changed(Path::new("b.org"), cx));
    vcx.run_until_parked();
    fx.ws
        .read_with(vcx, |w, _| assert_eq!(w.corpus().unwrap().len(), 2));
}
