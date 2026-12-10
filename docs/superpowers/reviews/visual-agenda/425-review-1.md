# Review 1: #425 quick capture finish (branch loop/visual-agenda)

Scope: `git diff 0f12819..HEAD` (3a84844..674bff2) in full, plus the branch's writer paths (`agenda_bulk.rs`, #422)
checked again for threads and writes. Review 1 of #423 and its fix check are not redone. Known and accepted, not
raised: template key `alt-t`, the sync `org_store::load` in `quick_capture_reopen`, the toast not removed on main
close. Tests: `cargo nextest run -p en-app --profile task -E 'test(/quick|capture|bulk/)'` gives 94 passed. The
gate's `last-pass-sha` is HEAD (674bff2).

Bar: blocking means it breaks behaviour or tests, loses or corrupts user data, or breaks the one-door or safety rule.
Everything else is a ledgered minor.

## Checked and fine

- **Door Undo, safety.** It runs only when no buffer holds the file. `door_begin` refuses a tab that is already
  open or pending, and marks the path in flight so another door write is refused. A tab opened during the flight is
  caught by that tab's own `Expect`, as the comment in `capture_file` says. Off the UI thread it does one `load` and refuses on a lossy file or
  a hash other than the capture's. `org_store::save` then writes with `Expect::File(that load)` and `ignore_lock:
  false`, so the hash re-check, the Emacs lock and the write guard all hold. `door_end` runs on every outcome. The
  bytes written are the exact pre-capture text from the one load the capture used, so the revert is byte-exact. No
  new writer.
- **Open-buffer Undo.** It refuses when the buffer version differs from the recorded one, so it undoes exactly one
  step. But see 3 for when that version is recorded.
- **Target picker.** `dest_job` snapshots the index and open documents on the UI thread. The candidates are built
  and filtered on `background_spawn`, and a superseded search is dropped by `target_gen`. The closure holds no
  entity.
  - Filing is `FileTarget::Refile`, so `capture_plan` and `capture_apply_buffer` check the `Basis`. A closed file
    needs disk len and mtime. An open file needs the buffer version. A basis of the wrong kind refuses, as when the
    file opened or closed since the search. `refile_place` finds by offset plus outline path and never by path
    alone.
- **Hide during filing.** `quick_submit` takes the form first, so a hide has nothing to rewrite. A refusal restores
  the form if the window is up. If the window was hidden, the draft that `quick_capture_hide` wrote at submit is
  rewritten by `draft_refused` with `filing: None`. The hotkey refuses while the phase is `Filing`, so the form
  cannot be re-opened during the flight.
- **Hotkey during the panel's prompts.** `capture_start` sets `Opening` before the prompts, and the hotkey refuses
  in `Opening`. The panel's draft cannot be taken.
- **Open lands on the entry.** `quick_note_entry` takes the capture's own `entry_at`. The test asserts the caret.
- **Keys.** The rows are in `en-ext` under `QuickCapture > Input` for all three presets, and CLAUDE.md lists the
  context. `quick.rs` spells no key string, and the hint text comes from `key_label`.
- **Taskbar.** The claim is verified: gpui-fast-windows `window.rs:500` gives a popup
  `WS_EX_TOOLWINDOW | WS_EX_TOPMOST`.
- **No-raise test can fail now.** The test platform's `activate` sets the active window, so a raise of the main
  window from anywhere would flip `is_window_active`.
- **`agenda_bulk.rs` (#422).**
  - The closed path does one load, checks the `Basis`, the lock, lossiness and the guard, uses `door_begin` and
    `door_end`, and calls `entry_after_write` after the write.
  - The open path makes one buffer edit and one undo step, refuses across narrowing, and never saves.
  - Outline-path re-finding in refile is review 1 #9, already ledgered.

## Findings

1. **BLOCKING: the double-filing guard does not cover the crash window it exists for.**
   - `quick_draft_filed(&disk.hash)` runs in `capture_written`, in the same main-thread turn as `capture_filed` →
     `draft_filed`, with no await between them. The hash is on disk only between two consecutive synchronous
     app-data calls.
   - The real window is the hop between the background `org_store::save` landing and that main-thread update.
     During the hop the draft holds `filing: Some(rel)` and `filed: None`. A crash there leaves a draft that
     `quick_capture_reopen` restores silently. There is no "may already be in X" warning, so the user files it
     again.
   - The open-buffer path (`capture_into_buffer`, clean buffer then `save_file` awaited before `capture_filed`)
     never records `filed` at all.
   - `a_crash_after_the_write_does_not_file_twice` passes only because the seam fires after the hash was already
     recorded. It does not exercise the window.
   - Fix direction:
     - Record the expected hash before the write is dispatched: `org_store::hash(plan.text.as_bytes())` in the door
       path, before `background_spawn(save)`; the blake3 of the buffer text right after `apply_op` in the clean
       open-buffer path.
     - Write it into the quick draft (`AppData::write`) synchronously, before the write.
     - On reopen, a matching file drops the draft as now. When `filing` is set but the hash does not match, restore
       the draft and say "This capture may already be in {rel}".
   - Test: set a seam that stops right after the door write returns, before `capture_written`. Restart: the draft
     is dropped, and the file holds the entry once.

2. **BLOCKING: Undo into a closed file leaves the index, agenda, TODOs view and sidebar showing the undone entry.**
   - The undo's `save` result is dropped (`.map(|_| ())`). Neither `entry_after_write` nor `log_write(..,
     Via::Door)` is called.
   - Every other door writer calls both: the capture in `capture_written`, `agenda_bulk::bulk_closed`, and
     outline_move's `refresh_closed`.
   - The watcher does not help. `file_changed` refreshes only the search corpus and open files, and
     `Index::set_entry` has no caller on this path.
   - `start_index` runs only at start, on a root switch, on a setting change and on a reload, never on focus or
     when the agenda opens.
   - So after "Capture undone", the entry stays listed until something re-reads that file. The first refused door
     action on it does (`bulk_plan_closed` refreshes before refusing), and so does a re-index.
   - Acting on that entry, or on any heading of that file, is refused once as "changed on disk" by the stale basis.
     That is data-safe, but the new feature visibly does not work: "Capture undone" shows while the entry is still
     in the agenda.
   - Fix: return the `Disk` from the job. On `Ok`, call `log_write(&door.full, Via::Door)` and
     `w.entry_after_write(&door.full, door.before.as_str().into(), &disk, cx)`.
   - Test: in `undo_into_a_closed_file_reverts_it_and_refuses_when_it_changed`, assert that the index entry for
     `tasks.org` has no "pay rent" heading after the undo.

3. **Minor: open-buffer Undo records the version late.**
   - `quick_show_toast` reads the buffer version several task hops after `capture_apply_buffer`: the save await
     plus the `quick_submit` continuation.
   - An edit to that buffer in between (another view, an agenda action) is taken as the
     capture's version, and Undo would then undo that edit instead.
   - Likewise, if the file is opened in a tab between a door write and the toast, `version` is `Some` for a fresh
     buffer with no undo history. Undo then says "Capture undone" and does nothing, while the door undo is
     discarded.
   - Fix: record the buffer version in `capture_apply_buffer` right after `apply_op`, next to `quick_note_entry`.
     Mark which path filed, rather than re-deriving it at toast time.

4. **Minor (verify by hand): Tab no longer moves between fields in the full form.**
   - The old handler acted on Tab only when `!self.full`. The `quick::expand` row now fires in every field, the
     Target input included.
   - In `Full` mode, `f.tab()` is a no-op, but the action is handled. Root's `tab` → `focus_next` (gpui-base
     `root.rs:44`) is then never reached.
   - Fix: in the `quick::Expand` listener, call `cx.propagate()` when the form is already `Full`.

5. **Minor: a refusal that is ready at once can lose the text if the window hides in the same hop.**
   - `quick_submit` takes the form, then `quick_capture_file` can return `Task::ready(Refused)` before
     `quick_capture_hide` has written a draft. That happens on the phase/offer check or on a
     `quick_capture_text` error.
   - A focus-loss hide that lands before the continuation finds `form: None`, so no draft is written and no
     restore happens.
   - The window is narrow. Fix: put the form back synchronously on a ready refusal, or write the draft before the
     early checks.

6. **Minor: switching template while a filing is in flight.**
   - If `alt-t <key>` reaches `quick_switch` while the form is out for filing, it creates a fresh form. A refusal
     then does not restore the original, and a later hide of the untouched new form removes the quick draft that
     holds the refused text.
   - This is probably unreachable, because the view renders an empty `div` (no key context or handlers) while
     the form is out. Make `quick_switch` a no-op while `capture.phase` is `Filing`.
   - Related cosmetic: the window is blank during the flight, which is visible on slow roots
     (`\\wsl.localhost`).

7. **Minor: UI-thread work per keystroke and per press.**
   - `dest_job` clones the whole index file map, and every open tab's `Document`, on the UI thread for each
     keystroke in the Target input. The other pickers do this once per open. Snapshot once when the window opens,
     and filter per keystroke.
   - `quick_env` walks every indexed heading's tags on the UI thread at each hotkey press.

8. **Minor: target picker state.**
   - `target_hits` is not cleared on show or template switch, so a re-opened window lists the last session's hits.
   - The picked destination is not kept in the draft. After hide/reopen, or a refusal while hidden, the capture
     goes to the template's target. The `->` line does show it.

9. **Minor: the new early return in `capture_open` leaves `capture.phase` at `Opening`.**
   - It is unreachable today, because the hotkey refuses during `Opening`. If it is ever reached, both capture
     paths are blocked for the session.
   - Set `Closed` and clear `template`/`answers` there, as `capture_abort_prompt` does.

10. **Minor (#422): `agenda_bulk::plan` skips a heading whose op fails without reporting it.**
    - That heading is in neither `changed` nor `refused`, so the echo under-reports.
    - Push a refusal with the heading's title.

CHANGES REQUIRED

## Fix check

Scope: findings 1 and 2 only, against `git diff cbae687..HEAD` (2d4aabe, 3385c08). Tests:
`cargo nextest run -p en-app --profile task -E 'test(/crash|undo_into_a_closed|does_not_match/)'` gives 6 passed.

1. **Fixed.**
   - Door path: `org_store::hash(plan.text)` goes into the quick draft (`quick_draft_filed`, sync `AppData::write`)
     before `during_door` and `background_spawn(save)`. The old post-write recording in `capture_written` is gone.
   - Open-buffer path: right after `apply_op`, when the buffer was clean, the hash of `e.text(cx)` is recorded
     before `save_file` is called. `save_file` writes that same `e.text(cx)`, so the hashes agree.
   - `draft_filing` (line 169) runs before both paths, so `quick_draft_filed`'s `filing.is_some()` filter holds.
   - Reopen: a matching hash drops the draft. Any other state with `filing` set restores it with "This capture may
     already be in {rel}".
   - The new seam `crash_before_written` stops at the top of `capture_written`, which is the real window.
     `a_crash_between_the_save_and_the_bookkeeping_does_not_file_twice` checks that the draft is dropped and the
     entry is in the file once. `a_filing_whose_file_does_not_match_is_restored_with_a_warning` checks the other
     branch.
   - The open-buffer window has no seam test. The code path is direct, so this is not blocking.
2. **Fixed.** The undo job now returns the `Disk`. On `Ok` it calls `log_write(&door.full, Via::Door)` and
   `entry_after_write(&door.full, door.before, &disk, cx)` before the echo. The test asserts that the index has
   "pay rent" before the undo and does not have it after.

APPROVED
