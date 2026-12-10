# Plan 2 viewer: high-risk review 1 (branch `loop/plan2-viewer` vs `main`)

**Verdict: APPROVED**

Scope: the high-risk parts of `git diff main...HEAD` only. That covers `crates/org-index` (`cache.rs` VERSION 2,
`FileEntry.words`, `protect.rs` moved from en-cli), `crates/en-cli` (`gen.rs`, `index.rs`, `main.rs`, `lib.rs`),
`crates/en-app/src/app_data.rs`, every caller of `AppData`/`save_cache`, and every file write, delete or move in
the diff (including `tools/gate.sh` and `tools/run-windows.sh`).

Bar: a finding blocks only if it breaks behaviour or tests, or the one safety boundary (no user-file writes).
Nothing here blocks. Every finding below is a minor.

## Verified

- **No user-file writes.** The fs-write grep, run with the gate's allow-list, finds nothing outside
  `org-index/src/cache.rs`, `en-app/src/app_data.rs` and `// gate: allowed` test lines. `open.rs`, `timing.rs`
  and `bench_view.rs` only read (`fs::read`) and print. en-app has no save path for an Org buffer, and a lossy
  tab cannot be saved because nothing saves.
- **Every en-app writer goes through a checked dir.** `Workspace::new` builds the writing `AppData` with
  `AppData::new(dir, &[root])`, so a data dir inside or equal to the root, `~/org`, the Windows org folder (any
  spelling, through symlinks via `normalize`) or `document_dir()/org` gives `data = None`. In that case there is
  no cache dir, no `settings.json` and no `view-state.json` write. `save_cache` gets `cache_dir` from that same
  `AppData`. The `AppData::new(d, &[])` instances (in `Workspace::new` and `lib::init`) are used only for `load`.
- **The final name cannot be used to redirect a write.** `plain_name` rejects `/`, `\`, `:`, NUL, `.` and `..`.
  The write is a temp file in the same dir, then `sync_all`, then `rename`. A `settings.json` or
  `view-state.json` that is a symlink into `~/org` gets replaced by the rename, not followed.
- **The protect move changes no behaviour.** The diff is `normalize` moved in from `gen.rs`, plus the
  `normalize` parameter removed. `check_cache_dir` and `check_out_dir` keep their names and semantics.
  `en-cli/tests/protected.rs` is unchanged and passes. `dirs = "6"` in org-index comes with the move
  (`home_dir`, `document_dir`), and the plan allows it.
- **Old and corrupt caches.** `load` checks `version == 2` and `root` before it deserializes `files`, so a v1
  cache becomes an empty map and is fully re-parsed, and the next `save_cache` atomically replaces it with v2
  (`old_cache_version_is_rebuilt`). A v2 file with garbage entries, or one missing `words` (no `serde(default)`),
  fails as a whole and is rebuilt (`corrupt_or_old_cache_rebuilds`). Nothing ever deletes a cache. The
  amendment-1 allowance (`words`, `VERSION = 2`) is followed exactly.
- **A corrupt `settings.json` or `view-state.json` is left untouched.** `save` returns `Err` and does not
  overwrite it.
- **Test isolation.** Every test that builds a `Workspace` passes `data_dir: Some(tempdir)`, and every write in a
  test goes into a tempdir. No test writes into the real `~/.local/share/emacsnext`.
- **Scripts.** `run-windows.sh` builds into `C:\Users\<user>\emacsnext-target` and does not write elsewhere.
  `gate.sh` gains only the `app_data.rs` allow-list line and `WAYLAND_DISPLAY=`.
- **Tests run (RUSTFLAGS=-D warnings, WAYLAND_DISPLAY=):** `cargo test -p org-index -p en-cli -p en-app`. Every
  suite passed (en-app: 16 suites, 1 ignored). This was not the full gate.

## Findings (all minor)

1. **Minor. `en_app::init` ignores `--data-dir`.** `lib.rs:28-31` reads the theme settings from the default
   `dirs::data_local_dir()/emacsnext`. With `--data-dir`, the theme can come from a different `settings.json`
   than the workspace's, and headless tests read (never write) the developer's real settings file. This is not
   a safety issue.
2. **Minor. Saving stops silently when the root contains the data dir.** With `--root ~` (or a root that contains
   `~/.local/share`), `data` is `None`: no cache, and settings and fold memory are never saved, with no status
   message. This is correct for safety, but a note in the status bar would explain it.
3. **Minor. The temp file is opened with `File::create`, not `create_new`.** `AppData::write` truncates and
   follows a pre-existing `.<name>.<pid>.emacsnext-tmp`. A stale temp left by a crash is harmless, and the dir is
   already checked. `create_new` (after removing a stale temp) would close the follow-a-symlink corner case.
4. **Minor. The parent dir is not fsynced after the rename.** After a power loss the rename can be lost, so the
   old `settings.json` or `view-state.json` survives. Only app data is at risk. `save_cache` (plan 1, unchanged)
   also does not fsync the temp file. A torn cache is rebuilt.
5. **Minor. A main-branch en-cli and this en-app rebuild each other's cache.** They share
   `index-<hash>.json` for the same root, so each one re-parses whenever the other wrote last (v1 against v2).
   This costs performance only, and it ends once the branch merges.
6. **Minor. A corrupt `settings.json` or `view-state.json` blocks every later save of that file.** The
   `let _ = ...save(...)` calls drop the error, so the user's changes are silently not kept until the file is
   fixed by hand. A status note would surface it.
7. **Minor. Concurrent saves across processes can lose an update.** `settings::save` and `view_memory::save`
   read, merge and then write. Two en-app processes saving at the same moment can drop the other's newest keys or
   entries. The temp names are unique per pid, so the file itself cannot tear. Only app data is at risk.
