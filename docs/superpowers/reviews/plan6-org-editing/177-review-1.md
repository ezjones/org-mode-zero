# Branch review 1 (issue #177): plan 6, org editing (`main...loop/plan6-org-editing`)

Range: `main...c943f73` (106 commits). This review looks at the whole branch, mostly at the seams between tasks and at
Review Focus 1-7. The per-task minors in `155`-`172` are not repeated here.

**Verdict: CHANGES REQUIRED** (findings 1 and 2; findings 3-8 are minors)

Bar: a finding is blocking only if it breaks behaviour or tests, loses or damages user text, or breaks the plan's
safety boundary. The boundary covers the one write door, splices staying in range, no text re-emitted from a tree,
CRLF/BOM and narrowing. Everything else is a minor.

## Checks run

- I read the en-editor and en-app halves in full: `context.rs` (`line_context`, `apply_op`), `motion.rs`,
  `list_cmds.rs`, `date_cmds.rs`, `table_cmds.rs`, the `outline.rs`/`input.rs`/`editor.rs` dispatch changes,
  `todo_ui::finish`, `date_prompt.rs` and the minibuffer `hint`/`validate` additions, and the `en-ext` rows. In org-core
  I read the code those call: `context_at`, `scan_entry`, `cookies.rs`, `timestamp_at`, `parse_date`'s `default`,
  `insert_timestamp`, `set_planning`'s repeater keep, and `table_ops` `done`/`next_row`/`move_row`/`insert_hline`.
- **One door.** There is no new writer. Every plan 6 handler ends in `apply_op` and then in
  `apply(.., EditKind::Op)`, so the bytes stay in the buffer until `save_file`. `date_prompt.rs` only calls
  `apply_date`/`apply_priority`/`apply_table_size`. Read-only and lossy tabs are refused by `outline_writable` (or by
  `read_only` in `table_cell`/`table_ret`) before any op runs.
- **Narrowing.** The view only narrows to a subtree. Lists and tables never cross a headline, so a list or table op
  never loses half of a dependent splice pair (such as move item or move row) to the narrow filter. The only dropped
  splices are a parent's TODO cookie, which is independent. After the edit, the narrowed range is recomputed from
  `subtree_range`, so a row appended at `range.end` stays visible.
- **Dispatch (Review Focus 5).** `Tab`/`S-Tab`/`RET` reach the table code only on a `TableRow`, and RET at the line's
  edges is still a newline (`next_row`'s Org branch). `M-arrows` on headings still reach plan 5. `C-c RET` on an item
  or a table is still a heading (`insert_heading_always`, from the 172 fix). Emacs `S-↑/↓` falls back to selecting.
  `line_context`'s cache key `(version, line)` is safe because `version` only ever grows (edit, reload, replace).
- **Motion events (Review Focus 7).** The variant list matches plan 8's Shared interfaces exactly, nothing on an
  event path reads the clock, and `path() == None` emits nothing.
- **Scratch run.** I added a temporary test file in `crates/en-editor/tests`, ran it, and deleted it, so nothing of it
  is committed. It reproduced finding 1.

## Findings

1. **BLOCKING: `M-↓`/`M-↑` on a table row can panic in `changed_line_starts` (`crates/en-editor/src/table_cmds.rs:31`).**
   - **Cause:** `changed_line_starts` takes `q = le - 1`, the last byte of the last splice's insert, and slices
     `out[..q]`. That only works when the insert ends in a one-byte character.
   - **Which ops are affected:** realigned rows end in `|` and inserted rows end in a newline, so only `move_row`
     can trip this. Org's `org-table-move-row` does not realign, so the swapped row keeps its own text. A row with no
     closing `|` whose last cell ends in a non-ASCII character is then the last splice's insert.
   - **Repro:** `"* H\n| a | 日\n| x |\n"`, caret at 6, `alt-down`. The run panics with
     `end byte index 14 is not a char boundary; it is inside '日' (bytes 12..15 of string)`.
   - **What it costs the user:** the panic happens before `apply_op`, so the text is never changed. But it is a panic on
     the UI thread (the workspace sets no `panic` strategy, so it unwinds out of a GPUI action handler), and the app
     goes down with it. Edits made since the last autosave are lost, and that can be a lot while autosave is paused
     for a lock or a conflict.
   - **Why it got through:** the event helper fails before the op is applied, against Review Focus 7. org-core's
     `splices_stay_in_table` property tests never call en-editor's event helper, so neither side saw this.
   - **Fix:** find the line start by bytes (`out.as_bytes()[..x].iter().rposition(|&b| b == b'\n')`), or snap `q`
     back to a char boundary. Add `move_row_with_wide_last_char_does_not_panic` to `tests/table_cmds.rs`, with the
     input above, in both directions.
2. **BLOCKING: `C-c .` / `C-c !` on an existing stamp never uses it as the default (Task 10b and Task 11 do not meet).**
   - **What the plan says:** Task 10b's interface says "`C-c .` on a stamp passes it as the default". The comment on
     `OrgEditor::ask_date` says "the app reads it with `timestamp_at(at)` for its default". org-core supports this:
     `parse_date(.., default: Some(&t))` fills the date and time the input leaves out, and the goldens cover it
     (`readdate-empty`).
   - **What the code does:** `date_prompt::ask_date` ignores `AskDate.at`. `read_date` calls
     `parse_date(.., now, None)`, and so do the hint and the validate closures.
   - **Effect:** on `<2026-12-25 Fri 10:00 +1w>`:
     - a bare Enter gives today's date and drops `10:00`;
     - typing `fri` drops the time;
     - `++1w` counts from today, not from the stamp.
     
     The repeater and warning survive only because `insert_timestamp` copies them from the text. Org keeps the date
     on an empty answer and pre-fills the old time (`org-get-compact-tod` as `default-input`). Here a time the user
     did not touch is removed. That damages user text, against Review Focus 3 ("Timestamps keep what they are not
     changing").
   - **Why it got through:** `insert_timestamp_on_stamp_edits_it` calls `apply_date` with a prebuilt answer, so it
     never goes through the prompt. The en-app test `empty_means_today` uses a line with no stamp.
   - **Fix:**
     - In `ask_date`, for `DatePurpose::Insert`, read `org_core::timestamp_at(doc, at)` once. Pass it as `default` to
       all three `parse_date` calls.
     - Keep an empty answer empty when a default exists. Today stays the empty answer with no stamp (Task 11).
     - Set `req.initial` to the stamp's `HH:MM` (or `HH:MM-HH:MM`) when it has a time, as Org does.
     - Add the en-app test `ctrl_c_dot_on_stamp_enter_keeps_it`: `<2026-12-25 Fri 10:00 +1w>`, `ctrl-c .`, `enter`,
       and the text is unchanged.
     - The same default for `C-c C-s`/`C-c C-d` on an already-scheduled heading (Org's `default-time`) is finding 3.
3. **Minor: `C-c C-s`/`C-c C-d` on a heading that already has that stamp get no default either.**
   - Org pre-fills the old time and counts `++` from the old date. Here, rescheduling with `fri` drops an old
     `SCHEDULED: <.. 09:00>` time. `set_planning` still keeps the old repeater.
   - It falls under the same fix as finding 2 if it is cheap: read the heading's existing stamp of that kind.
   - The plan does not state it, so it is not blocking.
4. **Minor: `apply_priority` recomputes the heading from the current point instead of using `AskPriority.heading`.**
   - While the prompt is open the editor is unfocused and the version check covers edits, so this is safe today.
   - It is fragile if anything moves the point without an edit. Store the heading, as `ask_at` does for dates, or drop
     the field from the event.
5. **Minor: the `org-ctrl-c-ctrl-c` description promises "update the cookie at point".**
   - `toggle_checkbox` returns `NothingUseful` on a heading line (the plan's dispatch allows this).
   - Either drop that phrase from the `en-ext` description, or note it for later.
6. **Minor: `RET` now runs `context_at`, an O(entry) scan, on every press.**
   - The `line_context` cache is keyed by `(version, line)` and every RET bumps the version, so each RET rescans the
     caret's entry.
   - That is within the plan's rule ("ops scan the caret's own block (list, table, entry)"). It does mean RET in a
     very large entry with no headings scans the whole entry. The `journal` typing budget does not cover that case.
   - Worth one timing in Task 13's `docs/perf.md` line.
7. **Minor: inconsistent `TableRealigned` for `C-c |`.**
   - `apply_table_size` passes `realign_event: false`, but `C-c |` with a region emits one.
   - Neither is a realign of an existing table. Pick one rule (the plan says "only when a table op changed a row").
8. **Minor (open Task 13 items, not code):**
   - `docs/perf.md` has no "Org editing" line yet: the `C-c C-c` and 2,000-row Tab timings on Windows.
   - `CLAUDE.md` has no plan 6 keys line.
   - Both belong to Task 13 Steps 3 and Files. They are listed so they are not lost.

## Not findings

- **Review Focus 1 (no text lost).**
  - Every list and table op builds its splices from the source text: whole-row content from `l.p..l.ce`, a box
    character, or a cookie.
  - The CRLF, BOM, EOF-without-newline and wide-character cases have per-module tests and goldens. The two
    narrowing cases are covered in "Checks run".
- **Review Focus 2 (cookies, one undo step).**
  - A tick recomputes every cookie of its entry in the same splice set. A TODO change adds only the parent's cookie.
  - Both go through one `apply_op`, so one undo step (`tick_is_one_undo_step`,
    `todo_change_with_cookie_is_one_undo_step`).
  - Narrowed TODO changes drop only the outer cookie. The offset and caret minors here are already in 172's ledger
    (5, 6).
- **Review Focus 3 and 4.**
  - The Shift-arrow paths (`change_field`, `shift_day`) edit one field and keep repeaters, warnings, times and range
    sides (`timestamp_at` returns one side of a range).
  - The planning and priority bytes are golden-checked. Finding 2 is the prompt path only.
- **Review Focus 6 (keys).**
  - Every new Windows row is `ctrl-alt-*`, with no `ctrl-x`/`ctrl-c` prefix. `alt-enter` is untouched.
  - Emacs `alt-shift-up/down` is new, and plan 5 bound nothing there in the Emacs preset.
  - The `parse_stroke` change only admits `-` as a key.
  - The gate's key tests pass in all presets. AltGr and screen-rotation risks are the user's visual check (Task 13).
- **Motion events never change the result.** Events are computed before `apply_op` and only emitted after it, and
  `motion_event_does_not_change_text` covers it. Finding 1 is the exception: the helper panics before the op.

## Fix check (findings 1 and 2)

Range: `906d390..546e5e0` (`6b03990` tests, `546e5e0` fix). **Verdict: APPROVED.**

- **Finding 1 is resolved.**
  - `changed_line_starts` now finds the line start with a byte search (`as_bytes()..rposition(b'\n')`). `\n` never
    occurs inside a multi-byte UTF-8 sequence, so the returned start is always a char boundary, whatever `q` is.
  - `move_row_with_wide_last_char_does_not_panic` runs the review's repro. It moves the row down and back up, for
    both row orders, and checks the text each time.
- **Finding 2 is resolved.**
  - `ask_date` now gets `at` from the workspace. For `Insert` it reads `timestamp_at(doc, at)` once and passes it to
    the accept, hint and validate calls of `read_date`.
  - An empty answer with a stamp becomes `++0`, so it keeps the stamp's date. An empty answer without a stamp is
    still `.` (Task 11's today).
  - The prompt is pre-filled with the stamp's `HH:MM` (or `HH:MM-HH:MM`), as Org's `org-get-compact-tod` does.
  - New tests: `ctrl_c_dot_on_stamp_enter_keeps_it` (bytes unchanged), `..._empty_answer_keeps_date`,
    `..._plus_plus_counts_from_stamp` (`2027-01-01`, time kept) and `..._weekday_keeps_time`.
- `cargo test -p en-editor --test table_cmds` passes (26/26) and so does `-p en-app --test date_prompt` (13/13).
- Finding 3 (no default for `C-c C-s`/`C-c C-d`) stays a ledgered minor. Findings 4-8 stand as before.
