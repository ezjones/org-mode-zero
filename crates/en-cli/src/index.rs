use org_core::Defaults;
use org_index::{Index, IndexOptions};
use std::path::{Path, PathBuf};

fn usage() -> String {
    "usage: en-cli index <dir> [--cache-dir D] [--no-cache]".into()
}

pub fn run(args: &[String]) -> Result<(), String> {
    let mut dir: Option<PathBuf> = None;
    let mut cache_dir: Option<PathBuf> = None;
    let mut no_cache = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--no-cache" => no_cache = true,
            "--cache-dir" => cache_dir = Some(PathBuf::from(it.next().ok_or_else(usage)?)),
            s if s.starts_with("--") => return Err(usage()),
            _ if dir.is_none() => dir = Some(PathBuf::from(a)),
            _ => return Err(usage()),
        }
    }
    let root = dir.ok_or_else(usage)?;
    if no_cache && cache_dir.is_some() {
        return Err(usage());
    }
    let cache_dir = if no_cache {
        None
    } else {
        let d = match cache_dir {
            Some(d) => d,
            None => dirs::data_local_dir().ok_or("no app data dir; pass --cache-dir or --no-cache")?.join("orgsidian"),
        };
        check_cache_dir(&d, &root)?;
        Some(d)
    };
    let opts = IndexOptions { root, cache_dir, defaults: Defaults::default(), plain_stamps: false };
    let (idx, s) = Index::open(&opts).map_err(|e| format!("{}: {e}", opts.root.display()))?;
    if let Err(e) = idx.save_cache() {
        eprintln!("en-cli: cache not saved: {e}");
    }
    println!("files {} parsed {} cached {} in {} ms", s.files, s.parsed, s.from_cache, s.elapsed.as_millis());
    Ok(())
}

/// Refuse a cache dir inside (or equal to) the user's org folders or the indexed root.
pub fn check_cache_dir(cache: &Path, root: &Path) -> Result<(), String> {
    org_index::protect::check_not_protected(cache, &[root])
        .map_err(|p| format!("refusing to write cache inside {p}"))?;
    Ok(())
}
