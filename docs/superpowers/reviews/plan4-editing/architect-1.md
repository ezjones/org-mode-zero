# Plan 4 (editing and saving): architect ruling, round 1

Plan: `docs/superpowers/plans/2026-11-19-emacsnext-plan4-editing.md` (as of `a3898f7`).
Read against `CLAUDE.md`, the spec (en-editor, en-app Saving, "Settled after the builder check", "Decided by the user", including the 2026-11-19 plan 4 bullet), and the code the plan names in `crates/`.

**Bar.** A finding blocks if the plan would break behaviour or tests, if a fresh agent could not build it as written (a missing or wrong file, type or API, or a task too big for about 30 turns), or if it weakens the one safety boundary. That boundary is: user files are written only through the single atomic door; the hash check runs before every write and is never skipped; Emacs locks are honoured; nothing lossy is saved; tests never touch `~/org` or the Windows org folder; the gate's fs-write grep stays truthful. Everything else is a numbered minor.

## Verdict: APPROVED WITH FIXES

The design is sound. There is one door (`org_store::save`: guard, lock, re-read and hash, then `write_atomic`, all in one synchronous call). Every write path goes through `save_file` and then the store: command save, autosave, blur, close, quit, keep mine, save anyway, the lock-gone resume, and TODO and `#+TODO` edits (these reach disk only through a later save). A clean buffer never writes. The write guard backs this up for tests.

Eight blocking findings are below. All of them are applied to the plan in this round. None of them changes what the user decided in the spec.

## Checks asked for

- **Write paths.** All of them go through `save_file` and then `org_store::save` with the check (see the verdict). Two gaps were found and fixed: B1 (keep mine re-read the disk) and B4 (a settings change marked a dirty buffer saved).
- **Emacs for 6b-1.** It can run on this machine. `/usr/bin/emacs` is GNU Emacs 30.2 with Org 9.7.11 and native-comp. (In the user's zsh, `emacs` is an alias, so the script must call `/usr/bin/emacs`, as the plan does.) I ran a prototype driver in the scratchpad. `cl-letf` on `current-time` pins the stamps, `org-todo` followed by `org-add-log-note` gives the `CLOSED:` line and the `- State` entries, and a note can be inserted into `*Org Note*`. The run left no lock or backup file and wrote no `.eln` file. The driver's own steps had errors, listed in B5.
- **Windows key moves.** None of them collide. `ctrl-shift-n`, `ctrl-shift-w` and `ctrl-shift-t` have no row in any context of any preset, gpui-kit binds none of them globally, and `ctrl-t` (search::headings) is a different chord. With narrow and widen moved, the Windows preset has no `ctrl-x …` or `ctrl-c …` row left, so the single-stroke `ctrl-x` (Cut) and `ctrl-c` (Copy) cause no prefix clash. Windows and macOS `ctrl-f`/`cmd-f` stop shadowing once `mb::consult_line` loses those rows, as the plan says. In the Emacs preset, `alt-s` and `ctrl-x ctrl-s` are free, and removing `ctrl-w` and `ctrl-o` from close-tab and open-file clears the editor rows. `ctrl-?` and `ctrl-shift-/` already pass `check_keys`.
- **16 ms typing budget.** It can be measured as written. `en-editor/tests/perf.rs` already has the harness (`frame`, `repeat`, `journal(3_500_000, 7)`, `big_section`, `long_line`), and `gate.sh --full` runs it in release. Two holes are fixed by minors m7 and m8: the budget must open in SHOW ALL and assert that each insert happened, and the `--timing` figure must not be able to write the timed file.
- **Task order.** Each task now gates green on its own. The one forward dependency (Task 16 needed Task 17's setting) is fixed in B6.

## Blocking findings

1. **Keep mine re-read the disk, so it could overwrite a change nobody saw (Task 15b, Global Constraints).** The plan said "Keep mine re-verifies now" and adopts the version just read. Its own test `keep_mine_overwrites_observed_version_only` and Review Focus 2 ("a second external change after the conflict makes keep mine conflict again") require the opposite. Also, `check_file` replaced a conflict pause with each newer version, so a watcher event would silently move the version the user had agreed to overwrite.
   *Fix (applied).* Keep mine takes the version recorded in the pause, with no new read (`Changed(l)` gives `expect = File(l.disk)`, `Missing` gives `Absent`), then saves through the full check. A `Conflict(Changed)` pause is kept as it is. A `Conflict(Missing)` pause is decided again on each check, because Emacs saves by renaming the file away and back. New tests: `conflict_pause_keeps_its_version` and `deleted_then_back_reloads_clean_tab` (Task 15a-2). The Global Constraints line is reworded to match.
2. **Keep mine could not recreate a deleted file from a clean tab (Tasks 14 and 15b).** Step 1 of `save_file` returns `Clean` for an unmodified buffer, so `deleted_file_bar` ("Keep mine recreates the file") could not pass. A clean tab whose file is deleted is exactly the case the plan pauses on.
   *Fix (applied).* `KeepMine` skips the clean shortcut and still runs the check. The Builder's call names this as the one exception. New test: `keep_mine_kind_writes_clean_buffer`.
3. **`Index::update_file` already exists (Task 14).** `org-index/src/refresh.rs` has `pub fn update_file(&mut self, rel: &Path)`, which re-reads the disk for watcher hints. The plan added a second `update_file` with another signature, and Rust has no overloading, so it would not compile.
   *Fix (applied).* Add `Index::set_entry(FileEntry)`, fed by the existing pub fn `org_index::file_entry(..)` computed off the UI thread. `update_file` stays as it is. Shared interfaces, the File map and the test (`index_set_entry`) are updated.
4. **A settings change marked dirty buffers as saved, so their edits were lost (Task 19).** Task 19 re-parsed open documents with `replace_document`, and Task 11 makes `replace_document` "clear undo and mark the new text saved". A dirty buffer would then be clean while the disk lacks its edits: autosave never writes it, and close does not prompt. Also, `OrgEditor` holds no `Defaults`, but `Document::edit` needs them. A file without a `#+TODO` line would then fall back to `TODO | DONE` on the first `#+` edit.
   *Fix (applied).* `OrgEditor` gains a `defaults` field (Task 8a), passed to every `Document::edit`. Task 19b adds `OrgEditor::set_defaults`: it re-parses the same text and keeps text, point, undo, `saved_id` and dirty state, with folds carried by `carry_folds`. It never uses `replace_document`. New test: `defaults_change_keeps_dirty_buffer`.
5. **The 6b-1 Emacs driver would produce wrong goldens, or hang, and "Emacs wins" would then enforce them.**
   (a) It called `org-add-log-note` only "when a note is pending". `!` (time) entries are also stored through that call, so they would have been missing from every `!` golden.
   (b) In batch, `this-command` and `last-command` are both nil, so every TYP_TODO cycle takes Org's "repeated" branch, and `typ_todo_cycle` would encode the wrong rule.
   (c) A nil-argument `org-todo` on a file with fast keys calls `org-fast-todo-selection`, which blocks on a key read.
   (d) `prevset` must map to `'previousset`.
   (e) `org-log-note-effective-time` is a variable, not something to `cl-letf`.
   (f) `-Q` leaves lock files on, so `.#case.before.org` would land in the repo. The native-comp cache lives under `~/.emacs.d`, which links into the user's Emacs config.

   *Fix (applied).* The driver's steps are rewritten. One `let` binds `this-command` and `last-command` (with a new `cycle-again` how) and binds `org-use-fast-todo-selection` to nil. `org-add-log-note` is called whenever `org-log-setup` is set. Abort is done with `org-note-abort` bound. Only `current-time` is pinned. Lock, backup and auto-save files are off. The run uses a temp `HOME` and `XDG_CACHE_HOME`, `</dev/null` and `timeout 60`. A `\n` escape is added for notes. CRLF inputs are made with `printf` and checked with `xxd`/`cmp`. A `.gitattributes` with `-text` covers the goldens. The read-back checks that every `!`/`@` case holds its entry.
6. **Task 16 used a setting that only Task 17 adds.** "If the buffer is dirty and `autosave` is on, the file is saved", but `Settings.autosave` is created in Task 17.
   *Fix (applied).* In Task 16 the lock-gone resume saves when dirty. Task 17a gates it on `autosave`, with the test `lock_gone_autosave_off_stays_dirty`.
7. **The find bar could edit the document (Task 13b).** If the bar's element sits inside the `OrgEditor` key-context div, every editor row the `Input` does not bind (Emacs `ctrl-w`, `ctrl-k`, `ctrl-y`, `alt-d`) edits the buffer while the user types a query, and autosave then writes it.
   *Fix (applied).* The plan now says the bar is a sibling of the editor element. New test: `find_bar_keys_never_edit`.
8. **Several tasks were too big for one ~30-turn implementer.** Tasks 4, 10, 14, 15a, 17, 18 and 19 each combined two or more areas with 9–14 tests. Two examples: Task 14 combined the save flow, the dirty label, an org-index API, corpus and sidebar refresh, and live heading resolve. Task 19 combined four settings, colours with every theme literal, chips, defaults wiring, index rebuild, the re-parse and a minibuffer command.
   *Fix (applied).* These are split into 4a/4b, 10a/10b, 14a/14b, 15a-1/15a-2, 17a/17b, 18a/18b and 19a/19b, using letter suffixes so no other number moves. Every Consumes line, Review Focus pointer and File map row was re-pointed.

## Minors

Applied:

1. Task 1 `no_temp_left`: through `save`, a target that is a directory fails at `verify` before any temp file exists, so the test passed without testing anything. The failure half now calls `write_atomic` directly (a crate-internal test).
2. Task 1: the gate's fs-write pattern also catches `symlink\(`, `persist\(` and `set_permissions`. This catches a fake Emacs lock, a `tempfile` persist or a mode change outside the door. The two existing `symlink(` lines are already marked.
3. Global Constraints: the write guard is read with `std::env::var` at run time, never `env!`/`option_env!`. Cargo builds the Windows exe with the same `.cargo/config.toml`, and a baked-in guard would refuse the user's own `\\wsl.localhost\…\home\<user>\org`.
4. Task 3 step 5 re-ran the O(file) `file_settings` whenever any line of the edited *section* starts with `#+`. Journal sections hold `#+begin_src`, so this would run on every keystroke there and could break the 2 ms `edit_body_char_budget`. It now checks only the *touched* lines, which is equally correct. Step 5 also named `log`, which does not exist until Task 5; it now says `self.settings = new`.
5. The random-edit generator moves to `org_fixtures::random_edit`, because Tasks 4a, 4b and 11 reuse it and a crate cannot import another crate's test file.
6. Task 6a `next_todo`: in Org's order, the last done word of `this`'s own sequence gives None before the TYP_TODO rules. The table rows and `next_todo_table` now say so.
7. Task 8a budgets open in `Startup::ShowAll` and assert that `version()` rose on every insert. In a folded file the guard refuses, and the figure would time a reveal.
8. Task 8b `--timing`: the typing editor has `path: None` and lives outside any Workspace, so nothing can save a real file the user times (the big journal, with no guard on Windows). New test: `timing_leaves_file_untouched`.
9. Task 7 test list: `m_s_is_free` is in `crates/en-ext/tests/keys.rs`, not `mb_commands.rs`. Its `starts_with("alt-s")` would also trip on the new `alt-shift-b`/`alt-shift-f` rows. `tabs.rs:113` (`ctrl-w ctrl-w`) is added to the list. `check_keys` needs no change.
10. "One editor per path" is stated: `open_file` reuses tabs and a split moves a panel. The show-both editor has `path() == None`, so no save, autosave, check or file state reaches it.
11. Task 2: `emacs_lock` also looks next to the canonical path, because Emacs locks the truename. New test: `lock_next_to_truename`.
12. `save_file` returns `Paused` for `Autosave` and `Blur` while composing. Before, the Blur path ignored the composition rule.
13. Task 15a-2: the watcher bridge from the blocking `mpsc::Receiver` is named. `Args.watch` defaults to off in tests, so OS events never race a test. The activation calls for tests are named (`deactivate_window`, `Window::activate_window`).
14. The bar actions do nothing while a save of that file is in flight.
15. Task 17b: the close prompt for a failed (not paused) save is specified. Quit returns false from `on_window_should_close`, saves, and then closes the window itself.
16. Task 13a `step_and_wrap` and Task 14a `second_save_queued_not_parallel` are reworded so the counts are unambiguous (the second save needs an edit between the calls, or it is `Clean`).
17. Task 6b-2 now says that an entry at EOF leaves no final newline, as the prototype showed.

Ledgered, not applied:

18. `Disk.mtime` comes from a stat after the rename. If an external writer lands in between, `quick_check` could call it `Same`. This is not a data-loss path: the watcher's `verify` and the pre-write `verify` both hash. The TOCTOU note under "Notes for later plans" covers it.
19. A queued save (`again`) returns `Paused` to its first caller instead of the re-run's result. It is cosmetic, and no test depends on it.
20. Task 10b and Task 15a-2 are still the fullest tasks after the split. If either runs past 30 turns, the coordinator should split its proofs into a second brief.

## Questions for the user

None new. The plan's three open questions (TODO keys on Windows and macOS, repeaters, logging default) keep their defaults. None of the fixes changes the spec's plan 4 bullet.

## Final task list

1, 2, 3, 4a, 4b, 5, 6a, 6b-1, 6b-2, 7, 8a, 8b, 9, 10a, 10b, 11, 12, 13a, 13b, 14a, 14b, 15a-1, 15a-2, 15b, 16, 17a, 17b, 18a, 18b, 19a, 19b, 20 (32 tasks; the Opus branch review is still at Task 20).
