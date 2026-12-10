use org_index::watch::Watcher;
use std::path::Path;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

#[test]
fn watcher_reports_a_write_and_filters_ignored_names() {
    let dir = tempfile::tempdir().unwrap();
    let (_w, rx) = Watcher::start(dir.path()).unwrap();
    std::fs::write(dir.path().join(".#a.org"), "x").unwrap(); // gate: allowed
    std::fs::write(dir.path().join("a.org"), "* A\n").unwrap(); // gate: allowed
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), Path::new("a.org"));
    // nothing else (in particular never ".#a.org") arrives afterwards
    loop {
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(p) => assert_eq!(p, Path::new("a.org"), "unexpected path {p:?}"),
            Err(RecvTimeoutError::Timeout) => break,
            Err(e) => panic!("{e:?}"),
        }
    }
}

#[test]
fn watcher_reports_files_in_subdirectories() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("sub")).unwrap(); // gate: allowed
    let (_w, rx) = Watcher::start(dir.path()).unwrap();
    std::fs::write(dir.path().join("sub/b.org"), "* B\n").unwrap(); // gate: allowed
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), Path::new("sub/b.org"));
}

#[test]
fn dropping_the_watcher_closes_the_channel() {
    let dir = tempfile::tempdir().unwrap();
    let (w, rx) = Watcher::start(dir.path()).unwrap();
    drop(w);
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(5)),
        Err(RecvTimeoutError::Disconnected)
    ));
}
