use std::process::Command;

fn en(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_orgsidian-cli")).args(args).output().unwrap()
}

fn tree() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.org"), "* A\n").unwrap(); // gate: allowed
    d
}

#[test]
fn index_prints_counts_and_second_run_is_cached() {
    let root = tree();
    let cache = tempfile::tempdir().unwrap();
    let args = ["index", root.path().to_str().unwrap(), "--cache-dir", cache.path().to_str().unwrap()];
    let o1 = en(&args);
    let s1 = String::from_utf8_lossy(&o1.stdout).to_string();
    assert!(o1.status.success(), "{o1:?}");
    assert!(s1.starts_with("files 1 parsed 1 cached 0 in "), "{s1}");
    let s2 = String::from_utf8_lossy(&en(&args).stdout).to_string();
    assert!(s2.starts_with("files 1 parsed 0 cached 1 in "), "{s2}");
}

#[test]
fn index_no_cache_writes_nothing() {
    let root = tree();
    let o = en(&["index", root.path().to_str().unwrap(), "--no-cache"]);
    assert!(o.status.success(), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stdout).contains("cached 0"));
}

/// Every existing `/mnt/c/Users/*/Documents/org`.
fn windows_orgs() -> Vec<String> {
    let Ok(users) = std::fs::read_dir("/mnt/c/Users") else { return Vec::new() };
    users
        .flatten()
        .map(|e| e.path().join("Documents/org"))
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn index_refuses_cache_dir_inside_root_or_org_folders() {
    let root = tree();
    let inside = root.path().join("cache");
    let home = std::env::var("HOME").unwrap();
    for bad in [
        inside.to_string_lossy().to_string(),
        root.path().to_string_lossy().to_string(),
        format!("{home}/org/.cache-test"),
    ]
    .into_iter()
    .chain(windows_orgs().into_iter().map(|o| format!("{o}/.cache-test")))
    {
        let o = en(&["index", root.path().to_str().unwrap(), "--cache-dir", &bad]);
        assert_eq!(o.status.code(), Some(2), "{bad}");
        assert!(String::from_utf8_lossy(&o.stderr).contains("refusing"), "{bad}: {o:?}");
    }
    assert!(!inside.exists());
}
