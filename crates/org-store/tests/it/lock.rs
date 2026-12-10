use org_store::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, bytes).unwrap(); // gate: allowed
    p
}
fn req<'a>(path: &'a Path, text: &'a str, expect: &'a Expect) -> SaveRequest<'a> {
    SaveRequest { path, text, expect, lossy: false, ignore_lock: false }
}

#[cfg(unix)]
#[test]
fn lock_symlink_detected() {
    let d = TempDir::new().unwrap();
    let a = put(d.path(), "a.org", b"* A\n");
    let lock = d.path().join(".#a.org");
    std::os::unix::fs::symlink("user@host.4242:1700000000", &lock).unwrap(); // gate: allowed
    assert!(!lock.exists());
    let l = emacs_lock(&a).expect("lock found");
    assert_eq!(l.owner.as_deref(), Some("user@host.4242"));
    assert_eq!(l.lock_path, lock);
}

#[test]
fn lock_file_detected() {
    let d = TempDir::new().unwrap();
    let a = put(d.path(), "a.org", b"* A\n");
    put(d.path(), ".#a.org", b"user@WIN.77:1");
    let l = emacs_lock(&a).expect("lock found");
    assert_eq!(l.owner.as_deref(), Some("user@WIN.77"));
}

#[test]
fn no_lock() {
    let d = TempDir::new().unwrap();
    let a = put(d.path(), "a.org", b"* A\n");
    assert_eq!(emacs_lock(&a), None);
    put(d.path(), "#a.org#", b"autosave");
    assert_eq!(emacs_lock(&a), None);
}

#[cfg(unix)]
#[test]
fn lock_next_to_truename() {
    let d = TempDir::new().unwrap();
    fs::create_dir(d.path().join("real")).unwrap(); // gate: allowed
    put(&d.path().join("real"), "a.org", b"* A\n");
    put(&d.path().join("real"), ".#a.org", b"user@host.1:2");
    let link = d.path().join("link.org");
    std::os::unix::fs::symlink(d.path().join("real/a.org"), &link).unwrap(); // gate: allowed
    assert!(emacs_lock(&link).is_some());
}

#[cfg(unix)]
#[test]
fn lock_blocks_save() {
    let d = TempDir::new().unwrap();
    let a = put(d.path(), "a.org", b"* A\n");
    let lock = d.path().join(".#a.org");
    std::os::unix::fs::symlink("user@host.4242:1700000000", &lock).unwrap(); // gate: allowed
    let e = Expect::File(load(&a).unwrap().disk);
    let r = save(&req(&a, "* B\n", &e));
    assert!(matches!(r, Err(SaveError::Locked(_))), "{r:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* A\n");
    assert_eq!(fs::read_link(&lock).unwrap(), PathBuf::from("user@host.4242:1700000000"));
}

#[test]
fn ignore_lock_saves_through_check() {
    let d = TempDir::new().unwrap();
    let a = put(d.path(), "a.org", b"* A\n");
    put(d.path(), ".#a.org", b"user@host.1:2");
    let e = Expect::File(load(&a).unwrap().disk);
    let mut r = req(&a, "* B\n", &e);
    r.ignore_lock = true;
    save(&r).unwrap();
    assert_eq!(fs::read(&a).unwrap(), b"* B\n");
    // Disk changed behind the buffer: the hash check still fires.
    put(d.path(), "a.org", b"* C changed\n");
    let r2 = save(&r);
    assert!(matches!(r2, Err(SaveError::Conflict(OnDisk::Changed(_)))), "{r2:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* C changed\n");
}

#[test]
fn lossy_beats_lock() {
    let d = TempDir::new().unwrap();
    let a = put(d.path(), "a.org", b"* A\n");
    put(d.path(), ".#a.org", b"user@host.1:2");
    let e = Expect::File(load(&a).unwrap().disk);
    let mut r = req(&a, "* B\n", &e);
    r.lossy = true;
    assert_eq!(save(&r), Err(SaveError::Lossy));
}

#[test]
fn quick_check_uses_stat() {
    let d = TempDir::new().unwrap();
    let a = put(d.path(), "a.org", b"* A\n");
    let known = Expect::File(load(&a).unwrap().disk);
    let mtime = fs::metadata(&a).unwrap().modified().unwrap();
    fs::write(&a, b"* B\n").unwrap(); // gate: allowed
    let f = fs::OpenOptions::new().write(true).open(&a).unwrap(); // gate: allowed
    f.set_modified(mtime).unwrap(); // gate: allowed
    drop(f);
    assert_eq!(quick_check(&a, &known).unwrap(), OnDisk::Same);
    assert!(matches!(verify(&a, &known).unwrap(), OnDisk::Changed(_)));
}

#[test]
fn decide_table() {
    let l = Loaded {
        text: "x".into(),
        lossy: false,
        disk: Disk { len: 1, mtime: None, hash: hash(b"x") },
    };
    for dirty in [false, true] {
        assert_eq!(decide(OnDisk::Same, dirty), External::Ignore);
        assert_eq!(decide(OnDisk::Missing, dirty), External::Conflict(OnDisk::Missing));
    }
    assert_eq!(decide(OnDisk::Changed(l.clone()), false), External::Reload(l.clone()));
    assert_eq!(decide(OnDisk::Changed(l.clone()), true), External::Conflict(OnDisk::Changed(l)));
}
