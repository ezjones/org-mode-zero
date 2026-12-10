# Review: Task 10a (issue #189), filing engine for closed and new files

Range: `3c37d9a..HEAD` (46495b7 tests, b269692 code). Main file: `crates/en-app/src/capture_file.rs`; tests: `crates/en-app/tests/capture_file.rs`.
Bar: a finding blocks only if it breaks behaviour or tests, or the plan's safety boundary. That boundary is: capture never loses text, never writes other bytes, never skips the hash check, never writes a locked or open file, and uses one door. Everything else is minor.
The open-tab refusal (10b) and the Refile refusal (11b) are known seams and are not findings.

`cargo test -p en-app --test capture_file --test capture`: 23 passed.

## Sound

- **Hash check.** A closed target is loaded once, off the UI thread. The insert is computed from that load, and `org_store::save` writes with `Expect::File(loaded.disk)`. A new `Head` file uses `Expect::Absent`. The hash and the lock are re-checked inside `save` in the same call as the write (`ignore_lock: false`). Lossy files are refused before planning.
- **File opened before the write.** After `before_door`, `find_tab` and `pending` are re-checked on the main thread. There is no await between that check and the dispatch. A tab that opens while the write runs keeps its own load's expect, and `tab_loaded_old_bytes_conflicts_on_save` shows its next save conflicts.
- **Head path rules.** `clean_rel` accepts only `Component::Normal` parts plus `is_indexed_path`, which rules out `..`, absolute paths, prefixes, dot components, hidden names and non-`.org` names. It applies to every target kind, not only `Head`.
  - A missing folder is refused, and no directory is created.
  - For a missing file, the parent is canonicalised and must lie inside the canonical root.
- **Panel state.** Abort and a second finalize are no-ops during `Filing`, and `capture_busy` blocks a second capture. `pure_insert` is a valid prefix/suffix proof.

## Findings

1. **BLOCKING: text typed while `Filing` is lost.**
   - `capture_file_from_panel` reads the panel text, then the load and the write run asynchronously.
   - During that time the panel editor is still mounted and focused. `capture_panel` renders `ed` for every phase, and nothing calls `set_read_only`.
   - On success, `capture_written` sets `self.capture.editor = None` unconditionally. Anything typed between `C-c C-c` and `Filed` is dropped, and with 11a the draft is deleted with it.
   - That breaks "capture never loses text" and the plan's "the panel stays open and unchanged until the filing is confirmed". The window is real on slow I/O, for example the Windows app on `\\wsl.localhost` or a large file.
   - Fix: make the capture editor read-only when `Filing` is set and clear it on every `Refused`/`Failed` path. Or, at `Filed`, compare the live panel text with the text that was filed and keep the panel open if they differ.
   - Test: type into the panel from the `set_during_door_write` seam. Assert that the panel either refused the keystroke or is still open with the extra text after `Filed`.
2. **Minor: the canonical-parent check runs only when the `Head` file is missing.**
   - Take a second capture of the day into an existing `dailies/x.org`, where `dailies` is a symlink out of the root. It writes outside the root.
   - The plan's rule ("its parent, once canonicalised, must lie inside the canonical root") reads as applying to every `file+head` target.
   - The check also runs in the background read, not just before the write (a TOCTOU window, though a narrow and local one).
   - No test covers symlink escape at all. Suggest running the check for every `Head` target and adding a test with a symlinked folder.
3. **Minor: the lossy refusal is untested.**
   - `save` is called with `lossy: false` hard-coded. The `loaded.lossy` check in `capture_plan` is therefore the only thing stopping a `from_utf8_lossy` text from being written, and no test covers it.
   - `refused_keeps_panel_and_text` covers lock and missing. It skips changed-on-disk and lossy, though the spec says "every refusal above".
   - Suggest a lossy test, and passing `loaded.lossy` through `Planned` into `SaveRequest` as a second line of defence.
4. **Minor: `closed_write_fails_panel_stays` never sees the `FileOutcome`.**
   - The task is detached, so the test asserts phase `Refused(..)` and never the spec's `Failed`. Calling `capture_file` directly and blocking on the returned `Task` would check it.
   - The 0555 folder does not block writes when the tests run as root.
5. **Minor: plan 5's preflight is reimplemented, not reused.**
   - The plan said to make `outline_move`'s preflight `pub(crate)` and call it. Instead, lock and lossy are checked inline and the write guard is left to `save`. The checks are equivalent.
   - `SaveError::Protected(m)` echoes `m` without "; nothing was captured".
6. **Minor (for 11a): no draft hook for a refusal.**
   - `draft_filing(rel)` runs before the open-tab check and the preflight, but there is no hook that resets `filing` after a refusal.
   - Once 11a fills these hooks, a crash after a refusal would falsely offer "It may already be in <file>".
7. **Minor: the `Head` file name and the datetree `today` are computed at filing time, not at capture start.**
   - Org fixes the target when the capture starts. A capture opened before midnight and filed after it lands in the next day's daily file.
8. **Minor: `sidebar_key` is matched against the rows from before the write.**
   - For a newly created `INBOX`, no row exists yet, so the key falls back to the file row.
9. **Minor: `text_len_lf` is checked only by a `debug_assert`.** A mismatch only skews `heading_offset`.
10. **Pre-existing, not 10a's to fix:**
    - `find_tab` compares paths lexically, so a tab open under a symlink alias is not found. Its own expect still makes its save conflict.
    - `Expect::Absent` is a verify followed by a rename that replaces, not an OS no-replace rename.
    - `save` can return `Io` from the `metadata` call after a successful rename. The echo then says "nothing was captured" for text that was written: a risk of a duplicate entry, not of loss.
11. **Minor: `capture_is_pure_insert` covers only template `t` (headline, entry).** It does not cover File, Olp, Datetree, Head, item, checkitem or plain, although the spec says "each template/target pairing".

## Verdict

CHANGES REQUIRED: finding 1 only. Findings 2-11 go to the ledger as minors.
