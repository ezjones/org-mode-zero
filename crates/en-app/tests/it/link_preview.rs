use en_app::link_preview::{card, plan, preview, Find, Need, Preview, Show, Sources};
use org_core::{Defaults, Document};
use org_index::{Index, IndexOptions};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn doc(text: &str) -> Document {
    Document::parse(text.to_string(), &Defaults::default())
}

/// `plan` from `/r/x.org` with `open` buffers, `disk` the only paths that exist, and no index.
fn run(target: &str, open: &[(PathBuf, &Document)], disk: &[&str]) -> Show {
    let disk: HashSet<PathBuf> = disk.iter().map(PathBuf::from).collect();
    let exists = |p: &Path| disk.contains(p);
    let src = Sources { open, index: None, root: Path::new("/r"), home: Path::new("/home/u"), exists: &exists };
    plan(target, Path::new("/r/x.org"), &src)
}

fn disk_need(s: Show) -> (PathBuf, Find) {
    match s {
        Show::Show(Need::Disk { path, search }) => (path, search),
        s => panic!("not a disk need: {s:?}"),
    }
}

#[test]
fn id_link_card_skips_drawers_and_caps_lines() {
    let long = "é".repeat(130);
    let text = format!(
        "* Other\n* TODO [#A] Target :a:b:\r\nSCHEDULED: <2026-01-01 Thu>\r\n:PROPERTIES:\r\n:ID: abc\r\n:END:\r\n\
         :LOGBOOK:\r\nCLOCK: x\r\n:END:\r\n{long}\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n** child\r\n"
    );
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("t.org");
    std::fs::write(&file, &text).unwrap(); // gate: allowed
    let opts = IndexOptions { root: root.path().to_path_buf(), cache_dir: None, defaults: Default::default(), plain_stamps: false };
    let (index, _) = Index::build(&opts).unwrap();
    let exists = |p: &Path| p == file;
    let src = Sources { open: &[], index: Some(&index), root: root.path(), home: Path::new("/home/u"), exists: &exists };
    let (path, find) = disk_need(plan("id:abc", &root.path().join("x.org"), &src));
    assert_eq!(path, file);
    // The id is found in the loaded text, wherever it is by now.
    let loaded = doc(&format!("* New first\n{text}"));
    let p = preview(&loaded, &path, &find).unwrap();
    let cut = "é".repeat(120);
    assert_eq!(
        p,
        Preview {
            title: "Target".into(),
            todo: Some("TODO".into()),
            tags: vec!["a".into(), "b".into()],
            lines: [cut.as_str(), "2", "3", "4", "5", "6"].map(String::from).to_vec(),
        }
    );
    assert!(preview(&doc("* nothing\n"), &path, &find).unwrap_err().contains("abc"));
}

#[test]
fn file_search_link_finds_heading() {
    let (path, find) = disk_need(run("file:sub/y%20z.org::*Some heading", &[], &["/r/sub/y z.org"]));
    assert_eq!(path, Path::new("/r/sub/y z.org"));
    let d = doc("#+TITLE: The File\n:PROPERTIES:\n:ID: f\n:END:\nintro\n* DONE [#B] Some   heading [1/2] :t:\nbody\n");
    let p = preview(&d, &path, &find).unwrap();
    assert_eq!((p.todo.as_deref(), p.lines), (Some("DONE"), vec!["body".to_string()]));
    // A plain file link: the file's title and the text before the first heading.
    let (_, top) = disk_need(run("file:sub/y.org", &[], &["/r/sub/y.org"]));
    let p = preview(&d, &path, &top).unwrap();
    assert_eq!((p.title.as_str(), p.todo, p.lines), ("The File", None, vec!["intro".to_string()]));
    assert_eq!(card(&doc("text\n"), None, Path::new("/r/notes.org")).title, "notes");
}

#[test]
fn missing_target_is_not_found() {
    for (target, what) in [("file:gone.org", "gone.org"), ("id:nope", "nope"), ("./gone.org::*H", "gone.org")] {
        match run(target, &[], &[]) {
            Show::NotFound(m) => assert!(m.contains(what), "{m}"),
            s => panic!("{target}: {s:?}"),
        }
    }
    let d = doc("* A\n");
    let open = [(PathBuf::from("/r/y.org"), &d)];
    let live = run("file:y.org::*Missing", &open, &["/r/y.org"]);
    assert!(matches!(&live, Show::NotFound(m) if m.contains("Missing")), "{live:?}");
    let err = preview(&d, Path::new("/r/y.org"), &Find::Search("*Missing".into())).unwrap_err();
    assert!(err.contains("Missing"), "{err}");
}

#[test]
fn web_elisp_shell_links_give_no_card() {
    let never = |p: &Path| -> bool { panic!("exists called on {p:?}") };
    let src = Sources { open: &[], index: None, root: Path::new("/r"), home: Path::new("/home/u"), exists: &never };
    for target in [
        "https://example.com",
        "elisp:(delete-file \"x\")",
        "shell:rm -rf /",
        "*Heading",
        "file://host/share/a.org",
        "file:\\\\host\\share\\a.org",
    ] {
        assert_eq!(plan(target, Path::new("/r/x.org"), &src), Show::NoCard, "{target}");
    }
    // Three slashes are an absolute local path, not a network share.
    assert_eq!(disk_need(run("file:///r/y.org", &[], &["/r/y.org"])).0, Path::new("/r/y.org"));
    assert_eq!(run("file:pic.png", &[], &["/r/pic.png"]), Show::NoCard);
}

#[test]
fn live_buffer_beats_disk() {
    let d = doc("* Unsaved heading\n:PROPERTIES:\n:ID: live\n:END:\nnew text\n");
    let open = [(PathBuf::from("/r/y.org"), &d)];
    for target in ["file:./sub/../y.org::*Unsaved heading", "id:live"] {
        let Show::Show(Need::Live { path, search }) = run(target, &open, &["/r/y.org"]) else { panic!("{target}: not live") };
        assert_eq!(path, Path::new("/r/y.org"));
        assert_eq!(preview(&d, &path, &search).unwrap().lines, ["new text"]);
    }
}
