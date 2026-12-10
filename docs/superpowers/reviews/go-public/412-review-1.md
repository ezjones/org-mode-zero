# Review: #412 rename to orgsidian, one-time app data move (review 1)

Diff: `git diff main..HEAD` at `b1ae547` (2 commits). Bar: blocking = breaks behaviour or tests, or risks
losing user data; everything else is a minor.

## Verdict: APPROVED

No blocking findings. The move is a single same-parent `std::fs::rename` (atomic, no copy, no delete), it runs only
when `orgsidian/` is absent (`symlink_metadata`, so a dangling link or a file also counts as present) and
`emacsnext/` is a directory, and a failed rename falls back to the old folder with an echo note. Nothing is
overwritten or removed in any path, and the rename lives only in `app_data.rs` (allowed by the fs-write grep).

Checked:
- `default_dir` cases: only old -> renamed; both -> new, old untouched; neither -> new path, created on the first
  `AppData::write` (`create_dir_all`); `emacsnext` a symlink -> the link itself is renamed, target untouched;
  `emacsnext` a regular file -> ignored; rename error (Windows handle, permissions) -> old folder plus note.
  Windows `MoveFileEx` cannot replace a directory, and existence is checked first.
- `init` (lib.rs) and `Workspace::new` both resolve through `default_dir`. On a failed rename both land on the old
  folder (the second call fails the same way and sets the note), so settings, fold memory, history, capture draft,
  folder styles, the index cache (`cache_dir` = `data.dir`) and `templates/` all come from one folder. `--data-dir`
  still overrides in `Workspace::new`. The note is shown once in `start()`.
- Tests: the 3 acceptance tests are present, tempdir-based, `create_dir_all` lines marked `// gate: allowed`;
  `cargo nextest run -p en-app -E 'test(app_data_migrate)'` passes 3/3; the gate passed at HEAD
  (`last-pass-sha` = `b1ae547`, 1816 tests).
- Binaries: `[[bin]]` names `orgsidian` / `orgsidian-cli`; `CARGO_BIN_EXE_orgsidian-cli` in en-cli tests;
  gate's corpus stage `release/orgsidian-cli`; `run-windows.sh` checks and runs `orgsidian(.exe)` /
  `orgsidian-cli(.exe)`; `release.sh` packs from the new names (`-p en-app -p en-cli` stay package names, correct).
  `cargo run -p en-app` in the README still works (one bin).
- User-visible strings: title, title-bar fallback, About (command description and echo), font warnings, template
  API error. `.emacsnext-tmp` and the guard test dirs unchanged, as the issue asks.

## Findings (all minor)

1. **Tests touch the real app data folder.** `en_app::init` (called by many headless tests, e.g.
   `filter_ui.rs`, `close_quit.rs`, `history.rs`) calls `default_dir(dirs::data_local_dir())`. That renames the real
   `~/.local/share/emacsnext/` on any machine that has one, the first time the suite runs. Workspaces in tests use
   a tempdir `data_dir`, but `init` ignores args. No data is lost: it is the same move the app would make. But it
   goes against "tests never write outside a tempdir", and the fs-write grep cannot see it because the call is in
   `app_data.rs`. Parallel nextest processes racing the rename are harmless: the loser gets `ENOENT` and only reads.
   On this machine neither folder exists today. Fix: in `init`, resolve read-only (`orgsidian/` if it exists, else
   `emacsnext/`) and leave the rename to `Workspace::new` when `data_dir` is `None`. That also stops a `--data-dir`
   run from moving the default folder.
2. **A running old instance during the upgrade.** If a v0.1.0/emacsnext build is still open when the new app
   starts, the folder is renamed out from under it. Its next `AppData::write` recreates `emacsnext/`
   (`create_dir_all`). Settings, fold memory, history and a capture draft written in that window then stay in
   `emacsnext/`, and the next start sees both folders and uses `orgsidian/`. They are stranded, not deleted. It
   happens once. A release-notes line ("quit the old version first") covers it.
3. **The CLI can pre-empt the move.** `en-cli/src/index.rs` now defaults its cache to `orgsidian/` with no
   migration. If `orgsidian-cli index` runs (with the default cache) before the app's first start, it creates
   `orgsidian/` with only cache files. The app then sees both folders and ignores the old settings. They are
   stranded, not lost. Fix: the CLI picks `orgsidian/` if it exists, else `emacsnext/` if it exists, else
   `orgsidian/`. That is a read-only choice and adds no writer.
4. **Both folders exist, silently.** By spec the new folder wins and the old one is left alone. Consider an echo
   hint ("old emacsnext settings folder left at ...") so the user knows the old settings exist (pairs with 2 and 3).
5. **Check-then-rename race.** On Unix, `rename` onto an empty directory replaces it. That only matters if another
   process creates an empty `orgsidian/` between the check and the rename, and an empty folder holds nothing. Recorded
   for completeness. No action needed.
6. **Leftover names, intentional or harmless.** `org-export/src/epub.rs` still writes the identifier
   `urn:emacsnext:<hash>` into EPUB metadata. It is not visible text, and changing it would give re-exports a new
   book identity, so keeping it is fine. Say so if that is the decision. `docs/perf.md` keeps the historic
   `en-app.exe` / `en-cli` names in dated measurements, which is fine. Old `en-app.exe` / `en-cli.exe` stay in the
   Windows target dir after the next `--build` and do no harm.
