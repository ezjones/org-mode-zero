use org_store::*;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn put(dir: &TempDir, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let p = dir.path().join(name);
    fs::write(&p, bytes).unwrap(); // gate: allowed
    p
}
fn req<'a>(path: &'a Path, text: &'a str, expect: &'a Expect) -> SaveRequest<'a> {
    SaveRequest { path, text, expect, lossy: false, ignore_lock: false }
}

#[test]
fn load_reads_bytes_and_hash() {
    let d = TempDir::new().unwrap();
    let bytes = b"* A\r\nx\r\n";
    let p = put(&d, "a.org", bytes);
    let l = load(&p).unwrap();
    assert_eq!(l.text, "* A\r\nx\r\n");
    assert!(!l.lossy);
    assert_eq!(l.disk.hash, hash(bytes));
    assert_eq!(l.disk.len, 8); // the plan said 9; the text is 8 bytes
}

#[test]
fn load_lossy_marks_non_utf8() {
    let d = TempDir::new().unwrap();
    let p = put(&d, "a.org", b"* A\n\xff\n");
    let l = load(&p).unwrap();
    assert!(l.lossy);
    assert_eq!(l.text, "* A\n\u{FFFD}\n");
}

#[test]
fn save_round_trip_identical_bytes() {
    let d = TempDir::new().unwrap();
    let bytes = "\u{FEFF}* A\r\nbody\r\n".as_bytes();
    let p = put(&d, "a.org", bytes);
    let l = load(&p).unwrap();
    let e = Expect::File(l.disk.clone());
    let disk = save(&req(&p, &l.text, &e)).unwrap();
    assert_eq!(fs::read(&p).unwrap(), bytes);
    assert_eq!(disk, load(&p).unwrap().disk);
}

#[test]
fn save_writes_new_text() {
    let d = TempDir::new().unwrap();
    let p = put(&d, "a.org", b"* A\n");
    let e = Expect::File(load(&p).unwrap().disk);
    save(&req(&p, "* B\n", &e)).unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"* B\n");
}

#[test]
fn save_detects_conflict() {
    let d = TempDir::new().unwrap();
    let p = put(&d, "a.org", b"* A\n");
    let e = Expect::File(load(&p).unwrap().disk);
    fs::write(&p, "* THEIRS\n").unwrap(); // gate: allowed
    match save(&req(&p, "* MINE\n", &e)) {
        Err(SaveError::Conflict(OnDisk::Changed(l))) => assert_eq!(l.text, "* THEIRS\n"),
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read(&p).unwrap(), b"* THEIRS\n");
}

#[test]
fn save_detects_missing() {
    let d = TempDir::new().unwrap();
    let p = put(&d, "a.org", b"* A\n");
    let e = Expect::File(load(&p).unwrap().disk);
    fs::remove_file(&p).unwrap(); // gate: allowed
    assert_eq!(save(&req(&p, "* MINE\n", &e)), Err(SaveError::Conflict(OnDisk::Missing)));
    assert!(!p.exists());
}

#[test]
fn save_absent_creates() {
    let d = TempDir::new().unwrap();
    let p = d.path().join("new.org");
    save(&req(&p, "* N\n", &Expect::Absent)).unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"* N\n");
    assert!(matches!(save(&req(&p, "* M\n", &Expect::Absent)), Err(SaveError::Conflict(OnDisk::Changed(_)))));
    assert_eq!(fs::read(&p).unwrap(), b"* N\n");
}

#[test]
fn save_refuses_lossy() {
    let d = TempDir::new().unwrap();
    let p = put(&d, "a.org", b"* A\n\xff\n");
    let before = fs::metadata(&p).unwrap().modified().unwrap();
    let l = load(&p).unwrap();
    let e = Expect::File(l.disk.clone());
    let r = SaveRequest { path: &p, text: &l.text, expect: &e, lossy: true, ignore_lock: false };
    assert_eq!(save(&r), Err(SaveError::Lossy));
    assert_eq!(fs::read(&p).unwrap(), b"* A\n\xff\n");
    assert_eq!(fs::metadata(&p).unwrap().modified().unwrap(), before);
}

#[test]
fn no_temp_left() {
    let d = TempDir::new().unwrap();
    let p = put(&d, "a.org", b"* A\n");
    let e = Expect::File(load(&p).unwrap().disk);
    save(&req(&p, "* B\n", &e)).unwrap();
    let n = fs::read_dir(d.path()).unwrap().count();
    assert_eq!(n, 1);
}

#[cfg(unix)]
#[test]
fn keeps_symlink_and_mode() {
    use std::os::unix::fs::PermissionsExt;
    let d = TempDir::new().unwrap();
    let real = put(&d, "real.org", b"* A\n");
    let link = d.path().join("link.org");
    std::os::unix::fs::symlink(&real, &link).unwrap(); // gate: allowed
    fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap(); // gate: allowed
    let e = Expect::File(load(&link).unwrap().disk);
    save(&req(&link, "* B\n", &e)).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink()); // gate: allowed
    assert_eq!(fs::read(&real).unwrap(), b"* B\n");
    assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn guard_refuses_protected_paths() {
    assert_eq!(std::env::var("EMACSNEXT_WRITE_GUARD").as_deref(), Ok("1"));
    let mut probes = vec![format!("{}/org/.emacsnext-guard-test/x.org", std::env::var("HOME").unwrap())];
    if let Ok(users) = fs::read_dir("/mnt/c/Users") {
        for u in users.flatten() {
            let org = u.path().join("Documents/org");
            if org.is_dir() {
                probes.push(format!("{}/.emacsnext-guard-test/x.org", org.display()));
            }
        }
    }
    for p in &probes {
        let path = Path::new(p);
        assert!(matches!(save(&req(path, "x\n", &Expect::Absent)), Err(SaveError::Protected(_))), "{p}");
        assert!(!path.parent().unwrap().exists());
    }
}

#[test]
fn absent_save_never_replaces() {
    let d = TempDir::new().unwrap();
    let names = || {
        let mut v: Vec<String> =
            fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    };
    let there = put(&d, "there.org", b"* THEIRS\n");
    assert!(matches!(save(&req(&there, "* MINE\n", &Expect::Absent)), Err(SaveError::Conflict(_))));
    assert_eq!(fs::read(&there).unwrap(), b"* THEIRS\n");

    let new = d.path().join("new.org");
    save(&req(&new, "* MINE\n", &Expect::Absent)).unwrap();
    assert_eq!(fs::read(&new).unwrap(), b"* MINE\n");
    assert_eq!(names(), ["new.org", "there.org"], "no temp left");

    #[cfg(unix)]
    {
        let (link, gone) = (d.path().join("link.org"), d.path().join("gone.org"));
        std::os::unix::fs::symlink(&gone, &link).unwrap(); // gate: allowed
        assert_eq!(
            save(&req(&link, "* MINE\n", &Expect::Absent)),
            Err(SaveError::Io("link.org is a link to a missing file; nothing was written".into()))
        );
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink()); // gate: allowed
        assert_eq!(fs::read_link(&link).unwrap(), gone);
        assert_eq!(names(), ["link.org", "new.org", "there.org"], "nothing written, no temp left");
    }
}
