//! Path completion helpers for find-file and open-folder (plan 3, Task 13b). Pure; reads directories, never writes.
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The path `input` names: a leading `~/` is `home`; a later `//` restarts at `/` and a later `/~/` restarts
/// at `home` (the text before is shadowed, as in vertico-directory).
pub fn expand(input: &str, home: &Path) -> PathBuf {
    // (index of the last restart, the path it restarts at, the rest after it)
    let mut best: Option<(usize, bool, &str)> = None;
    if input == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = input.strip_prefix("~/") {
        best = Some((0, true, rest));
    }
    if let Some(i) = input.rfind("//")
        && best.is_none_or(|b| i >= b.0)
    {
        // `//` may be longer than two slashes; restart at the last one.
        best = Some((i, false, &input[i + 1..]));
    }
    if let Some(i) = input.rfind("/~/")
        && best.is_none_or(|b| i >= b.0)
    {
        best = Some((i, true, &input[i + 3..]));
    }
    match best {
        Some((_, true, rest)) => home.join(rest),
        Some((_, false, rest)) => PathBuf::from(rest),
        None => PathBuf::from(input),
    }
}

/// `("~/org/", "no")` for `"~/org/no"`; the directory part ends with `/` (empty when there is no slash).
pub fn split_dir(input: &str) -> (&str, &str) {
    match input.rfind('/') {
        Some(i) => (&input[..=i], &input[i + 1..]),
        None => ("", input),
    }
}

/// The input with its last directory component removed: `"~/org/notes/"` becomes `"~/org/"`. `None` when
/// the input does not end in `/` or is just `~/` or `/`.
pub fn delete_component(input: &str) -> Option<String> {
    let body = input.strip_suffix('/')?;
    if body.is_empty() || body == "~" {
        return None;
    }
    let cut = body.rfind('/')?;
    Some(input[..=cut].to_string())
}

/// The entries of `dir`: (name with a trailing `/` for folders, size of a file, modified time). Dot-files
/// last, folders before files, then by name. Unreadable directories list nothing.
pub fn list_dir(dir: &Path, folders_only: bool) -> Vec<(String, Option<u64>, Option<SystemTime>)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<(String, bool, Option<u64>, Option<SystemTime>)> = Vec::new();
    for e in rd.flatten() {
        let Ok(meta) = std::fs::metadata(e.path()) else { continue };
        let is_dir = meta.is_dir();
        if folders_only && !is_dir {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        out.push((name, is_dir, (!is_dir).then(|| meta.len()), meta.modified().ok()));
    }
    out.sort_by(|a, b| {
        (a.0.starts_with('.'), !a.1, &a.0).cmp(&(b.0.starts_with('.'), !b.1, &b.0))
    });
    out.into_iter()
        .map(|(n, d, s, m)| (if d { format!("{n}/") } else { n }, s, m))
        .collect()
}
