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

#[test]
fn moves_into_subfolder() {
    let d = TempDir::new().unwrap();
    let root = d.path().canonicalize().unwrap();
    let a = put(&root, "a.org", b"* A\r\n\xff");
    fs::create_dir_all(root.join("sub")).unwrap(); // gate: allowed
    let r = move_file(&a, &root.join("sub"), &root);
    assert_eq!(r, Ok(root.join("sub").join("a.org")));
    assert_eq!(fs::read(root.join("sub/a.org")).unwrap(), b"* A\r\n\xff");
    assert!(!a.exists());
}

#[test]
fn refuses_existing() {
    let d = TempDir::new().unwrap();
    let root = d.path().canonicalize().unwrap();
    let a = put(&root, "a.org", b"* A\n");
    let there = put(&root.join("sub"), "a.org", b"* There\n");
    let r = move_file(&a, &root.join("sub"), &root);
    assert!(matches!(r, Err(MoveError::Exists(_))), "{r:?}");
    assert_eq!(fs::read(&a).unwrap(), b"* A\n");
    assert_eq!(fs::read(&there).unwrap(), b"* There\n");
}

#[cfg(unix)]
#[test]
fn refuses_locked() {
    let d = TempDir::new().unwrap();
    let root = d.path().canonicalize().unwrap();
    let a = put(&root, "a.org", b"* A\n");
    fs::create_dir_all(root.join("sub")).unwrap(); // gate: allowed
    let lock = root.join(".#a.org");
    std::os::unix::fs::symlink("someone@host.123:456", &lock).unwrap(); // gate: allowed
    let r = move_file(&a, &root.join("sub"), &root);
    assert!(matches!(r, Err(MoveError::Locked(_))), "{r:?}");
    assert!(a.exists());
    assert!(!root.join("sub/a.org").exists());
    assert_eq!(fs::read_link(&lock).unwrap(), Path::new("someone@host.123:456"));
}

#[test]
fn refuses_outside_root() {
    let d = TempDir::new().unwrap();
    let e = TempDir::new().unwrap();
    let root = d.path().canonicalize().unwrap();
    let other = e.path().canonicalize().unwrap();
    let a = put(&root, "a.org", b"* A\n");
    fs::create_dir_all(root.join("sub")).unwrap(); // gate: allowed
    assert_eq!(move_file(&a, &other, &root), Err(MoveError::OutsideRoot));
    let b = put(&other, "b.org", b"* B\n");
    assert_eq!(move_file(&b, &root.join("sub"), &root), Err(MoveError::OutsideRoot));
    assert!(a.exists() && b.exists());
}

#[test]
fn refuses_missing_and_not_a_dir() {
    let d = TempDir::new().unwrap();
    let root = d.path().canonicalize().unwrap();
    let a = put(&root, "a.org", b"* A\n");
    let plain = put(&root, "plain.txt", b"x");
    fs::create_dir_all(root.join("sub")).unwrap(); // gate: allowed
    assert_eq!(move_file(&root.join("gone.org"), &root.join("sub"), &root), Err(MoveError::NotFound));
    assert_eq!(move_file(&a, &plain, &root), Err(MoveError::OutsideRoot));
    assert_eq!(move_file(&a, &root.join("nodir"), &root), Err(MoveError::OutsideRoot));
    assert!(a.exists());
}

#[test]
fn guard_refuses_protected() {
    assert_eq!(std::env::var("EMACSNEXT_WRITE_GUARD").as_deref(), Ok("1"));
    let d = TempDir::new().unwrap();
    let root = d.path().canonicalize().unwrap();
    let a = put(&root, "a.org", b"* A\n");
    let prot_s = format!("{}/org/.emacsnext-guard-test", std::env::var("HOME").unwrap());
    let prot = Path::new(&prot_s);
    let r = move_file(&a, prot, &root);
    assert!(matches!(r, Err(MoveError::Protected(_))), "{r:?}");
    assert!(a.exists());
    assert!(!prot.exists());
}

#[cfg(target_os = "linux")]
#[test]
fn move_across_devices_refused() {
    use std::os::unix::fs::MetadataExt;
    let (Ok(shm), Ok(tmp)) = (TempDir::new_in("/dev/shm"), TempDir::new()) else {
        println!("skipped: no /dev/shm");
        return;
    };
    let (shm, tmp) = (shm.path().canonicalize().unwrap(), tmp.path().canonicalize().unwrap());
    if fs::metadata(&shm).unwrap().dev() == fs::metadata(&tmp).unwrap().dev() {
        println!("skipped: same device");
        return;
    }
    let a = put(&shm, "a.org", b"* A\n");
    let r = move_file(&a, &tmp, Path::new("/"));
    assert_eq!(r, Err(MoveError::OtherVolume));
    assert_eq!(fs::read(&a).unwrap(), b"* A\n");
    assert!(!tmp.join("a.org").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn symlinked_file_moves_the_link() {
    let d = TempDir::new().unwrap();
    let root = d.path().canonicalize().unwrap();
    let real = put(&root, "real.org", b"* Real\n");
    let link = root.join("link.org");
    std::os::unix::fs::symlink(&real, &link).unwrap(); // gate: allowed
    fs::create_dir_all(root.join("sub")).unwrap(); // gate: allowed
    let r = move_file(&link, &root.join("sub"), &root).unwrap();
    assert_eq!(r, root.join("sub/link.org"));
    assert!(fs::symlink_metadata(&r).unwrap().file_type().is_symlink()); // gate: allowed (read only)
    assert_eq!(fs::read_link(&r).unwrap(), real);
    assert_eq!(fs::read(&real).unwrap(), b"* Real\n");
    assert!(fs::symlink_metadata(&link).is_err());
}
