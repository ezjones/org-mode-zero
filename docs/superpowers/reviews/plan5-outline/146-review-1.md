# Review: #146, Plan 5 branch review (round 1)

Range: `loop/plan4-editing..HEAD` (95 commits, branch `loop/plan5-outline` at 42a59a3).
Spec: plan 5 Global Constraints and Review Focus 1-9; CLAUDE.md plan 5 rules.

Bar: a finding blocks only if it breaks behaviour or tests, or breaks the safety boundary: a user's subtree or file
is never lost, and nothing is written without the hash check. Everything else is a minor.

This was a read-only review. I ran no build or gate (the full gate already passed). I read `org-store`
(`lib.rs` `check`/`save_pair`, `rename.rs`, `atomic.rs`), `en-app/src/{outline_move, refile_ui, file_move, links,
reveal, saving, which_key}.rs`, `workspace.rs` (`retarget_path`, `indexed_version`), `en-editor/src/{outline, undo,
kill}.rs`, `org-core/src/ops/move_to.rs`, `org-core/src/outline.rs` `heading_matching`, the `en-ext` key table diff
and `tools/gate.sh`. All the test names Review Focus lists exist. `prefix_survives_hint` was renamed
`prefix_hint_before_timeout`, as Task 11 Step 1 says to do when the probe fails.

## What holds (Review Focus)

1. **Never lost.**
   - **Two closed files.** `save_pair` runs `check()` on both files before the first write. `save` checks each file
     again, and the target is written first. `FirstOnly` gives the "now in both" echo.
   - **One open side.** The order is the target first: the door write or the target's `save_file`. The source
     changes only after the target's `Saved`, through `buffer_live`, which re-checks the version, the pause and
     `saving`. The removal is computed from the live buffer in that same turn.
   - **Both open.** The removal in S waits for T's `Saved`. Typing or an autosave in S in the meantime gives
     `Duplicated`.
   - **Every failure** after the first write ends in `Duplicated` with the subtree in both files.
2. **The right heading.**
   - `resolve` uses `heading_matching`: an exact `line_start` binary search, then the outline path is compared.
   - A `Buffer` basis is compared with `e.version()` in the turn the change is applied. A `Disk` basis is compared
     with the load's len and mtime, and a mismatch refreshes the entry from that load.
   - The refile picker re-checks the editor's version on accept.
   - `index_done` clears `indexed_version`.
3. **Hash check.**
   - Every door write carries `Expect::File(load.disk)` and runs `org_store::save` or `save_pair`.
   - An open file is written only through `save_file` (`Why::Refile`, the lock is not ignored, and it is paused by a
     conflict or lock). `opened_since` blocks door writes to a file that has a tab or is pending.
   - The gate grep adds `renameat2`, `MoveFileEx` and `rename.rs`.
4. **File moves.**
   - `renameat2(RENAME_NOREPLACE)`. If that is unsupported it falls back to `hard_link`, which also refuses an
     existing name. Windows uses `MoveFileExW(…, 0)`: no replace, no copy.
   - EXDEV (18) and ERROR_NOT_SAME_DEVICE (17) map to `OtherVolume`.
   - The root check uses the canonical parent, and the guard checks both paths.
   - While the rename runs, `moving` queues saves and ignores watcher events.
   - `retarget_path` moves the file state, the tab or editor path, the idle timers, fold memory, history and the
     sidebar.
   - Autosave reads the editor's path when its timer fires.
5. **Org structure.** `move_to` refuses `IntoOwnSubtree`. A cross-file insert converts line endings to the
   target's (`prepare(.., true)`). Removal starts at `line_start`, so the BOM stays. The goldens cover the rest.
6. **Fold state and undo.**
   - `apply_moved` carries `head_folds` and checks narrowing. An arrival is folded.
   - `Arrival` never merges, and undoing it pushes the subtree to the kill ring and the clipboard.
7. **Links.**
   - Only `http(s)` reaches the opener as a URL: one argv element, no shell. URLs with whitespace, control
     characters or `"` are refused.
   - A non-Org file opens only when both the link path and its canonical path are regular files with allow-listed
     extensions. Anything else is revealed.
   - `elisp:`, `shell:` and other unknown types only echo.
8. **Keys.**
   - The rows match the plan's table, and `alt-enter` is zen in all three presets.
   - Emacs back and forward moved to `alt-[` and `alt-]`, and `C-RET` / `C-c RET` make a new heading.
   - No Windows row begins with `ctrl-x` or `ctrl-c`.
9. **Which-key** only reads pending input. Tests cover the chord completing after the hint and `C-g` dismissing it.

No blocking findings.

## Minors

1. **Sidebar drag can re-map to a different heading (Focus 2, edge case).** `DragState` remembers `(olpath, nth)`
   from the rows as drawn. `sidebar_drag_start` then refreshes a dirty buffer's entry, and `drag_key` takes the
   `nth` heading with that olpath from the refreshed entry. Suppose two headings share the same full olpath (for
   example two top-level `* Notes`) and the user typed a third one above them less than about 2 s earlier. The
   refreshed entry then gives `nth` = the user's first `Notes`, not the row they grabbed. The basis then matches,
   so the wrong heading moves. It stays in the same buffer and one undo reverts it, so nothing is lost. The
   test uses titles that repeat under different parents, so it does not reach this case. Suggestion: if the
   refresh changed the entry's heading list before the carried row, refuse with STALE instead of re-mapping.
2. **The which-key hint is visible for about 200 ms.** The delay is 800 ms, and GPUI drops the prefix at 1 s
   (`PENDING_INPUT_TIMEOUT`). A user who reads the panel before pressing a key loses the chord. This follows the
   plan's fallback, but GPUI offers `Window::set_pending_input_timeout_paused(owner, true, cx)`
   (gpui-pre 0.3.11 `window.rs:6613`, also in gpui-fast). Pausing the timeout while the panel shows would let the
   delay go back to 1,500 ms. Follow-up.
3. **A file move does not know about a door write in flight on a closed file.** `move_file_to` guards with
   `pending` or `FileState` only. An outline move's door write for that file may already be on the background
   executor. If the rename lands between `save`'s `verify` and `write_atomic`'s rename, `canonicalize` fails and
   the temp file is renamed onto the old path. The result is two files: the old path with the change and the new
   path with the original. Nothing is lost, but a removed file reappears. Opening a tab during an in-flight door
   write is the same kind of race, and there it ends in a conflict bar. Suggestion: a per-path "door write in
   flight" set that `move_file_to` and opening a file both refuse on.
4. **`buffer_pre` and `buffer_live` do not check `st.moving`.** A refile whose open side is being renamed goes
   ahead. That side's `save_file(Why::Refile)` returns `Paused` (queued), so the echo says "… is now in both …
   not saved (paused)". Then the queued save runs at the new path and completes the move, so the echo was wrong.
   Refusing while `moving` would match the "save in flight" rule.
5. **The `rename.rs` fallback can leave the file in both places without saying so.** If `hard_link` succeeds and
   `remove_file` fails, the file exists under both names and the echo is only `Could not move …: <io>`, which
   does not mention that. A moved relative symlink is not re-pointed, so it can dangle; that is the design ("moved,
   not resolved"). A later save sees `Missing` and writes nothing.
6. **Disk stats on the UI thread.** `links::follow_file` calls `exists`, `is_file` and `canonicalize`, and
   `prompt_move_file_of` calls `path.is_file()`, all on the main thread. The plan says every disk read runs on
   `background_spawn`. These are stats, not reads, but on a `\\wsl.localhost` root they can stall the UI.
7. **A `// gate: allowed` marker on an in-memory call.** `file_move.rs:218` puts the marker on
   `Corpus::remove_file`, which touches no disk. It works, but it weakens what the marker means. Consider
   renaming the in-memory method.
8. **Undoing an arrival while T's save is in flight (by design, noted).** The move goes on: T's disk already has
   the subtree from the save's snapshot, and S's removal follows. The next save of T then drops the subtree, and
   it is left only on the kill ring and clipboard. The echo says so, and this is the plan's accepted undo
   behaviour.

VERDICT: APPROVED
