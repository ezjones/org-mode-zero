use crate::entry::is_indexed_path;
use notify::{EventKind, RecursiveMode, Watcher as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// Events for the same path closer together than this collapse into one.
const DEBOUNCE: Duration = Duration::from_millis(100);

/// Recursive file watcher over an index root. A hint only: the focus and
/// before-write checks are the guarantee. Dropping it stops the watch and
/// closes the receiver.
#[derive(Debug)]
pub struct Watcher {
    _inner: notify::RecommendedWatcher,
}

impl Watcher {
    /// Starts watching `root`; the receiver yields root-relative indexed paths.
    pub fn start(root: &Path) -> notify::Result<(Watcher, Receiver<PathBuf>)> {
        let (tx, rx) = channel();
        let base = root.to_path_buf();
        let mut last: Option<(PathBuf, Instant)> = None;
        let mut inner = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(ev) = res else { return };
            if matches!(ev.kind, EventKind::Access(_)) {
                return;
            }
            for p in ev.paths {
                let Ok(rel) = p.strip_prefix(&base) else { continue };
                if !is_indexed_path(rel) {
                    continue;
                }
                let now = Instant::now();
                if let Some((lp, t)) = &last {
                    if lp == rel && now.duration_since(*t) < DEBOUNCE {
                        continue;
                    }
                }
                last = Some((rel.to_path_buf(), now));
                let _ = tx.send(rel.to_path_buf()); // receiver may be gone
            }
        })?;
        inner.watch(root, RecursiveMode::Recursive)?;
        Ok((Watcher { _inner: inner }, rx))
    }
}
