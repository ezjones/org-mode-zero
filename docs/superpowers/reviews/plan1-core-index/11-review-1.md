APPROVED

# Review: Plan 1 Task 10a (index cache and refresh), `git diff 3f8ef64 HEAD`

Bar: blocking = breaks behaviour or tests, can lose/corrupt user data, writes outside the allowed
places, writes into `~/org` / the Windows org folder, or panics on a corrupt/stale cache or a
deleted/non-UTF-8 file. No finding meets that bar.

Checked:
- `cargo test -p org-index -p en-cli` with `RUSTFLAGS=-D warnings`: all pass (cache 9, index 6, en-cli index 3).
- Writes: `create_dir_all`, `fs::write`, `rename`, `remove_file` are only in `crates/org-index/src/cache.rs`;
  test writes/removes are marked `// gate: allowed`. `gen.rs` change is only `normalize` made `pub`.
- Atomicity: the cache goes to `<cache_dir>/.index-<pid>.tmp` and is renamed over `index-<16 hex>.json` in the
  same directory (same filesystem, so atomic on Linux; `std::fs::rename` replaces on Windows). The temp file is
  removed on error; `save_cache` returns its I/O and `to_vec` errors. en-cli prints a warning and still succeeds.
  The exception is `serde_json::json!`, which serializes `files` with `to_value(..).unwrap()` (serde_json
  `macros.rs:279`), so a failure there would panic. Serializing a `FileEntry` can only fail on a non-UTF-8
  `rel_path`, and `walk` and `update_file` both send such paths to `skipped`. The panic cannot happen today; the
  code meets "never panics" only because of that (see minor 13).
- Corrupt/stale cache: unreadable, empty, non-UTF-8, bad JSON, wrong version, wrong root, wrong entry shape all
  collapse to an empty reuse map, so a full parse. A cached entry is used only when its `rel_path` matches a path
  just walked AND `(size, mtime)` match a fresh `metadata` call, so a corrupt cache cannot bring in paths that do
  not exist, and deleted files drop out. The stat comes before the read, so a write landing between them leaves a
  stale stamp, and the next open re-parses (the safe direction).
- Panics: a parser panic in a worker becomes `Skipped::Io("parser panicked")` for that chunk; `parsed = n - cached`
  cannot underflow (walked paths are unique); `&hex[..16]` is on a 64-char hex string.
- en-cli refusal: `normalize` makes the path absolute, removes `.`/`..` and resolves symlinks through the deepest
  existing ancestor. The cache dir (given or default) is checked against the raw and normalized forms of the root,
  `$HOME/org` and `/mnt/c/Users/<user>/Documents/org`. The test covers inside the root, the root itself, `~/org/...`
  and the Windows folder; `inside` is never created.
- `refresh_stale`: removes vanished files, re-reads changed or new ones, moves files that became unreadable or
  non-UTF-8 to `skipped`, rebuilds `skipped` from scratch (so deleted skipped files drop out) and rebuilds IDs.
  `update_file`: rejects non-indexed paths (including any `..` component); updates, adds, skips or removes the file.

## Minor findings (ledger, none blocking)

1. **`Defaults` are not part of the cache key.** `open` with different `IndexOptions.defaults` (for example other
   TODO keywords) reuses entries parsed under the old defaults, so `todo` fields can be stale. en-cli always
   passes `Defaults::default()`, so there is no impact today. Before an app lets the user change keywords, hash
   the defaults into the cache name or header, or store them in the header and compare.
2. **Racy-clean window.** `(size, mtime)` reuse misses a same-size rewrite that lands in the same mtime tick as the
   read that went into the cache (ext4's coarse clock ticks every ms or so; FAT has 2 s ticks). The plan's design
   accepts this risk. Git handles it by re-checking, on the next run, any entry whose mtime is >= the time the
   cache was written.
3. **Relative roots share a cache file.** The cache name and the `root` header use the root as given. The same
   `en-cli index .` run from two different directories uses the same cache file, which each run then overwrites
   (correctness holds because reuse is per file on `(size, mtime)`, but the cache thrashes). `./org` and the
   absolute path also get different caches. Fix: make the root absolute (or canonicalize it) in en-cli or in `open`.
4. **Temp name is per process, not per root.** Two threads in one process saving different roots to the same
   `cache_dir` share `.index-<pid>.tmp`, so one could rename the other's bytes into its own file name. `load` then
   sees a root mismatch and rebuilds, so nothing is corrupted. Still, add the root hash to the temp name. A crash
   between write and rename leaves a stray `.index-<pid>.tmp` that is never cleaned up.
5. **No fsync before the rename.** After a power loss the renamed file can be empty or truncated. `load` recovers
   by rebuilding, so this is acceptable for a rebuildable cache; noted only.
6. **`refresh_stale` hides a walk failure.** If the root is gone or unreadable, it returns zero counts and keeps
   every old entry. The caller cannot tell "nothing changed" from "could not look".
7. **Race between walk and read in `refresh_stale`.** A file deleted after the walk but before its read is
   counted as `changed` (it goes to `skipped` as `Io`), not `removed`. The next refresh drops it.
8. **`update_file` disagrees with `walk` on symlinks and absolute paths.** `walk` skips symlinks
   (`file_type().is_file()`), but `update_file` uses `root.join(rel).is_file()`, which follows them, so a watcher
   hint on a symlink indexes it. An absolute `rel` passes `is_indexed_path` and is read and keyed outside the
   root. Both only read, never write. Use `symlink_metadata` and reject `rel.is_absolute()`.
9. **Skipped files are re-read on every refresh.** Nothing caches their stat, so each `refresh_stale` re-reads
   every non-UTF-8 file. Small cost.
10. **No guard in the library.** The cache-dir refusal lives only in en-cli; `Index::save_cache` writes wherever
    `cache_dir` points. That matches the plan, but the Plan 2+ app must apply the same check (ideally move
    `check_cache_dir` into a shared place).
11. **`HOME` unset.** `check_cache_dir` (and `check_out_dir`) then skip the `~/org` guard. Consider
    `dirs::home_dir()` as a fallback.
12. **The cache is parsed twice.** `load` parses into a `serde_json::Value` and then converts with `from_value`
    (a clone), which doubles peak memory on a large cache. A typed header struct
    (`{version, root, files: Vec<FileEntry>}`, with `version` checked first through a small probe struct) would
    avoid it. Perf only.
13. **`json!` hides an `unwrap`.** In `save_cache`, `json!` builds the document with `to_value(..).unwrap()`. It
    cannot fire today (only a non-UTF-8 `rel_path` fails, and those never reach `files`), but one future path into
    `files` that skips the UTF-8 check would make `save_cache` panic instead of returning `Err`. Serialize a typed
    `#[derive(Serialize)] struct CacheDoc<'a> { version: u64, root: Cow<'a, str>, files: Vec<&'a FileEntry> }`
    with `serde_json::to_vec`. That also fixes #12 on the load side if it gets a matching typed `Deserialize`.
