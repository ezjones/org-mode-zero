# Review: #139, Plan 5 Task 12a-2, the move engine with one open side: target first, then source (round 1)

Diff: `f2bc092~1..c8d29ef` (f2bc092 tests, c8d29ef implementation): `crates/en-app/src/outline_move.rs`,
`crates/en-app/src/workspace.rs` (`pending` now `pub(crate)`), `crates/en-app/tests/refile_open.rs` (new).
Spec: plan 5 Task 12a-2, Global Constraints, Review Focus 1-3, the four-case table, "Buffer changes are computed live",
"Waiting", "A file opened during a move", Messages; architect-1 (findings 4 and 5); review 138-review-1 (minors).

Bar: blocking = breaks behaviour or tests, or the safety boundary (every user-file write through the atomic door or
`save_file` with the hash check never skipped; Emacs locks and pauses honoured; never lost: the subtree is on disk in
the target before its removal can reach disk in the source, duplication the only allowed failure; the guard; tests
write only in tempdirs). Everything else is a minor. Scope: 12a-2 only. The buffer-T/buffer-S row returning
`Refused("not yet")` is by design (12a-3). So are `EditKind::Op` for the arrival and undoing it in T removing the only
copy (architect-1 finding 4, fixed by `apply_arrival` in 12a-3).

Read only. No build or gate run (the coordinator runs the gate).

## Verdict: APPROVED WITH MINORS

No blocking findings.

## What was checked

- **Routing.** `move_heading` decides open or closed per side with `find_tab_editor` at call time. (None, None) goes
  to `save_pair` (12a-1), (Some, None) to `move_open_source`, (None, Some) to `move_open_target`, and (Some, Some)
  returns `Refused("not yet")`. An open file is never given to `org_store::save`. Its only route to disk is
  `save_file(_, Why::Refile)`, which runs `org_store::save` with `st.expect`, `ignore_lock: false` and the guard.
- **Buffer preflight** (`buffer_pre` + `buffer_checked`). Checks no pause (a pending deletion is
  `Pause::Conflict(Missing)`, so it is covered), not `saving`, not lossy, not read-only, basis `== Buffer(version)` (a
  mismatch runs `refresh_from_buffer`), and the guard. `verify(path, st.expect)` and a fresh `emacs_lock(path)` run
  in the same `background_spawn` as the other side's load, never the cached `FileState.lock`. The disk side gets
  `preflight_disk` (basis, lock, lossy, guard), as in 12a-1. All of this runs before any buffer change or write.
- **Disk T, buffer S** (`move_open_source`). The planning turn re-checks `buffer_live(S)` and computes T's new text
  from T's single load (`Expect::File(load.disk)`). It re-checks `opened_since(T)`, and only then does the door
  `save(T)` run off-thread. S's removal waits for `Ok` from that save. In that turn it re-checks `buffer_live`
  (version, `saving`, pause) and re-runs `extract_subtree` on S's live document. It checks the narrowing, applies the
  removal as one `EditKind::Op` step and calls `save_file(S, Refile)`. Any failure after T's write gives `Duplicated`
  with the Messages text. A door-write `Err` gives `Refused`, with nothing written. **The removal is never applied
  before T is on disk.**
- **Buffer T, disk S** (`move_open_target`). `buffer_live(T)` is re-checked, and the insert is computed from T's live
  document and applied in the same turn. It is folded with `fold_heads(k..k+n)`; `k` counts the headlines before the
  first splice, which is right for `Before`, `Into`, `FileTop` and a file with no final newline. Then
  `save_file(T, Refile)`. Only `SaveResult::Saved` goes on to `opened_since(S)` and the door `save(S)` with S's
  load-time expect. Anything else is "is now in T (not saved: …) and still in S", and S is untouched. The save is not
  waited on, as "Waiting" says. A `Paused` from an in-flight save cannot happen, because `saving` was re-checked in
  the same turn as the call.
- **Live splices.** No splice computed in an earlier turn is ever applied to a buffer. The S text in the buffer-T row
  comes from S's load, and that disk write is checked against the load's hash.
- **A file opened during a move.** `opened_since` now also checks `Workspace::pending`, so a file whose read is
  running counts as opened. That tightens 12a-1's closed paths too. It is re-checked on the main thread just before
  each door dispatch: before T's write in `plan_open_source` (gives `Refused`) and before S's write in
  `open_target_saved` (gives `Duplicated`).
- **Hooks and logs.** `before_door` runs outside `this.update`, so the test hook can re-enter `open_file`. `write_log`
  records `Door` when `save` returns `Ok` and `Buffer` only when `save_file` returns `Saved`. Index entries and
  sidebar rows refresh after each door write through `entry_after_write`, and for the buffer side through `landed` ->
  `refresh_after_save`.
- **Tests vs Step 1.** All seven named tests exist and match their bullets. Every `create_dir_all`, write,
  `set_permissions` and `symlink` line is in a tempdir and marked `// gate: allowed`, and nothing touches the user's
  org folders.

## Minors

1. **`open_target_closed_source` does not prove "arrives folded".** `head_folds(1..2).len() == 1` holds for any fold
   state once the file has two headings. Assert `folded[0].local == Local::Folded`, and give `X` a body line so the
   fold has something to hide. As written, a regression that drops `fold_heads` would pass.
2. **Echo text outside the Messages table.** If the buffer side changes between preflight and planning, before any
   write, the echo is `<name> changed during the move`, not the table's basis-mismatch text `The outline changed;
   nothing was moved`. Use `STALE` for the `Refused` case and keep the free text only as the `Duplicated` reason.
   Similarly, `open_target_saved`'s `Duplicated` reason is `<S> is being opened; try again`, and "try again" is
   misleading once the subtree is already in T.
3. **The S-side `opened_since` check comes only after T's save** in the buffer-T row. This follows the spec ("just
   before dispatching each door write"). But a file already in `pending` when the move starts could be refused
   before T's buffer changes, which gives `Refused` instead of a `Duplicated` the user then has to clean up.
4. **A source autosave during T's door write gives a spurious `Duplicated`.** An idle timer from a recent edit in S can
   start a save while T's write is running. Then `buffer_live(S)` sees `saving` and the move ends duplicated. This is
   safe by the bar and matches the spec ("not saving" in the live re-check). Holding S's idle timer for the length of
   the move would make it rarer.
5. **The index refresh for a buffer side that is not the active tab.** `OutlineChanged` is emitted inside the editor
   update, but the workspace subscribes only to the active editor (`editor_sub`). When the moving buffer is a
   background tab and its `save_file` does not land, its index entry, sidebar rows and `indexed_version` keep the
   old outline until the next refresh. That is self-healing: the next reference's basis mismatches, is refused and
   refreshes. Calling `refresh_from_buffer(path)` directly after each engine buffer change would make it exact.
6. **The removal's `Duplicated` reason when S's tab was closed mid-move.** `buffer_live` returns `STALE` when the file
   state is gone, so the echo reads `…: a.org was not saved (The outline changed; nothing was moved)`. Change the
   wording to something like `a.org was closed`.
7. **Carried from 138 (still open).** The undo bullet's "one `ctrl-/`" calls `e.undo(cx)` directly (138 minor 1). The
   0555 test checks a prefix and suffix and assumes a non-root user (138 minor 2). There is still no test that
   `save_file(_, Why::Refile)` is silent and not paused by an IME composition (138 minor 7); this task is its first
   caller. The guard check in `buffer_pre` and the O(file) `apply_splices` of S's text run on the main thread (138
   minors 9 and 11).
8. **Style.** `let (Some(idx), true) = (resolve(doc, from), true) else …` in `plan_open_source` is a
   `let Some(idx) = …` in disguise. `idx` is used only for `title_at`. `tab_opened_during_move_not_door_written` could
   also assert that `a.org`'s buffer is unchanged and that `write_log()` is empty.
