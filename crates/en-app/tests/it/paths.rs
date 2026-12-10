use en_app::paths::{delete_component, expand, list_dir, split_dir};
use std::path::{Path, PathBuf};

#[test]
fn expand_cases() {
    let h = Path::new("/h");
    assert_eq!(expand("~/org/a.org", h), PathBuf::from("/h/org/a.org"));
    assert_eq!(expand("/x/~/y", h), PathBuf::from("/h/y"));
    assert_eq!(expand("/x//etc/", h), PathBuf::from("/etc/"));
    assert_eq!(expand("/plain/x", h), PathBuf::from("/plain/x"));
}

#[test]
fn split_dir_cases() {
    assert_eq!(split_dir("~/org/no"), ("~/org/", "no"));
    assert_eq!(split_dir("/a/"), ("/a/", ""));
    assert_eq!(split_dir("abc"), ("", "abc"));
}

#[test]
fn delete_component_cases() {
    assert_eq!(delete_component("~/org/notes/"), Some("~/org/".to_string()));
    assert_eq!(delete_component("/a/"), Some("/".to_string()));
    assert_eq!(delete_component("~/org/no"), None);
    assert_eq!(delete_component("~/"), None);
    assert_eq!(delete_component("/"), None);
}

#[test]
fn list_dir_orders_and_sizes() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("a")).unwrap(); // gate: allowed
    std::fs::write(d.path().join("b.org"), "xyz").unwrap(); // gate: allowed
    std::fs::write(d.path().join(".hidden"), "").unwrap(); // gate: allowed
    let l = list_dir(d.path(), false);
    let names: Vec<&str> = l.iter().map(|e| e.0.as_str()).collect();
    assert_eq!(names, ["a/", "b.org", ".hidden"]);
    assert_eq!(l[0].1, None);
    assert_eq!(l[1].1, Some(3));
    let f = list_dir(d.path(), true);
    assert_eq!(f.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), ["a/"]);
}
