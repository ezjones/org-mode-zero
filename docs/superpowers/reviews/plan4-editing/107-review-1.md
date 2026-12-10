# Review 107-1: branch `loop/plan4-editing` against `main` (Task 20, the one Opus branch review)

Verdict: CHANGES REQUIRED

Scope: `git diff main...HEAD` (74 commits). Checked against CLAUDE.md, the plan's Global Constraints and its ten Review Focus items. I did not rerun the gate (`--full` passed, and the Windows typing medians are at most 2.1 ms).

Bar: a finding is blocking only if it breaks behaviour or tests, or the safety boundary: user files are written only through `org_store::save` with the hash check, and no data is lost. Everything else is a minor.

## Blocking

1. **The tab's close button (×) closes a dirty tab without saving or asking.**
   - Where: `crates/en-app/src/dock.rs:296-310`. The `tab-close` `on_click` calls `TabGroupContext::close`. That runs gpui-base `TabGroup::close_panel`, which emits `TabGroupEvent::ClosePanel`, and `DockArea::remove_panel_id` then removes the panel.
   - What it skips: `Workspace::close_checked` is never reached, so there is no `save_file(Why::Close)` and no `<name> has unsaved changes.` prompt.
   - Why nothing stops it:
     - `TabPanel` does not override `Panel::closable` (the default is `true`).
     - en-app's `DockEvent` subscription only calls `cx.notify()`.
     - The button is live whenever the group holds two or more tabs.
   - After the close:
     - The file's idle timer calls `save_file`, `find_tab` returns `None`, and the result is `Refused("… is not open")`.
     - Blur (`tab_paths`) and quit (`dirty_tabs`) no longer see the tab.
   - What is lost:
     - with `autosave` off: every unsaved edit;
     - with `autosave` on: edits from the last 2 s;
     - while a conflict or lock pause is up: everything since the pause.
   - Status: this breaks the Global Constraint "Autosave … on tab close" and Task 17b's close flow. The button exists on `main`, but it was harmless while the app was read-only. `tests/close_quit.rs` only drives `ctrl-x k`.
   - I found no other built-in close path: gpui-component's `dock::ClosePanel` action has no default binding, and en-app uses its own tab-bar skin.
   - Fix direction: route the × through `close_checked`, for example by intercepting it in the skin, or by making `TabPanel::closable` false for a dirty editor and handling the click in en-app. Add a `close_quit.rs` test that clicks `tab-close` on a dirty tab.

2. **Undo trimming can make a modified buffer look clean (`crates/en-editor/src/undo.rs`).**
   - The cause:
     - `trim()` drops the oldest entries once the stored splice text passes `UNDO_LIMIT_BYTES` (2,080,000), but never touches `undo.saved`.
     - `state_id()` is `last().map_or(0, …)`.
     - `saved` is 0 on open and after `replace_document`.
   - Trace (written out from the code, not run):
     1. Open a file (saved = 0).
     2. Paste more than 2,080,000 bytes. This is one `Yank` entry, kept because it is the only one.
     3. Type one character. This is a new entry, and `trim` removes the paste entry.
     4. Press `C-/` once. The undo stack is now empty, so `state_id() == 0 == saved` and `is_dirty()` is false.
   - Result: the buffer still holds the paste and the disk does not. The tab shows clean, autosave, blur and quit skip it, and close closes it without a prompt, so the paste is lost.
   - Same effect from any history over the limit that is first trimmed and then undone to empty, before the first save since open or reload.
   - Reach:
     - with autosave on, the steps must happen within 2 s of the edits (or while the file is paused);
     - with autosave off, there is no time limit.
   - This is a dirty flag that lies about a buffer, so it is data loss under the bar.
   - Fix direction: when `trim` drops an entry, make the saved point unreachable (for example, if `saved` is 0 or the id of a dropped entry, set `saved` to a sentinel no entry can have, such as `u64::MAX`). Add an undo test across the limit.

## Review Focus checklist

1. **Nothing writes without the check.**
   - Every write path goes through `save_file` and then `org_store::save` (`saving.rs:85-143`): Command, Autosave (`restart_idle`, `lock_checked`), Close, Blur, Quit, KeepMine and SaveAnyway.
   - `save` runs lossy, guard, lock, `verify` (a re-read and blake3 compare) and `write_atomic` in one synchronous call on the background executor (`org-store/src/lib.rs:146-166`).
   - A clean buffer returns `Clean` before any I/O, except KeepMine, which is intended and still checked.
   - The gate grep allows exactly the three writers and catches `symlink(`, `persist(` and `set_permissions`.
   - Tests present: `save_detects_conflict` and `no_temp_left` (org-store `store.rs`), `unedited_save_touches_nothing` (`save.rs`), `clean_buffer_close_blur_quit_write_nothing` (`close_quit.rs`), `timing_leaves_file_untouched` (`timing.rs`).
   - Matches, except for blocking 1 (a path that should save and does not).
2. **An edit made in Emacs is never lost.**
   - `decide` matches the table. `checked` re-reads `is_dirty()` on the UI thread before deciding.
   - A conflict already holding a `Changed` version keeps it (`saving.rs:448`).
   - `keep_mine` adopts the recorded `l.disk`, and a later external change conflicts again.
   - Tests: `dirty_tab_conflicts_instead_of_reloading`, `conflict_pause_keeps_its_version` (`external.rs`), `keep_mine_overwrites_observed_version_only` (`conflict.rs`). Matches.
3. **Edits during a save stay dirty.**
   - The snapshot carries `state_id`. Every merged keystroke gets a fresh id (`undo.rs` `record`), so `mark_saved(id)` cannot cover later typing.
   - `set_defaults` keeps the undo stack and the saved id.
   - Tests: `edits_during_save_stay_dirty` (`save.rs`), `defaults_change_keeps_dirty_buffer` (`todo_keywords.rs`).
   - Matches, apart from blocking 2, which is the same dirty flag reached another way.
4. **The incremental reparse equals a full parse.** Tests: `oracle_random_edits` (org-core `edit.rs`), `lines_oracle_random_edits` and `view_oracle_random_edits` (org-view `edit.rs`). They exist and the full gate passed.
5. **Byte fidelity.**
   - Tests: `crlf_enter_and_paste`, `bom_never_moves` (`input.rs`), `select_all_delete_keeps_bom` (`select.rs`), `undo_all_restores_bytes` (`undo.rs`), `save_round_trip_identical_bytes` (`store.rs`).
   - `insert_at_point` converts newlines to the file's newline. Matches.
6. **Org-exact TODO writes.**
   - The driver (`tools/org-golden.el`):
     - binds `this-command 'org-todo`, and `last-command` to `'org-todo` only for `cycle-again`;
     - binds `org-use-fast-todo-selection nil`;
     - calls `org-add-log-note` explicitly under `org-log-setup`, then inserts or aborts the note;
     - pins `current-time` and runs `-Q`, `LC_ALL=C`, `TZ=UTC`.
   - Every `!`/`@` case's `.after.org` holds its entry. `note_aborted` correctly has none.
   - `goldens_match_emacs_closed` and `goldens_match_emacs` (org-core `todo.rs`) compare all 26 cases byte for byte. Matches; see minor 5.
7. **Invisible edits.**
   - `insert_at_point` calls `guard_hidden` when no region is active.
   - Tests: `typing_at_folded_heading_end_reveals_and_aborts` (en-editor `edit.rs`), `kill_region_across_fold_takes_hidden_bytes` (`kill.rs`), `undo_reveals_folded_edit` (`undo.rs`). They exist and pass.
8. **Keys per preset.** Tests: `windows_has_no_ctrl_x_or_ctrl_c_prefix`, `edit_menu_labels_per_preset` (en-ext `keys.rs`), `find_bar_keys_never_edit` (en-app `find_bar.rs`). They exist and pass.
9. **Locks.**
   - `lock_beside` uses `symlink_metadata`, so a dangling link counts.
   - The lock is checked beside the path as opened and beside its canonical path.
   - The lock file is only read, never written or removed.
   - SaveAnyway sets only `ignore_lock`; `verify` still runs.
   - Tests: `lock_symlink_detected` (org-store `lock.rs`), `lock_untouched_by_app`, `save_anyway_still_checks_hash` (en-app `lock.rs`). Matches.
10. **Typing budget.** `en-editor/tests/perf.rs` passed in `--full`, and the Windows `typing` medians are at most 2.1 ms (`docs/perf.md`). Matches.

## Minors (ledger; none blocks)

1. **Bar texts differ from the plan's "Messages (exact text)" table** (`file_bar.rs:32,36,76`), and the tests assert the code's text.
   - Conflict: plan `<name> changed on disk since it was opened here.`, code `… since you opened it, and you have unsaved changes`.
   - Deleted: plan `… was deleted or moved on disk.`, code `… was deleted on disk`.
   - Lock: plan `… is being edited in Emacs (<owner>). Saving waits until Emacs is done with it.`, code `… is locked by <owner>; it may be open in Emacs`.
   - I found no amendment recording the change.
2. **A stale check result is not discarded** (`checked`, `saving.rs:422`).
   - A `check_file` that starts before a save and lands after it compares against the old `expect`.
   - Result: a false conflict bar on our own write if the buffer is dirty, or a pointless reload that clears undo if it is clean.
   - No disk data is lost, because the hash check still guards every write. Fix: drop the result when `st.expect` changed since the check started.
3. **`again` keeps only the last request** (`saving.rs:118-120`). A SaveAnyway clicked while a save is in flight can be replaced by a later Autosave and silently dropped. A Close or Quit that meets an in-flight save gets `Paused` at once and prompts, although that save is about to land.
4. **`load` reads the bytes, then stats the file** (`org-store/src/lib.rs:70-74`), and `save` stats after the rename.
   - A write by another program in that gap pairs one version's hash with another's len and mtime, so `quick_check` (focus) can call a changed file `Same`.
   - The watcher's full `verify` and the hash check in `save` still catch it.
5. **Goldens record the buffer state, not Emacs's saved bytes.**
   - `write-region` skips `require-final-newline`. Cases such as `state_padding` and `from_none` end without a final newline, though the input had one.
   - So a log entry on the file's last heading leaves the file without a final newline, where a real Emacs `C-x C-s` would add one. Bytes are only moved, never lost; this is worth a note for the user.
6. **`FileState` is never removed when a tab closes** (`files` only grows). It is harmless today, because every path first goes through `find_tab`.
7. **Undo trimming with a nonzero `saved`** is safe (the saved state just becomes unreachable). Only `saved == 0` is a problem; see blocking 2.

## Fix check (`git diff 181072e..HEAD`: tests 90b25a2, fix c8e57c0)

Verdict: APPROVED

I read the whole diff and reran `cargo test -p en-app --test close_quit` (8 passed) and `cargo test -p en-editor --test undo` (16 passed).

- **Blocking 1 is closed.**
  - The `tab-close` `on_click` (`dock.rs`) now calls `Workspace::close_panel_by_id`, which finds the live panel and runs `close_checked`. This is the same flow as `ctrl-x k`: it saves with `Why::Close` or prompts.
  - The skin holds a `WeakEntity<Workspace>`. If the workspace is gone, `update` does nothing.
  - New tests: `tab_close_button_saves_dirty_tab` clicks the real button and checks the bytes on disk before the tab closes. `tab_close_button_prompts_when_autosave_off` checks that Cancel keeps the tab and leaves the disk unchanged.
- **Blocking 2 is closed.**
  - When `trim` drops an entry while `saved == 0` or `saved == e.id`, it now sets `saved = u64::MAX`.
  - Ids come from `next_id += 1` starting at 0, so no entry can ever have `u64::MAX`.
  - `mark_saved` still sets `saved = id`, so the next save clears the sentinel.
  - `replace_document` clears undo and sets `saved = 0`, which is consistent.
  - The only comparison with `saved` is `is_dirty` (`state_id() != saved`); nothing else reads it.
  - New test: `trim_past_saved_point_stays_dirty` follows the exact trace from the finding.
- **Fix-check minors (ledger only):**
  - F1. If `saved == e.id`, the dropped entry's resulting text can still be reached as the empty stack (`state_id` 0). Setting the sentinel then shows a tab whose text matches the disk as dirty. That only causes an extra, safe save. `saved = 0` would be exact for that case.
  - F2. The × handler no longer passes through gpui's `close_panel`, which refused to close a group's last panel. A click on the hidden (opacity 0) button can now close the last tab. It goes through `close_checked`, so nothing is lost, and `ctrl-x k` already does the same.
