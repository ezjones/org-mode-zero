# Review: Plan 7 branch review (#197), `loop/plan7-agenda-capture` against `main`

Diff: `git diff main...HEAD` (59 commits). Scope: the cross-task seams named in the brief (capture with dirty open
buffers, closed-file door writes, draft handling, stale agenda rows, key tables per preset, motion events), checked
against the plan's Review Focus (9 items) and "The safety boundary". The per-task reviews (178, 179, 183, 185, 189,
190, 194, 195) are not redone; their minors stay in their own ledgers.

Bar: blocking = breaks behaviour, tests, or the plan's safety boundary. Everything else is a minor.

Runs (`CARGO_TARGET_DIR=~/.cache/emacsnext/target RUSTFLAGS="-D warnings" WAYLAND_DISPLAY= EMACSNEXT_WRITE_GUARD=1`):
`cargo test -p en-ext --test keys` 45 passed; `cargo test -p en-app --test capture_draft --test capture_file` 7 + 16
passed.

## What holds

- **Focus 2, dirty open target.** `capture_into_buffer` (`capture_file.rs:447`) re-runs the checks and applies the
  insert from the live document in one turn as one `apply_op`. It calls `save_file` only when `!dirty`
  (`capture_file.rs:589`). `app::save` in the panel goes to `capture_finalize` (`commands.rs`, `capture_focused`).
  `finish_minibuffer` (`workspace.rs:1053`) restores the prior focus before `accept`, so M-x `save-buffer` from the
  panel also files the capture and does not save the tab.
- **Focus 3, an open file is never written through the door.** Both door writers (`capture_file.rs:194`,
  `agenda_actions.rs:457`) re-check `find_tab || pending` after the `before_door` seam. A tab that opens later holds
  the old bytes and its own `FileState.expect`, so its next save is a conflict.
- **Focus 4, stale rows.** After the 194 fix, `todo_start` refuses while `landed != serial` and when the olpath at the
  offset differs. Every place that swaps `self.agenda` calls `rebuild_rows`, and so `agenda_refresh`, in the same
  turn: `closed_entry_landed`, `entry_landed`, `index_landed` and `retarget_index`. So no window exists where the
  index has moved and the shown rows look current. An Emacs change to a closed file does not update the index (only
  the corpus, `workspace.rs:630`), but the commit load's `len`/`mtime` basis check refuses it and refreshes the entry.
- **Focus 8, keys.**
  - `capture::abort` has rows only in `CapturePanel`.
  - No `OrgEditor` row is added, and no other row uses `ctrl-c ctrl-k`.
  - Windows has no `ctrl-x`/`ctrl-c` prefix.
  - `ctrl-alt-c` belongs only to `editor::ctrl_c_ctrl_c`.
  - The agenda rows are single keys in `Agenda`, with no `escape` row.
  - `no_conflicts`, `no_shadowing` and `no_prefix_clash` pass.
- **Focus 9, motion.** Each of the four emits comes after its state change:
  - `CaptureOpened` after the phase is `Open` (`capture.rs:326`).
  - `CaptureFiled` after `Filed`, the counter and the echo (`capture_file.rs:389`).
  - `CaptureAborted` after `Cancelled` (`capture.rs:258`, `:449`).
  - `AgendaViewChanged` after the view is set and the rebuild requested (`agenda_view.rs:549`).
  No variant is added. The type is the existing `en_editor::MotionEvent`.
- **The door.** The only user-file writers are `org_store::save` calls (`capture_file.rs:208`,
  `agenda_actions.rs:397`, plan 5's `outline_move.rs`) and `save_file`. Drafts go through `AppData::write`/`remove`.

## Findings

1. **BLOCKING: two door writes to one closed file can overlap, and the second silently drops the first.**
   - `org_store::save` (`org-store/src/lib.rs:170-176`) is `check` then `write_atomic` (temp, fsync, rename). Nothing
     serialises calls per path.
   - Plan 7 adds two door writers for closed files, and each runs on `background_spawn`:
     - the capture (`capture_file.rs:207`);
     - the agenda state change (`agenda_actions.rs:396`).
     Plan 5's closed moves (`outline_move.rs:492/593/751/930`) are a third.
   - Neither new writer refuses a door write that is already in flight:
     - `capture_plan` (`capture_file.rs:235`) has no in-flight check.
     - `todo_closed` (`agenda_actions.rs:305`) and `todo_plan` read only `FileState.saving`/`moving`. Those flags are
       set only by `save_file` and file moves, never by a door write. `FileState` is also never removed when a tab
       closes (no `files.remove` in en-app), so for a once-open file the check reads stale state.
   - Example: `t`, `n`, `t` on two rows of one closed file. Or `t` on a `tasks.org` row while a capture into closed
     `tasks.org` is `Filing`. Both loads see disk D0, and both `check`s pass against `Expect::File(D0)` if the second
     runs before the first rename (the fsync window, which is wide on `\\wsl.localhost`). The later rename wins.
   - When the agenda write lands last, the capture had already reached `Filed`: the panel is gone and the draft was
     deleted (`capture_file.rs:361`), so the captured text is lost. When the capture lands last, the TODO change is
     reverted after `Changed` was echoed.
   - This breaks the Global Constraint ("a save in flight is refused before the first write") and the safety boundary
     ("not saving, disk equal to what the write was computed from"). Review 194 finding 3 deferred it to this review.
   - Fix:
     - Keep one per-path in-flight set on `Workspace`. Insert the path in the same main-thread turn as the last check
       (before the `background_spawn` of the save), and remove it when the result lands, in every outcome.
     - Refuse with `<name> is being saved; try again` in `capture_plan`/`capture_file`, in `todo_closed` and in
       `todo_plan` (after the prompts). Ideally also in plan 5's `preflight_disk`, so the three writers share it.
     - Test: hold the first write at `set_during_door_write`/`before_door`, start the second, and assert it is refused
       and both changes end up on disk after a retry.
2. **BLOCKING: an unanswered startup draft is overwritten or deleted by the next capture.**
   - `draft_offer_start` (`capture_draft.rs:120-143`) keeps the offer only in `capture.offer`, and its `Request` has
     no `restore`. If the question is dismissed (Escape, or another minibuffer replaces it), the draft stays on disk
     unanswered.
   - `capture_start`/`capture_pick` check only the phase (`capture_busy`, `capture.rs:160`), not `capture.offer`. So a
     new capture opens, and every draft hook writes or removes the one `capture-draft.json`:
     - `draft_edited` after 500 ms, and `draft_filing` (`capture_draft.rs:65-70`), overwrite it;
     - `capture_abort_now` (`capture.rs:435`) and `draft_filed` remove it.
   - Scenario: a crash leaves a draft; on restart the user presses Escape at "Resume the unfinished capture?", then
     `C-c c` and types (or `C-c C-k`). The old draft's text is gone from disk without being filed. This breaks
     "Capture never loses text" and "the captured text leaves … its draft only after it is in that buffer or on disk".
   - Fix (any one, plus a test):
     - Refuse or re-ask the offer in `capture_start`/`capture_pick` while `capture.offer.is_some()`.
     - Make Escape on the offer mean "keep and ask again".
     - Write a new capture's draft under a different name while an older draft is unanswered.
3. **Minor: after a capture into a dirty buffer, a crash loses the text.**
   - `capture_filed` calls `draft_filed()` for the buffer path too (`capture_file.rs:361`). The text is then only in
     the unsaved buffer until autosave (2 s), or until a manual save when `autosave` is off.
   - The safety boundary allows this ("in that buffer"). Review Focus 1 says "a crash at any point leaves the text in
     the draft or in the file", so the plan contradicts itself.
   - Either record this in the ledger, or keep the draft until the target's next successful save.
4. **Minor: quitting with the panel open does not flush the draft.**
   - `quit_or_close` (`saving.rs:593`) looks only at dirty tabs. An orderly quit within 500 ms of the last keystroke
     drops that typing, although the earlier draft survives and is offered at the next start.
   - A synchronous `draft_write` in `quit_or_close`/`remember_all` closes this.
5. **Minor: M-x `editor::…` commands from inside the panel act on the tab.**
   - `run_command` (`workspace.rs:712-715`) focuses `self.editor`, the tab's editor, for any `editor::` id.
   - So M-x `org-ctrl-c-ctrl-c` or `org-refile` typed from the panel runs on the tab underneath, not as the capture
     arm.
   - The named commands `org-capture-finalize`/`-refile`/`-kill` and the keys work. Nothing is lost, because refile
     still asks for a target.
6. **Minor, merge hazard (outside the `main...HEAD` diff; `main` is 24 commits ahead):**
   - `git merge-tree` shows conflicts in `crates/en-app/src/workspace.rs`, `crates/en-ext/tests/keys.rs` and
     `crates/org-index/src/entry.rs`.
   - Both sides independently raised the cache `VERSION` from 2 to 3, and `cache.rs` auto-merges without a conflict.
     A cache written by this branch's build passes the merged header check. `main`'s new `icon`/`color` fields are
     `Option` and load as `None`, so unchanged files show no icon or colour until they are edited.
   - At the merge, set `VERSION = 4`, then rerun `en-ext --test keys`, the `org-index` tests and `tools/gate.sh
     --full`.
   - `main` also adds a closed-file door writer (`crates/en-app/src/file_style.rs:317`, `org_store::save`). Once
     merged, it is one more writer for finding 1's set to cover.
7. **Ledger pointers (not restated):** 178 (1-9), 179 (1-7), 183 (2-11), 185 (2-11), 189 (2-11; 10c, `Io` from
   `metadata` after a successful rename, gives a duplicate-entry risk), 190 (1-8; 6, autosave saving a dirty target),
   194 (2, 4-10), 195 (1-6).

## Verdict

CHANGES REQUIRED: findings 1 and 2. Each needs a narrow fix and a test. Findings 3 to 7 are minors for the ledger.

## Fix check (`git diff 3dceaed..HEAD`: f17857f tests, 7ca5f0e fix)

Runs: `cargo test -p en-app --test door_overlap --test capture_draft` gives 1 + 8 passed (same env as above).

1. **Finding 1: FIXED.**
   - `Workspace.door_writes` is one per-path set. `door_begin` (`outline_move.rs:543`) does the opened check, then
     refuses `<name> is being saved; try again` if the path is in flight, then inserts every path. All of this runs in
     the same main-thread update that dispatches the `background_spawn` of the save. On a refusal nothing is
     inserted.
   - It covers every closed-file door writer on this branch (`org_store::save`/`save_pair` in en-app, apart from
     `save_file`):
     - capture (`capture_file.rs:195`);
     - agenda state change (`agenda_actions.rs:457`, plus an early check in `todo_closed:305`);
     - plan 5's `plan_same`, `plan_pair` (both paths), `plan_open_source` and `open_target_saved`.
   - `door_end` is the first statement of each result handler: `capture_written`, `todo_written`, `same_written`,
     `pair_written`, `open_source_removal` and `open_target_source_written`. So the set is released in every outcome
     (`Ok` or `Err`).
   - Between begin and end there is no early return except an `update` `Err`. That `Err` means the workspace is gone,
     so a leaked entry does not matter.
   - The `door_overlap` test holds the capture's write at the during-door seam, starts an agenda change, sees it
     refused, then retries after the landing; both changes end up on disk.
   - When `main` merges, `file_style.rs:317` must call `door_begin`/`door_end` too (finding 6).
2. **Finding 2: FIXED.**
   - `capture_busy` (`capture.rs:160`), which both `capture_start` and `capture_pick` call (`capture_open`'s only
     entry), re-asks the offer while `capture.offer.is_some()` and opens nothing. So no draft hook can write or remove
     `capture-draft.json` until the question is answered.
   - The `unanswered_offer_keeps_the_old_draft` test checks that the phase stays `Closed`, the offer is still pending
     and the draft bytes are unchanged after 1 s.
3. **New minors (not blocking):**
   - a. `capture_draft_resume` takes the offer (`capture_draft.rs:157`) before the template lookup. When the template
     is gone, it says "the draft is kept" but clears `offer`, so the next capture can overwrite that draft. This is
     outside the finding's scenario and needs a template deleted between the crash and the restart. Fix: look up the
     template before the `take()`.
   - b. When `open_target_saved` (`outline_move.rs:1007`) is refused for an in-flight write, it still echoes "(it was
     opened during the move)". The outcome (`Duplicated`, nothing lost) is right; only the wording is off.

Verdict: findings 1 and 2 FIXED; no new blocking issue.
