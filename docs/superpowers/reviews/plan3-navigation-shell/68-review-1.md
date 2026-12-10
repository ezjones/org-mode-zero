# Plan 3 (navigation shell): branch review 1

Scope: `git diff main...HEAD`, high-risk parts only: (a) writes, (b) threading and stale answers in en-search,
the minibuffer and the search overlay, (c) `en-cli bench-search`. The `--full` gate had already passed.

Bar: blocking = breaks behaviour, tests, or the read-only-for-user-files boundary. Everything else is minor.

## Verdict: APPROVED

No blocking findings. The safety boundary holds:

- **Writes.** `app_data.rs` only gains `HISTORY_FILE`. `AppData::write` is still atomic (temp file, fsync,
  rename) and takes plain names only. The new history save (`Workspace::record_choice`) goes through
  `AppData::write`. `open_folder_at` checks the data folder against the new root again and stops persisting
  (status note) when the data folder is inside it; the index `cache_dir` follows `self.data`. No new write call
  exists in any `src/`. The only new non-test write-like calls are `cx.write_to_clipboard` (embark) and an
  in-memory `Corpus::remove_file`. find-file and open-folder on a missing path only show a message.
  `paths::list_dir` reads. Every new test write targets a tempdir and carries `// gate: allowed`.
  `run-windows.sh --build` copies the licence files into the Windows build output (`emacsnext-target`), not
  into an org folder.
- **en-search.** Its dependencies are `nucleo-matcher =0.3.1`, `serde` and `serde_json`. `load::read_text`
  reads like `read_document` (lossy fallback, BOM kept), and nothing in the crate writes.
- **Stale answers.** Overlay: each `requery` bumps `generation`. The debounce task checks the generation after
  the timer and again after the background query, and `apply_result` checks it a third time. The preview has
  its own `preview_gen`. Minibuffer: async answers are dropped unless both `epoch` (bumped when a refresh
  rebuilds the candidates) and `Completion::generation` still match. Corpus build: stored only when the
  `index_gen` ticket is still current. In every case, a closed view's task fails `this.update`, which is
  ignored.
- **bench-search.** It opens the index with `cache_dir: None`, reads files through `load::build`, and only
  prints. Its test generates fixtures into a tempdir.

## Findings (all minor)

1. **Some large-set filtering still runs on the UI thread.** Part B says filtering over more than `SYNC_MAX`
   candidates runs on `background_spawn`, but:
   - `Completion::new` always calls `filter_now`, both from `Minibuffer::new` and from the refresh path in
     `Minibuffer::changed`.
   - `Completion::widen` calls `filter_now`, reached from Backspace in `Minibuffer::backspace`.

   Both run on the UI thread at any size. With an empty pattern this is O(n) plus a sort, which is cheap but
   breaks the letter of the constraint. Also, `big_candidate_set_off_thread` (tests/minibuffer.rs) passes
   whether or not the work leaves the UI thread: it checks the result, not where the work ran.
2. **Actions taken while an async answer is pending use the previous query's matches.** Above `SYNC_MAX`,
   Enter, Tab or `C-n` pressed before the background answer lands act on the previous input's `matches`. They
   accept or insert a candidate that may not match the text shown. Indices stay valid because the candidate
   set is unchanged within an epoch, so nothing panics.
3. **Overlay during a root switch.** `open_folder_at` clears the corpus but does not bump the overlay's
   generation (`refresh_search` runs only at `index_done`). A Text query already running against the old
   corpus can therefore still land. `text_rows` would join its old relative paths onto the new root, giving
   rows for files that may not exist; Enter then shows an open error or opens a same-named file, read-only.
   This needs the overlay open while a folder is opened, which is rare. A fix: call `refresh_search` (or
   bump the overlay's generation) in `open_folder_at`.
4. **`Workspace::file_changed` is not connected to anything.** Nothing in the app calls it; there is no
   watcher, which the plan's Task 8b text assumes from plan 2 Task 9a. Only tests reach it. If it gets wired
   up:
   - Two events for the same file can complete out of order, and the older text wins.
   - An event that arrives during the initial build is dropped (the corpus is `None`), while the build may
     already have read the older text.
5. **`// gate: allowed` appears on production lines.** It marks the in-memory `Corpus::remove_file`
   (en-search/src/text.rs:95, en-app/src/workspace.rs:462). CLAUDE.md reserves the marker for test lines
   that write to a tempdir, and a marked production line hides any future real fs call on that line from the
   grep. Renaming the method (e.g. `forget_file`) would remove the need for the marker.
6. **A corrupt history file is replaced silently.** If `minibuffer-history.json` fails to parse,
   `Histories::from_json` returns empty, and the next `record_choice` overwrites the file. Only app data is
   lost, never a user file, so this is acceptable. A status note would make it visible.
