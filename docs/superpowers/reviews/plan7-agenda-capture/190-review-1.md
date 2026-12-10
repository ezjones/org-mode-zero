# Review: Task 10b (issue #190), filing engine for open buffers

Range: `6fbc19f..HEAD` (1506097 tests, 657c871 code). Main file: `crates/en-app/src/capture_file.rs` (`capture_into_buffer`, `capture_buffer_pre`, `capture_apply_buffer`, `capture_filed`); also `capture.rs` (`immediate_finish`), `outline_move.rs` (`outside_narrowing` made `pub(crate)`); tests: `crates/en-app/tests/capture_dirty.rs`.
Bar: a finding blocks only if it breaks behaviour or tests, or the plan's safety boundary. That boundary is: capture never loses text, never writes other bytes, never skips the hash check, never saves a dirty open buffer, never door-writes an open file, and uses one door. Everything else is minor.

`cargo test -p en-app --test capture_dirty --test capture_file --test capture`: 10 + 16 + 9 passed.

## Sound

- **No door write to an open file.** `capture_file` now sends any target with a live tab editor to `capture_into_buffer`, which never calls `org_store::save`. The closed path's re-check before the door still uses `find_tab(..).is_some() || pending`, so a tab that appears (with or without an editor) after the first check still refuses. `open_file_never_door_written` counts zero `Via::Door` and exactly one `writes()`.
- **Same-turn re-check and live recompute.** The second `capture_buffer_pre(.., Some(version))` and `capture_apply_buffer` run in one `this.update` closure, with no await between them. Same tab entity, no pause (`Conflict(Missing)` covers a pending deletion), not `saving`/`moving`, not lossy, not read-only, same `version()`, and the write guard. `capture_place` runs on `e.document()` inside `ed.update`, so the heading is found by title in the live text (`heading_target_by_title_not_by_offset`, `datetree_and_olp_targets` with a stale index).
- **Emacs lock.** It is checked off the UI thread before the apply. A lock that appears after that is caught by `save` inside `save_file` (→ `Paused`). The entry is then in the buffer, and the buffer is dirty, so nothing is lost.
- **One undo step.** `apply_op` uses `EditKind::Op`, and `merge` never merges `Op`, so a user's open typing group is not joined (`dirty_target_one_undo_step`). `fold_heads` adds no undo entry.
- **Dirty not saved.** `dirty` is read inside the apply turn, before the insert. `save_file` is started only when it was false. `is_dirty` is based on undo state, and a trimmed history (`saved = u64::MAX`) reads as dirty, which errs towards not saving. The disk stays unchanged and `FileState` has no pause (`dirty_target_not_saved`).
- **Outcome mapping.** `Saved` → `Filed { saved: true }`. Every other `SaveResult` → `Filed { saved: false }` with the reason in the echo. The panel closes on all of them, which is right: the text is already in the buffer. During the `save_file` await, the phase stays `Filing` and the panel stays read-only. Abort, finalize and a second capture are no-ops then, as in 10a.
- **Refusals keep the text.** Every buffer refusal (lock, pause, saving, lossy, read-only, stale version, narrowed, `capture_place` error, `apply_op` false) goes through `capture_refuse`. That restores the panel's editability and leaves the panel and its text in place. `apply_op` returns false only before anything is applied. The narrowed check runs before `apply_op`, so its splices are never silently dropped.
- **`immediate_finish`.** It runs after the editor holds the fully expanded text, and only when the phase is `Open`. An unsupported `%(…)` stays `Refused` and is never filed. A refusal leaves the panel open for a retry.
- **`jump_to_captured`.** It is `open_at(.., JumpTo::Point(entry_at))`, a navigation and no write. It runs a turn later, after `Filed` is set.

## Findings

1. **Minor: the wrong heading may be folded.**
   - The code folds `k + n - 1`, the *last* new heading. With INBOX created (n = 2) or a datetree (n = 4), that is the entry, which is right.
   - An entry with its own sub-headings (panel text `* task\n** sub`) instead folds its last child and leaves the entry open.
   - No test asserts that the entry arrives folded. Suggest folding `k + created`, where `created` is the number of new headings before the entry's own (that is, the heading at `entry_at`), and adding a fold assertion.
2. **Minor: weak assertions in `immediate_finish_and_jump`.**
   - Line 307 is `contains("** \n") || len > 8`, which passes for any growth. It should be an `assert_eq!` on the exact buffer, plus `disk == buffer`, because `a.org` was clean and should have been saved.
   - "The jump writes nothing" compares `c.org`, a file the test never touches. It should compare `b.org`'s bytes and `writes()` before and after the jump has run.
   - A jump into an already-open (dirty) buffer is not covered.
3. **Minor: the stale-version refusal says `tasks.org changed on disk; nothing was captured`, but it was the buffer that changed.** The same text is used when the tab or its `FileState` is gone. The test pins the text. Suggest `tasks.org changed while filing; nothing was captured`.
4. **Minor: some refusals are untested or worded loosely.**
   - The narrowed and read-only refusals have no test.
   - The write-guard refusal echoes `check_not_protected`'s message without "; nothing was captured" (as in 10a #5).
   - `moving` reports "is being saved; try again".
5. **Minor: the unsaved reasons are vague.**
   - `SaveResult::Failed(m)` carries the bare io error, without the file name, so the echo reads `Captured to tasks.org (unsaved: Permission denied …)`.
   - `Paused` says "the file has a pause" and could name the conflict or the lock.
   - No test covers a clean target whose save fails or pauses after the apply. Suggest one: the entry is in the buffer, the buffer is dirty, the result is `Filed { saved: false }`, and the panel is closed.
6. **Note (plan 4 behaviour, not a capture save):** with `autosave` on (the default), the edit that put the entry into a dirty buffer starts the 2,000 ms timer. The whole buffer, including the user's own edits, is then saved by autosave, and the "unsaved" echo is true only until that happens. This is consistent with Org plus autosave and is not a finding, but it is worth knowing for the Windows check.
7. **Minor: `open_at`'s visit owner for a jump into a dirty buffer is looked up in the index's offsets, which may be stale.** This affects history only.
8. **Cosmetic:**
   - `let (cx_events, _) = (fx.echo(cx), ());` in `heading_target_by_title_not_by_offset`.
   - `capture_finalize`'s doc comment still says "Task 10a: closed and new files".

## Verdict

APPROVED. Findings 1-8 go to the ledger as minors.
