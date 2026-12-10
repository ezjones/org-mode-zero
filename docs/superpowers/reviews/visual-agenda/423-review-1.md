# Review 1: #423 global quick capture window (branch loop/visual-agenda)

Scope: `git diff 577c2f6..HEAD` (c298e03..32000b6) in full. Branch commits before that were checked only for
writers and threads: `agenda_bulk.rs` is the one new writer path (see 9). Tests: `cargo nextest run -p en-app
--profile task -E 'test(/quick/)'` gives 10 passed.

Bar: blocking means it breaks behaviour or tests, loses or corrupts user data, or breaks the one-door rule.
Everything else is a ledgered minor.

## Checked and fine

- **Threading.** `install_os` starts one `std::thread` that does nothing except `tx.send_blocking(())` on
  `HotKeyState::Pressed`. The main-thread `cx.spawn` loop awaits `rx` and calls `quick_hotkey_pressed` through a
  `WeakEntity`. When the workspace is gone the loop ends and drops `rx`, and the thread exits on the next press.
  `GlobalHotKeyManager` is created and used on the main thread, as Windows and macOS require. On X11 the crate's
  own worker thread is internal to it. Nothing else runs off-thread.
- **Refused key or Wayland.** On Wayland there is the `Unavailable` backend and no listener; the echo is said
  once. If `GlobalHotKeyManager::new` fails, there is an echo and a return. A key the OS refuses is said once per
  key. Parse errors are strings. No panic path.
- **One door.** Filing is `capture_file` with `place_of(tpl)` and `FileTarget::Template`, the same call `C-c c`
  makes. A closed file goes through `org_store::save` with `Expect::File`. An open file is a buffer edit plus
  `save_file` only when clean, so a dirty buffer is never saved. The draft goes through `AppData::write`. The
  branch diff adds no fs write. Bytes match the panel path (`filing_equals_the_panel_path`).
- **Re-entrancy.** `quick_capture_file` refuses while a panel or filing is in any phase other than
  Closed/Filed/Cancelled. On a non-Filed outcome the wrapper resets the phase to `Closed`, so a refusal does not
  block the next capture. A double Enter gets "A capture is already open".
- **Main window untouched.** `quick_show` and `quick_hide` only open and remove their own windows.
  `capture_filed`'s `later` focuses inside the main window, which does not activate it at OS level.
  `activate_window` appears only in `quick_toast_open`.

## Findings

1. **BLOCKING: the shared `capture-draft.json` slot loses typed quick-capture text.**
   - `quick_hide` does `form.take()`, so a hidden capture then exists only in `capture-draft.json`.
   - `capture_busy` (`capture.rs:160`) does not know about a held quick draft, so `C-c c` opens the panel. The
     panel's 500 ms `draft_write` overwrites the file, and its filing or `C-c C-k` (`draft_filed`/`draft_gone`)
     deletes it. The next hotkey press restores the panel's draft or nothing; the hidden text is gone.
   - The reverse also loses data. A hotkey press while the panel is open, or while a startup offer is pending,
     runs `quick_capture_reopen` on the panel's draft. A field-count mismatch drops its answers, and its `text`
     is never used. On Esc or focus loss, `quick_capture_hide` then overwrites the panel's crash copy. This is
     the "a new capture would overwrite or delete it" case that `capture_busy` exists to prevent (`capture.rs:161`).
   - Fix direction: one capture owns the slot.
     - The hotkey should not open, or should open read-only with a message, while `capture.offer.is_some()` or
       the panel phase is Opening/Open/Filing/Refused.
     - `capture_busy`/`capture_start` should treat a held quick draft as an unanswered draft: offer it, or refuse.
     - A quick draft needs a marker (for example `origin: Some("quick")` or a distinct template answer shape) so
       each side can tell whose draft it is.
   - Add one test: hide a quick capture with text, run `C-c c` then `C-c C-k`, press the hotkey, and the text is
     still there (or `C-c c` refused).

2. **BLOCKING: after a restart the quick window cannot file, and says nothing.**
   - Every hide writes a draft, including an untouched form after summon-then-Esc or a focus loss. On the next
     start, `draft_offer_start` sets `capture.offer`.
   - Only "yes" or "no" clear it. C-g leaves it set (`capture_draft.rs:142,157,172`).
   - While it is set, `quick_capture_file` refuses every filing (`quick_capture.rs:314`), and `quick_submit`
     sends the refusal only to the main window's echo (`quick_window.rs:322`), which is behind the other app.
     Enter appears to do nothing, for the whole session if the question was dismissed.
   - Fix:
     - Show refusals and failures in the quick window: an error line in the form, or the toast window.
     - Don't write a draft for a form nobody typed into. For example, skip `quick_capture_hide` when every field
       still holds its initial value, or remove the draft through `AppData::remove` at hide time.
     - Combine this with the guard in 1.

3. **Minor: toast Open lands on the parent heading, not the entry.**
   - `filed_at` comes from `MotionEvent::CaptureFiled.heading_offset`, which is `landed_under`'s heading. For an
     entry that is a heading, that is the parent's `line_start` (`capture_file.rs:106`).
   - So Open jumps to `* INBOX`, not to the new entry, and a top-level entry with no parent just opens the file.
     The acceptance says "at the entry".
   - Fix: keep `entry_at` from the outcome or the capture state rather than the event, and assert the caret
     after Open in `filing_shows_a_toast_with_undo_and_open`.

4. **Minor: Undo only half meets the acceptance.**
   - For a file that was closed (door-filed), it only echoes "Undo needs the file open". The acceptance says
     "one undo step in that buffer/file", and this gap is not in the known-gaps list.
   - Undoing a closed-file capture would be a second door write: a reverse splice with `Expect::File(disk after
     the capture)`. That needs a user or architect call, so ledger it rather than improvise.
   - For an open file, `quick_toast_undo` runs one `undo` with no check that the top step is still the capture.
     Any edit in that buffer during the 4 s (another view, an agenda action) would be undone instead.
   - Fix: record the buffer version after the capture and refuse when it differs.

5. **Minor: the quick draft never says "may already be in X".**
   - `draft_filing` and `draft_refused` go through `draft_now`, which needs `capture.editor`. That is `None` on
     the quick path, so the on-disk draft keeps the hide's `filing: None` through the write.
   - After a crash between the write and `draft_filed`, startup asks "Resume the unfinished capture?" with no
     warning that it may already be filed (plan 7 Task 11a's rule), so the user can file it twice.
   - Fix: write the quick draft with `filing: Some(rel)` once the target is known.

6. **Minor: hiding during filing.**
   - If focus loss or Esc lands after `capture_filed` deleted the draft but before `quick_submit`'s update
     clears `form`, `quick_hide` rewrites the filed text as a draft. The next press restores it, and the entry
     can be duplicated.
   - The window is narrow, a few task hops. Clear `form` (or mark it filing) before awaiting.

7. **Minor: the no-raise test cannot fail.**
   - `quick_main_raised` is incremented only inside `quick_toast_open`, so
     `the_press_opens_only_the_small_window` cannot detect a raise from elsewhere.
   - Not verifiable here: on macOS, keyboard focus in the popup may need app activation, which could bring the
     main window forward. On Windows, the foreground lock may keep the popup from taking focus. Check by hand
     on each OS.

8. **Minor: smaller items.**
   - The toast window lives on a workspace timer. If the main window closes within 4 s, the toast is never
     removed, and the app may not quit.
   - On headless X11, `register` returns `Ok` when the crate's display thread has died, so no refusal is said.
   - `quick_capture_reopen` silently drops answers when the template's field count changed.
   - `QuickView` reads the clipboard and the active tab on every render while the preview is open.
   - Known gaps, all minor:
     - empty tag candidates
     - no target picker
     - no live date preview
     - keys spelled in `quick_window.rs` and the settings hint rather than in en-ext
     - no explicit taskbar suppression beyond `WindowKind::PopUp`
     - `%^T` gives no time prompt

9. **Minor (branch, #422): bulk refile finds headings again by outline path.**
   - `agenda_bulk.rs` `bulk_resolve` falls back to finding a heading by outline path when offsets have shifted.
     Plan 5 says "offsets are never re-found by outline path for a write".
   - It takes only a unique match, with a fresh index basis that `move_heading` re-checks, so it is safe in
     practice. It is a deliberate, documented deviation: ledger it.
   - The closed-file bulk path otherwise follows the door rules: one load, an `Expect::File` basis,
     lock/lossy/guard checks, and `door_begin`/`door_end`.

CHANGES REQUIRED

## Fix check (adec562, 5808785)

Checked against findings 1 and 2 only, from `git diff 0f4c80f..HEAD`. `cargo nextest run -p en-app --profile task
-E 'test(/quick|capture/)'`: 82 passed.

1. **Finding 1: fixed.** `Draft.quick` (with `serde(default)`) now records whose draft it is.
   - `capture_busy` refuses `C-c c` while `quick_holds_draft()` (the form is open, the window is opening, or a
     quick draft is on disk). So the panel can no longer overwrite or delete a held quick draft: `capture_start`
     and `capture_pick` both go through it.
   - The hotkey refuses to open while a panel phase, a pending offer or a panel draft is on disk.
   - `quick_capture_reopen` reads only quick drafts. `quick_capture_hide` never overwrites or removes a panel
     draft.
   - Residual minor, a narrow race: `capture_open` (`capture.rs:~278`) opens the panel after minibuffer prompts
     without checking busy again. A hotkey press during those prompts can open the quick window first.
     `quick_capture_hide` would then return early on the panel's draft after `form.take()`, dropping the quick
     text in memory. Re-check `quick_holds_draft` in `capture_open`, or keep the form when the slot is taken.
2. **Finding 2: fixed.**
   - An untouched form writes no draft and removes the quick one.
   - A quick draft is never offered at startup, so it no longer leaves `capture.offer` set.
   - Refusals and failures show in the form (`quick.error`, `#quick-error`) and clear on the next edit.
   - Residual minor: while a real panel draft waits unanswered (C-g leaves the offer set), the hotkey does
     nothing visible. Its message goes to the main window's echo only. This is data-safe; ledger it.

Fix check verdict: APPROVED
