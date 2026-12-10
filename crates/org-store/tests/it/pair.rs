use org_store::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

fn put(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    fs::create_dir_all(dir).unwrap(); // gate: allowed
    let p = dir.join(name);
    fs::write(&p, bytes).unwrap(); // gate: allowed
    p
}
fn req<'a>(path: &'a Path, text: &'a str, expect: &'a Expect) -> SaveRequest<'a> {
    SaveRequest { path, text, expect, lossy: false, ignore_lock: false }
}
fn loaded(p: &Path) -> Expect {
    Expect::File(load(p).unwrap().disk)
}

#[test]
fn pair_writes_both() {
    let d = TempDir::new().unwrap();
    let a = put(&d.path().join("one"), "a.org", b"* A\n");
    let b = put(&d.path().join("two"), "b.org", b"* B\n");
    let (ea, eb) = (loaded(&a), loaded(&b));
    let r = save_pair(&req(&a, "* A2\n", &ea), &req(&b, "* B2\n", &eb));
    assert!(matches!(r, PairResult::Both(_, _)), "{r:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* A2\n");
    assert_eq!(fs::read(&b).unwrap(), b"* B2\n");
}

#[cfg(unix)]
#[test]
fn pair_preflight_refuses_locked_second() {
    let d = TempDir::new().unwrap();
    let a = put(&d.path().join("one"), "a.org", b"* A\n");
    let b = put(&d.path().join("two"), "b.org", b"* B\n");
    std::os::unix::fs::symlink("user@host.1:2", d.path().join("two/.#b.org")).unwrap(); // gate: allowed
    let (ea, eb) = (loaded(&a), loaded(&b));
    let mtime = fs::metadata(&a).unwrap().modified().unwrap();
    let r = save_pair(&req(&a, "* A2\n", &ea), &req(&b, "* B2\n", &eb));
    assert!(matches!(r, PairResult::Neither { side: Side::Second, error: SaveError::Locked(_) }), "{r:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* A\n");
    assert_eq!(fs::metadata(&a).unwrap().modified().unwrap(), mtime);
    assert_eq!(fs::read(&b).unwrap(), b"* B\n");
}

#[test]
fn pair_preflight_refuses_conflicted_second() {
    let d = TempDir::new().unwrap();
    let a = put(&d.path().join("one"), "a.org", b"* A\n");
    let b = put(&d.path().join("two"), "b.org", b"* B\n");
    let (ea, eb) = (loaded(&a), loaded(&b));
    fs::write(&b, b"* B changed\n").unwrap(); // gate: allowed
    let r = save_pair(&req(&a, "* A2\n", &ea), &req(&b, "* B2\n", &eb));
    assert!(matches!(r, PairResult::Neither { side: Side::Second, error: SaveError::Conflict(_) }), "{r:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* A\n");
    assert_eq!(fs::read(&b).unwrap(), b"* B changed\n");
}

#[test]
fn pair_first_conflict_writes_nothing() {
    let d = TempDir::new().unwrap();
    let a = put(&d.path().join("one"), "a.org", b"* A\n");
    let b = put(&d.path().join("two"), "b.org", b"* B\n");
    let (ea, eb) = (loaded(&a), loaded(&b));
    fs::write(&a, b"* A changed\n").unwrap(); // gate: allowed
    let r = save_pair(&req(&a, "* A2\n", &ea), &req(&b, "* B2\n", &eb));
    assert!(matches!(r, PairResult::Neither { side: Side::First, error: SaveError::Conflict(_) }), "{r:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* A changed\n");
    assert_eq!(fs::read(&b).unwrap(), b"* B\n");
}

#[cfg(unix)]
#[test]
fn pair_second_fails_after_first_written() {
    use std::os::unix::fs::PermissionsExt;
    let d = TempDir::new().unwrap();
    let a = put(&d.path().join("one"), "a.org", b"* A\n");
    let b = put(&d.path().join("two"), "b.org", b"* B\n");
    let (ea, eb) = (loaded(&a), loaded(&b));
    let dir2 = d.path().join("two");
    fs::set_permissions(&dir2, fs::Permissions::from_mode(0o555)).unwrap(); // gate: allowed
    let r = save_pair(&req(&a, "* A2\n", &ea), &req(&b, "* B2\n", &eb));
    fs::set_permissions(&dir2, fs::Permissions::from_mode(0o755)).unwrap(); // gate: allowed
    match r {
        PairResult::FirstOnly { first, error: SaveError::Io(_) } => {
            assert_eq!(first.hash, hash(b"* A2\n"));
        }
        // running as root ignores directory modes
        PairResult::Both(..) if unsafe_is_root() => return,
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read(&a).unwrap(), b"* A2\n");
    assert_eq!(fs::read(&b).unwrap(), b"* B\n");
}

#[cfg(unix)]
fn unsafe_is_root() -> bool {
    std::env::var("USER").as_deref() == Ok("root")
}

#[test]
fn pair_refuses_lossy_and_protected() {
    let d = TempDir::new().unwrap();
    let a = put(&d.path().join("one"), "a.org", b"* A\n");
    let b = put(&d.path().join("two"), "b.org", b"* B\n");
    let (ea, eb) = (loaded(&a), loaded(&b));
    let mut lossy_b = req(&b, "* B2\n", &eb);
    lossy_b.lossy = true;
    let r = save_pair(&req(&a, "* A2\n", &ea), &lossy_b);
    assert!(matches!(r, PairResult::Neither { side: Side::Second, error: SaveError::Lossy }), "{r:?}");
    let mut lossy_a = req(&a, "* A2\n", &ea);
    lossy_a.lossy = true;
    let r = save_pair(&lossy_a, &req(&b, "* B2\n", &eb));
    assert!(matches!(r, PairResult::Neither { side: Side::First, error: SaveError::Lossy }), "{r:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* A\n");
    assert_eq!(fs::read(&b).unwrap(), b"* B\n");

    let prot_s = format!("{}/org/.emacsnext-guard-test/x.org", std::env::var("HOME").unwrap());
    let prot = Path::new(&prot_s);
    let absent = Expect::Absent;
    let r = save_pair(&req(&a, "* A2\n", &ea), &req(prot, "* X\n", &absent));
    assert!(matches!(r, PairResult::Neither { side: Side::Second, error: SaveError::Protected(_) }), "{r:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* A\n");
    assert!(!prot.parent().unwrap().exists());
}
