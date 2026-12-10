# Review: #140, Plan 5 Task 12a-3, both sides open, races, and undoing an arrival (round 1)

Diff: `ab606a7~1..1fce76d` (ab606a7 tests, 1fce76d implementation): `crates/en-app/src/outline_move.rs`,
`crates/en-editor/src/{edit,kill,outline,undo}.rs`, `crates/en-app/tests/refile_both_open.rs` (new),
`crates/en-app/tests/refile_open.rs`, `crates/en-editor/tests/outline.rs`.
Spec: plan 5 Task 12a-3, Builder's calls "Undo", Global Constraints, Review Focus 1-3, the four-case table, "Buffer
changes are computed live", "Waiting", Messages, Shared interfaces (en-editor); architect-1 finding 4; review
139-review-1 (minors).

Bar: blocking = breaks behaviour or tests, or the safety boundary (every user-file write through the atomic door or
`save_file` with the hash check never skipped; Emacs locks and pauses honoured; never lost: the subtree is on disk in
the target before its removal can reach disk in the source, duplication the only allowed failure; tests write only in
tempdirs). Everything else is a minor.

Read only. No build or gate run (the coordinator ran the gate).

## Verdict: APPROVED WITH MINORS

No blocking findings.

## What was checked

- **Routing.** `move_heading`'s (Some, Some) arm now goes to `move_both_open`. The same-file case is still caught
  first by `from.path == to.path()`.
- **Preflight, both sides.** `buffer_pre` runs for S and then T on the main thread: no pause (a pending deletion is
  `Pause::Conflict(Missing)`), not `saving`, not lossy, not read-only, basis `== Buffer(version)`, and the guard. One
  `background_spawn` then runs `verify` and a fresh `emacs_lock` for both paths. The cached `FileState.lock` is never
  used. `apply_both_target` re-runs `buffer_ready` (`buffer_checked` + `buffer_live`) for both sides in the turn that
  changes T. A failure there is `Refused`, and nothing has changed yet.
- **S untouched until T's save returns `Saved`.** In `apply_both_target`, S is only read: `resolve`,
  `extract_subtree` and the narrowing check run on S's live document. Only T's buffer changes, through
  `arrive_in_buffer` (`apply_arrival`, then `fold_heads`, then `OutlineChanged`), and `save_file(T, Refile)` is called
  in that same turn. `apply_both_removal` runs only after the task resolves. Anything other than `SaveResult::Saved`
  gives "is now in T (not saved: …) and still in S" without touching S, so a `Paused` T save is not waited on
  ("Waiting"). A `Paused` from a save already in flight cannot happen, because `saving` was re-checked in the turn
  that dispatched the save.
- **S's removal is computed live.** In one `this.update`, `buffer_live(S)` checks version, pause and `saving`. Then
  `remove_in_buffer` re-runs `extract_subtree` on S's live document, re-checks the narrowing, applies the removal as
  one `EditKind::Op`, and calls `save_file(S, Refile)`. A version change (the typing race) or a save in flight gives
  `Duplicated` with the Messages text, and S's buffer keeps `X`. No splice computed in an earlier turn is applied.
- **Failures after T is on disk** are all duplications:
  - A lock or a disk change that appears in S during T's save makes `save_file(S)` land `Paused` (Locked/Conflict),
    so the result is `Duplicated`. S's disk still has `X`; only S's buffer lacks it.
  - A failed S write: S's disk still has `X`.
- **`EditKind::Arrival`.**
  - It is not in `record`'s `mergeable` set, so it never merges, and later typing cannot merge into it (`top.kind`
    differs and `open` is false).
  - `set_note` tags the newest entry. `apply` always records non-undo kinds, and `trim` never drops the last entry,
    so the note lands on the arrival.
  - `step(back)` applies the inverse, moves the entry (note intact) to redo, then calls `keep_killed`: the forward
    inserts go on the kill ring and the clipboard, with `chain` reset. It also emits the note as `Message`.
  - If `apply` is refused (read-only), it returns before the kill and nothing is removed.
  - Redo re-applies the forward splices, and a second undo kills again.
- **`apply_arrival` is used for every insert into an open target.** That covers both this row and 12a-2's
  "buffer T, disk S" row (`apply_open_target` now calls the shared `arrive_in_buffer`).
- **Undo in T while T's save is in flight.** T's snapshot (with `X`) lands as `Saved`, and S's removal goes ahead, so
  the result is `Moved`. `X` is then on T's disk until T's autosave, and on the kill ring and the clipboard. This is
  the designed semantics (Builder's calls "Undo"), not a finding.
- **Autosave off.** `save_file` never reads `settings.autosave`, so `Why::Refile` saves both files.
  `autosave_off_still_saves_both` confirms the outcome.
- **The "also saved" note.** `BufSide.dirty` is `is_dirty()` at preflight. It is appended only on `Moved`: T in
  12a-2's open-target row, S in the open-source row, and both in `both_done`.
- **The undo-arrival echo** is built by the engine: `Undo removed <title>, which was moved here from <source name>;
  it is on the kill ring (<key_label(preset, editor::paste)>)`. This matches Messages.
- **Tests vs Step 1.** All seven named tests exist and match their bullets, including `arrival_undo_is_one_step` in
  `en-editor/tests/outline.rs`, which checks the kill ring head, the clipboard, the note and redo. The 0555
  `set_permissions` lines and every write and `create_dir_all` are in tempdirs and marked `// gate: allowed`.
  `saving.rs` is listed in the task's files but is untouched; that is fine, since `Why::Refile` predates this task.
- **139 carried forward.**
  - Fixed: minor 1 (`Local::Folded` is asserted and `X` has a body); minor 2 (`buffer_ready` maps a pre-write live
    mismatch to `STALE`, and the opened-during-move reason now reads "it was opened during the move"); minor 8 (the
    `let Some(idx)` form).
  - Still open: 3, 4, 5, 7.
  - Minor 6: see minor 1 below.

## Minors

1. **A source tab closed or reopened during T's save is not detected, and the new "it was closed" branch is dead.**
   `Workspace::files` is never removed on tab close: the only `files.insert` is in `workspace.rs:2148`, and there is
   no remove. So `buffer_live`'s `ok_or_else(|| "it was closed")` cannot fire, and 139 minor 6 is only half-fixed.
   - Close during T's save: `remove_in_buffer` changes the orphaned `BufSide.ed`. Then `save_file(S)` gives
     `Refused("a.org is not open")`, and the result is `Duplicated`. Safe, and the echo is right.
   - Close and reopen: the reopen inserts a fresh `FileState`, and the version check reads the old entity, so the
     removal goes to the orphan. If the new tab is clean, `save_file` gives `Clean`, and the echo reads `a.org was
     not saved (saved)`. If the new tab is dirty, `save_file` saves it, the result is `Moved` and the echo says moved,
     while S's disk still has `X`.
   - Both cases are duplications, never a loss, so this is not blocking.
   - Fix: in `buffer_live`, also require `find_tab_editor(&b.path) == Some(b.ed)` (entity id). That covers 12a-2's
     open-source removal too.
2. **Echo wording.**
   - With both buffers dirty, the note reads `(also saved other changes in b.org and a.org)`. Messages has a single
     `<name>`; joining is reasonable, but no test has S dirty.
   - `buffer_ready` maps every live mismatch to `STALE`, including `saving`. So a save that starts between the
     preflight and the apply reads `The outline changed; nothing was moved`, not `<name> is being saved; try again`.
   - The `Duplicated` reason for a lock or conflict pause on S is just `paused` (12a-2's `result_reason`).
3. **`dirty` is captured at `buffer_pre`.** An autosave that lands during the background `verify` would fail the live
   re-check anyway (`saving`, then a changed `expect`), so a wrong note can only appear in a narrow window. Cosmetic.
4. **The arrival note is fixed at move time.** If the user changes the preset before undoing, the paste key in the
   note is stale.
5. **The killed text can carry a leading newline.** `place_at` prepends the file's newline when T does not end in one
   (`lead`). `step` kills the concatenated forward inserts, so the ring entry then starts with an empty line and a
   yank adds a blank line. Killing the inverse's removed range, or trimming one leading newline, would match the
   subtree exactly.
6. **Test strength.**
   - `both_open_source_removal_waits_for_target_save`'s hook runs when T's save is dispatched, not when it lands, and
     the order check is the engine's own `write_log`. Checking `b.org`'s disk inside a hook placed right before
     `remove_in_buffer` would prove "T on disk before S changes" by observation.
   - `typing_in_source_during_target_save_duplicates` does not assert `a.org`'s disk still has `X`.
   - No `refile_both_open` test asserts that the arrival is folded; that is covered only through the shared
     `arrive_in_buffer`, via `refile_open`.
   - The 0555 tests restore permissions only on the success path (138 minor 2).
7. **Thread-local test hooks** (`AFTER_TARGET`, like `BEFORE_DOOR`) are never cleared. This is fine under the default
   thread-per-test harness, but a `set_after_target_applied` that is not reset would leak into a later test sharing a
   thread.
