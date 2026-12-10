//! Pure-function tests of the refusal guard. They call the check functions directly on paths that do
//! not exist; nothing is written or created.
use en_cli::fixtures_gen::check_out_dir;
use en_cli::index::check_cache_dir;
use std::path::Path;

/// The first existing `/mnt/c/Users/<name>/Documents/org`, as the `<name>` it belongs to.
fn windows_user() -> Option<String> {
    let users = std::fs::read_dir("/mnt/c/Users").ok()?;
    users
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .find(|n| Path::new("/mnt/c/Users").join(n).join("Documents/org").is_dir())
}

fn home() -> String {
    std::env::var("HOME").unwrap().trim_end_matches('/').to_string()
}

fn bad() -> Vec<String> {
    let h = home();
    let hb = h.replace('/', "\\");
    let mut v = vec![
        format!("{h}/org/zz-probe"),
        format!("\\\\wsl.localhost\\Distro{hb}\\org\\zz-probe"),
        format!("\\\\wsl$\\Distro{hb}\\org"),
        format!("//wsl.localhost/Distro{h}/org/zz-probe"),
        format!("\\\\?\\UNC\\wsl.localhost\\Distro{hb}\\org\\x"),
        format!("\\\\?\\UNC\\wsl$\\Distro{hb}\\org"),
    ];
    if let Some(u) = windows_user() {
        let lu = u.to_lowercase();
        let uu = u.to_uppercase();
        v.extend([
            format!("/mnt/c/Users/{u}/Documents/org/zz-probe"),
            format!("/mnt/c/users/{lu}/documents/org/zz-probe"),
            format!("/mnt/c/Users/{u}/Documents/ORG/zz-probe"),
            format!("/MNT/c/Users/{u}/Documents/org"),
            format!("/mnt/C/USERS/{uu}/DOCUMENTS/ORG/a/b"),
            format!("C:\\Users\\{u}\\Documents\\org\\zz-probe"),
            format!("c:\\users\\{lu}\\documents\\ORG"),
            format!("C:/Users/{u}/Documents/org/zz-probe"),
            format!("/mnt/c/Users/{u}/Documents/org/../org/zz-probe"),
            format!("\\\\?\\C:\\Users\\{u}\\Documents\\org\\x"),
            format!("//?/c:/users/{lu}/documents/org/x"),
        ]);
    }
    v
}

fn good() -> Vec<String> {
    let h = home();
    let mut v = vec![
        format!("{h}/orgs/zz-probe"),
        "/tmp/en-cli-protected-test/zz-probe".to_string(),
        format!("\\\\wsl.localhost\\Distro{}\\other", h.replace('/', "\\")),
    ];
    if let Some(u) = windows_user() {
        v.push(format!("/mnt/c/Users/{u}/Documents/org-other/zz-probe"));
        v.push(format!("/mnt/c/Users/{u}/Documents/zz-probe"));
    }
    v
}

#[test]
fn cache_dir_refuses_protected_spellings() {
    let root = Path::new("/tmp/en-cli-protected-root");
    for b in &bad() {
        assert!(check_cache_dir(Path::new(b), root).is_err(), "{b}");
    }
}

#[test]
fn out_dir_refuses_protected_spellings() {
    for b in &bad() {
        assert!(check_out_dir(Path::new(b)).is_err(), "{b}");
    }
}

#[test]
fn cache_dir_refuses_root_case_insensitively_under_mnt() {
    let root = Path::new("/mnt/d/Notes/Org");
    assert!(check_cache_dir(Path::new("/mnt/d/notes/org/c"), root).is_err());
    assert!(check_cache_dir(Path::new("D:\\NOTES\\org\\c"), root).is_err());
    assert!(check_cache_dir(Path::new("/mnt/d/notes/other/c"), root).is_ok());
}

#[test]
fn unprotected_paths_are_allowed() {
    let root = Path::new("/tmp/en-cli-protected-root");
    for g in &good() {
        assert!(check_cache_dir(Path::new(g), root).is_ok(), "{g}");
        assert!(check_out_dir(Path::new(g)).is_ok(), "{g}");
    }
}

#[test]
fn relative_roots_do_not_protect_everything() {
    let cache = Path::new("/tmp/en-cli-protected-test/cache");
    for r in [".", "./", "..", "notes"] {
        assert!(check_cache_dir(cache, Path::new(r)).is_ok(), "root {r}");
    }
    // A relative cache dir is judged by its absolute form, not keyed as if rooted at `/`.
    assert!(check_cache_dir(Path::new("."), Path::new("/tmp/en-cli-protected-root")).is_ok());
}
