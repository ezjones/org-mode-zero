//! The protected org folders are computed at run time: `<home>/org` plus every existing
//! `<mnt>/<drive>/Users/<name>/Documents/org`.
use org_index::protect::protected_roots_from;
use std::fs;
use std::path::Path;

#[test]
fn roots_are_home_org_plus_existing_windows_org_folders() {
    let mnt = tempfile::tempdir().unwrap();
    let org = mnt.path().join("c/Users/someone/Documents/org");
    fs::create_dir_all(&org).unwrap(); // gate: allowed
    fs::create_dir_all(mnt.path().join("d/Users/other/Documents")).unwrap(); // gate: allowed
    let roots = protected_roots_from(Some(Path::new("/home/user")), mnt.path());
    assert_eq!(roots, vec![Path::new("/home/user/org").to_path_buf(), org]);
}

#[test]
fn missing_mnt_and_home_give_no_roots() {
    assert!(protected_roots_from(None, Path::new("/nonexistent-mnt-for-test")).is_empty());
}

#[test]
fn wsl_home_org_is_refused_for_any_user_and_home() {
    for p in [
        "/home/someone/org",
        "/home/someone/org/x",
        r"\\wsl.localhost\Distro\home\someone\org\x",
        r"\\wsl$\Distro\home\someone\org\x",
    ] {
        assert!(org_index::protect::check_not_protected(Path::new(p), &[]).is_err(), "{p}");
    }
    for p in ["/home/someone/org-notes/x", "/home/someone/orgx", "/home/someone/sub/org/x", "/home/a/b/org/x"] {
        assert!(org_index::protect::check_not_protected(Path::new(p), &[]).is_ok(), "{p}");
    }
}
