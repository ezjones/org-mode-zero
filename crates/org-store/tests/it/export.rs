use org_store::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, bytes).unwrap(); // gate: allowed
    p
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

fn export(path: &Path, source: &Path, replace: Replace) -> Result<Disk, ExportWriteError> {
    write_export(&ExportWrite { path, bytes: b"new", source, replace })
}

#[test]
fn writes_new_file() {
    let d = TempDir::new().unwrap();
    let src = put(d.path(), "notes.org", b"* A\n");
    let out = d.path().join("out.html");
    assert_eq!(check_export_target(&out, &src), Ok(None));
    let disk = export(&out, &src, Replace::Never).unwrap();
    assert_eq!(fs::read(&out).unwrap(), b"new");
    assert_eq!(disk.hash, hash(b"new"));
    assert_eq!(disk.len, 3);
    assert_eq!(names(d.path()), ["notes.org", "out.html"], "no temp file left");
}

#[test]
fn new_file_never_replaces() {
    let d = TempDir::new().unwrap();
    let src = put(d.path(), "notes.org", b"* A\n");
    let out = put(d.path(), "out.pdf", b"old");
    let r = export(&out, &src, Replace::Never);
    assert!(matches!(r, Err(ExportWriteError::Exists(ref disk)) if disk.hash == hash(b"old")), "{r:?}");
    assert_eq!(fs::read(&out).unwrap(), b"old");
    assert_eq!(names(d.path()), ["notes.org", "out.pdf"]);
}

#[test]
fn replace_requires_unchanged_hash() {
    let d = TempDir::new().unwrap();
    let src = put(d.path(), "notes.org", b"* A\n");
    let out = put(d.path(), "out.md", b"old");
    let confirmed = check_export_target(&out, &src).unwrap().expect("target exists");
    put(d.path(), "out.md", b"changed");
    let r = export(&out, &src, Replace::IfUnchanged(confirmed));
    assert_eq!(r, Err(ExportWriteError::Changed));
    assert_eq!(fs::read(&out).unwrap(), b"changed");
    let again = check_export_target(&out, &src).unwrap().expect("target exists");
    let disk = export(&out, &src, Replace::IfUnchanged(again)).unwrap();
    assert_eq!(disk.hash, hash(b"new"));
    assert_eq!(fs::read(&out).unwrap(), b"new");
}

#[test]
fn refuses_org_targets_and_the_source() {
    let d = TempDir::new().unwrap();
    let org = put(d.path(), "notes.org", b"* A\n");
    for name in ["x.org", "X.ORG", "y.org_archive", "notes.org.", "notes.org "] {
        let r = export(&d.path().join(name), &org, Replace::Never);
        assert_eq!(r, Err(ExportWriteError::OrgTarget), "{name:?}");
    }
    let txt = put(d.path(), "notes.txt", b"source");
    let confirmed = check_export_target(&org, &txt);
    assert_eq!(confirmed, Err(ExportWriteError::OrgTarget));
    assert_eq!(export(&txt, &txt, Replace::Never), Err(ExportWriteError::SameAsSource));
    assert_eq!(names(d.path()), ["notes.org", "notes.txt"]);
    #[cfg(unix)]
    {
        let out = d.path().join("out.html");
        for (to, want) in [(&org, ExportWriteError::OrgTarget), (&txt, ExportWriteError::SameAsSource)] {
            std::os::unix::fs::symlink(to, &out).unwrap(); // gate: allowed
            let disk = load(to).unwrap().disk;
            assert_eq!(export(&out, &txt, Replace::IfUnchanged(disk)), Err(want));
            fs::remove_file(&out).unwrap(); // gate: allowed
        }
    }
    assert_eq!(fs::read(&org).unwrap(), b"* A\n");
    assert_eq!(fs::read(&txt).unwrap(), b"source");
}

#[test]
fn refuses_missing_folder_special_names_and_guard() {
    let d = TempDir::new().unwrap();
    let src = put(d.path(), "notes.org", b"* A\n");
    let refused = |p: &Path| export(p, &src, Replace::Never);

    assert_eq!(refused(&d.path().join("nope/out.md")), Err(ExportWriteError::NoFolder));
    assert!(!d.path().join("nope").exists());

    for name in [".#out.md", "#out.md#", "out.md~", "out.md.emacsnext-tmp", "out.html:x.org"] {
        assert_eq!(refused(&d.path().join(name)), Err(ExportWriteError::SpecialName), "{name}");
    }

    let dir = d.path().join("folder.md");
    fs::create_dir(&dir).unwrap(); // gate: allowed
    assert_eq!(refused(&dir), Err(ExportWriteError::NotAFile));
    #[cfg(unix)]
    {
        let dangling = d.path().join("dangling.md");
        std::os::unix::fs::symlink(d.path().join("gone"), &dangling).unwrap(); // gate: allowed
        assert_eq!(refused(&dangling), Err(ExportWriteError::NotAFile));
        // Opening a FIFO would block: the answer must come from the file type alone.
        let fifo = d.path().join("pipe.md");
        assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success()); // gate: allowed
        assert_eq!(refused(&fifo), Err(ExportWriteError::NotAFile));
        assert!(!d.path().join("gone").exists());
        assert_eq!(names(d.path()), ["dangling.md", "folder.md", "notes.org", "pipe.md"]);
    }

    assert_eq!(std::env::var("EMACSNEXT_WRITE_GUARD").as_deref(), Ok("1"), "the guard must be on in tests");
    let guarded_s = format!("{}/org/.emacsnext-guard-test", std::env::var("HOME").unwrap());
    let guarded = Path::new(&guarded_s);
    let r = refused(&guarded.join("out.md"));
    assert!(matches!(r, Err(ExportWriteError::Protected(_))), "{r:?}");
    assert!(!guarded.exists());
}
