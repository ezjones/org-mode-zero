# Review: Plan 7 Task 13b (#195), agenda TODO state change in an open file

Commits 98f0959 (red) and b93d18c (green); diff 98f0959~1..b93d18c. Code: `crates/en-app/src/agenda_actions.rs`
(`open_checks`, `todo_open`, `todo_apply_open`, the routing at the top of `todo_commit`) and
`crates/en-app/src/todo_ui.rs` (`finish` is now `pub(crate)` and returns `bool`). Tests:
`crates/en-app/tests/agenda_actions_open.rs`.

Bar: blocking = breaks behaviour, tests, or the plan's safety boundary (the row's heading is the one changed: the
version against `Basis::Buffer` and `heading_matching` on the live text, in the same turn as the apply; an open file
is never door-written; the agenda never saves a dirty buffer; refusals come before any change; one undo step; never
lose text). Everything else is a minor.

`cargo test -p en-app --test agenda_actions_open --test agenda_actions` (with `RUSTFLAGS=-D warnings`,
`EMACSNEXT_WRITE_GUARD=1`, `WAYLAND_DISPLAY=`): 6 + 14 passed. The gate log `.superpowers/gate/20261122-102718`
(after the commit) is clean.

## What holds

- **Recheck and apply happen in one turn.** `todo_apply_open` runs `open_checks` and then `todo_ui::finish`
  synchronously, in one `&mut Workspace` call. `open_checks` covers pause, lock, saving/moving, lossy, read-only,
  `version() == Basis::Buffer`, `heading_matching` on the live document, and the guard. `finish` clones the live
  document again and computes `next_todo`/`set_todo` from it, then `apply_op`. There is no `await`, `later` or
  background step between the version check and `apply_op`, so the buffer cannot change in between.
- **The prompts come before the recheck.** `todo_open` runs the checks once, snapshots the document only to decide
  which prompts apply (fast pick, note), and everything goes through `todo_commit`, which re-routes to
  `todo_apply_open`. Typing during a prompt bumps `version()`, and the commit refuses `STALE` with nothing changed
  (`buffer_changed_during_prompt_refused`). Dismissal semantics are unchanged from 13a: Escape on the fast pick
  drops `tx` and returns `Refused("Quit")`; `C-g` on the note applies the change without the entry, as plan 4 says.
- **Routing in `todo_commit`.**
  - `Basis::Buffer` with the tab still open goes to `todo_apply_open`.
  - `Basis::Buffer` with the tab closed during the prompt goes down the closed path. `todo_plan` sees a basis that is
    not `Disk`, refreshes the entry from the load and refuses `STALE` before any write.
  - `Basis::Disk` with the tab opened during the prompt goes down the closed path. `opened_since`, after `before_door`,
    refuses it, so the open file is never door-written.
  - A refusal in either path leaves the bytes untouched.
- **No door write, no save of a dirty buffer.** The open path only calls `apply_op` (`EditKind::Op`, one undo step)
  and `refresh_from_buffer`; nothing calls `save_file` or `org_store::save`. `state_change_open_file` checks the
  write log and the disk bytes, and checks that autosave writes later. `dirty_open_file_not_saved_by_agenda` checks
  that with autosave off the buffer stays dirty and the disk is unchanged.
- **Parity with `C-c C-t`.** Both use the same `finish`, so the logging, repeater and `todo_events` are the same.
  `logging_matches_c_c_c_t` compares the bytes against an in-tab `shift-right` for an open and a closed file.
  `repeating_task_done_from_agenda` compares against in-tab `C-c C-t`, checks the `+1w` shift, `:LAST_REPEAT:` and
  the `- State` line, that the row's date moved, and the `Entry repeats:` echo.
- **State first.** `refresh_from_buffer` runs before `tx.put(Changed)`. `state_first` holds the agenda landing and
  checks that the buffer and the index entry already say `DONE` before the rebuild, then that the row has left the
  list.
- **The `finish` change.** `bool` is returned on every exit. The `Err` exits still echo `e.text()`, which
  `todo_apply_open` then reads back with `self.echo()`. `run` and `apply` drop the value, so in-buffer `C-c C-t`
  behaves as before.

## Findings (all minor)

1. **A narrowed buffer gives a silent refusal with a stale echo.** If the open tab is narrowed to a subtree that does
   not contain the row's heading, `apply_op` drops every splice and returns `false`. `finish` sets no message in that
   case, so `todo_apply_open` returns `Refused(<whatever the echo already held>)`, or `STALE` if the echo was empty,
   and echoes nothing new.
   - Nothing changes, so this is safe, but the user sees no reason.
   - Emacs's `org-agenda-todo` widens the buffer and applies the change.
   - Suggested fix: check `self.view.narrowed()` against the heading in `open_checks` and refuse with a clear message
     (e.g. "`<name>` is narrowed; widen to change this item"), or echo a message in `finish`'s `apply_op == false`
     branch. A `narrowed_open_file` test would cover it.
   - The same stale-echo path is taken when `set_todo` returns no splices.
2. **`Basis::Buffer` is a version number, not an editor identity.**
   - Scenario: a tab is opened and never edited (version 0), the user closes it while the prompt is open, Emacs changes
     the file, and the tab is reopened. The new editor can have the same version, so the check passes. Only
     `heading_matching` (offset + exact olpath) still guards.
   - With repeated titles at the same level, the wrong heading can match (e.g. Emacs deletes the first of two
     `* TODO X`).
   - This needs a close, an outside edit and a reopen, all while the minibuffer is open, so it is very unlikely. The
     same weakness is in plan 5's buffer basis.
   - Cheap tightening: have `todo_open` record `ed.entity_id()`, and have `todo_apply_open` refuse `STALE` when
     `find_tab_editor` returns a different entity.
3. **The agenda moves the open tab's caret.** `apply_op` moves the point to `r.caret` and reveals the fold. So an
   agenda `t` moves the caret of the open tab (in a split, it also scrolls) to the changed heading.
   - The reveal matches plan 6 ("an edit inside a fold reveals it") and Org's `org-fold-show-context 'agenda`.
   - Emacs keeps the window's own point. This is worth a note for the user check, not a fix now.
4. **A save in flight refuses a buffer-only change.** `open_checks` refuses `saving || moving` ("being saved; try
   again") even though the open path only edits the buffer. This is conservative and consistent with 13a. Note that
   right after typing, an autosave can be in flight, so `t` can bounce once.
5. **Untested routes.** There is no test for "tab closed during the prompt" (`Basis::Buffer` sent down the closed path,
   refused `STALE`) or for "file opened during the prompt" under 13b's routing. 13a covers the second one for the
   closed path. Both paths were checked by reading the code and are correct.
6. **Style.** In `todo_ui::apply`, `{ finish(ws, editor, heading, how, None, cx); return; }` is an odd block that
   rustfmt would reflow. Two lines would read better: `finish(...);` then `return;`. The same goes for the one-line
   `Err(e) => { ws.message(..); return false; }` arms in `finish`.

APPROVED
