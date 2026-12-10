# Plan 6 (org editing: lists, checkboxes, dates, priorities, tables): architect ruling, round 1

Plan: `docs/superpowers/plans/2026-11-21-emacsnext-plan6-org-editing.md` (as of `87b1852`).
Read against `CLAUDE.md`, the user requests (`docs/superpowers/specs/2026-11-21-emacsnext-user-requests.md`, sections 1 and 2), plan 5 (`2026-11-19-emacsnext-plan5-outline.md`, its key tables), plan 8 (`2026-11-21-emacsnext-plan8-motion.md`, its `MotionEvent` contract), and the code on `loop/plan4-editing` (plan 5's branch holds only its Task 1 so far, so plan 5 is read from its plan).

**Bar.** A finding blocks if following the plan as written would break behaviour or tests, break a CLAUDE.md rule or the plan's safety boundary, contradict itself so that an implementer cannot satisfy both halves, or make a task too big for one implementer in about 30 turns. The safety boundary: user bytes change only by splices; untouched bytes stay as they were; line endings and the BOM are kept; nothing writes a user file except plan 4's door. Everything else is a numbered minor.

## Verdict: APPROVED WITH FIXES

The design is sound. Every org-core op is a pure function from `&Document` to `Splice`s plus a caret. Plan 4's door stays the only writer. Emacs 30.2 decides bytes and caret through committed goldens, with `KNOWN_DIFFS` that cannot go stale. The keys stay in en-ext's registry for all three presets. Dispatch by line context reuses plan 4 and 5 rows without adding new keys for old gestures.

Ten blocking findings are below. All of them are applied to the plan in this round. Each fix only tightens the plan or aligns it with the motion contract. One question (B6) and a correction to open question 1 (B3) go to the user. Neither fix waits for an answer: the plan keeps its default.

## Checks asked for

- **Every org-core op is a pure splice op with Emacs goldens.** Yes for lists, cookies, timestamps, dates, planning, priority and tables. Each module has a golden driver task (2a, 5a, 6a) and a comparison test. Two defects in how the goldens were set up are fixed in B3 (the item-insert driver would have recorded the wrong Org command) and B4 (the comparison tests would not compile or would fail the gate early).
- **Org behaviour, run in Emacs 30.2 / Org 9.7.11** (`/usr/bin/emacs --batch -Q`, temp `HOME`, `LC_ALL=C TZ=UTC`, lock and backup files off):
  - `org-insert-heading-respect-content` (C-RET) with the point on `- a` in `* H\n- a\n  - b\n- c\n` gives `…- c\n* \n`, a **heading**, not an item. Org's item key is M-RET (`org-meta-return` → `org-insert-item`).
  - `org-meta-return` at the end of `- a` with the default `org-M-RET-may-split-line` gives `- a\n- \n  - b\n`: the children move under the new item.
  - `org-insert-item` with `org-M-RET-may-split-line` nil and the point at the end of `- a` gives `- a\n  - b\n- \n- c`: the new item goes after the whole item (point 17, after `- `). With the point at column 0 or right after the bullet, the new item is inserted *before* (`- \n- a`). `(org-insert-item t)` adds `[ ] `.
  - A TODO change inside `org-narrow-to-subtree` on a child leaves the parent's `[0/2]` unchanged. Without narrowing it becomes `[1/2]`. So the plan's "updates only inside the narrowed range" is Org's behaviour, not a divergence.
  - A tick recomputes every cookie in the section: in `* P\n- x [5/9]\n  - [ ] y\n- [ ] a [0/1]\n  - [ ] b\n`, ticking `b` also rewrote the unrelated stale `[5/9]` to `[0/1]` (minor 3).
  - `C-c -` on `* H` gives `- H` (`org-toggle-item`; minor 8).
  - DONE on a repeating child (`SCHEDULED: <… +1w>`) returns it to TODO, moves the date and adds `LAST_REPEAT`. The parent stays `[0/1]` (B7).
- **Keys: registry only, all presets, no shadowing with plans 3–5.** The new rows sit only in `crates/en-ext/src/lib.rs`, and every new command has an entry in all three presets ("—" allowed). I checked them against plan 4's table (`loop/plan4-editing:crates/en-ext/src/lib.rs`) and plan 5's key tables:
  - Emacs `ctrl-c ,` `.` `!` `-` `|` `ctrl-c` `ctrl-s` `ctrl-d` `ctrl-x ctrl-b` `alt-enter` are free. The Workspace `ctrl-c` rows are `s`, `b`, `p`, `m`. No row is a bare `ctrl-c` or `ctrl-c ctrl-x`.
  - Windows `ctrl-alt-*` is entirely free.
  - macOS already uses `ctrl-c` chords (`ctrl-c ctrl-t`, `ctrl-c ctrl-w`).
  - `alt-enter` stays zen. `ctrl-c alt-enter` is a different sequence, and `ctrl-c` is not bound alone.
  - Two real gaps were found. B5: `M-S-↑/↓` have no Emacs row. B6: the `C-c RET` text contradicts itself.
- **`C-c RET` (asked: does Task 7 rename something the user approved?).** No. As written, plan 6 does not touch plan 5's `editor::insert_heading` rows (`ctrl-enter`, `ctrl-c enter`). It puts Org's `org-table-hline-and-move` on a new key, `ctrl-c alt-enter`. But Task 12 ("`C-c RET` alias … branch on `TableRow`") and Task 13's checklist ("`C-c RET`" under Tables) assume `C-c RET` already does hline-and-move in a table, which only a row change could give. B6 makes all three follow the key table. Org-exact behaviour would mean moving plan 5's approved row to a new command, so that is put to the user as a question.
- **Task 4 changes plan 4's `set_todo`: safe and in scope?**
  - *In scope.* The user asked for cookies "up the tree", and Org updates a parent's TODO-children cookie on every state change (checked above).
  - *Splices safe.* `set_todo` today returns the keyword splice, the `CLOSED:` splice and the log splice, all on the child heading's line or below it. The parent's cookie sits on the parent's heading line, which comes earlier in the text than all three, so the splices cannot overlap and `apply_splices` cannot panic. A grandparent with `recursive` is earlier still.
  - *No changed expectations.* None of plan 4's 78 todo golden files, and no test in `crates/en-app/tests` or `crates/en-editor/tests` on `loop/plan4-editing`, contains a `[n/m]` or `[n%]` cookie, so "byte-identical when there is no cookie" holds. The only caller in the app is `en-app/src/todo_ui.rs::finish`, which applies the result with `OrgEditor::apply`.
  - *Two defects.* One test assumes a repeater reset that plan 4 does not do (B7). The app's TODO path bypasses the narrowing rule (B8).
- **Test-first steps.** They are real in every code task (Step 1 tests, Step 2 "Expected: FAIL"). Tasks 2a, 5a and 6a write goldens and an ignored comparison test, as in plans 4 and 5. B4 makes the ignore mechanism compile and gate green.
- **Task sizes.** Four tasks combine two areas with 12–18 tests each: 5c, 6b, 6c and 10. They are split in B10. 5a (about 60 cases over four op families) is the fullest that remains (minor 17).
- **Crate graph.** en-app depends on en-editor, and en-ext and org-core depend on nothing. So `OrgEditor` cannot name a type that lives in `en-app/src/motion/events.rs` (B1). The en-app subscription to `EditorEvent` (`workspace.rs:2107`) has a `_ => {}` arm, so adding `Ask*` variants in Task 8 compiles before Task 11 handles them.

## Blocking findings

1. **Two motion hooks, one of them out of en-editor's reach, and a contradiction about how many cues fire (Goal, Builder's calls "Motion hooks", Global Constraints, Shared interfaces, Tasks 8–12).**
   - Plan 6 defined its own `MotionCue` inside `EditorEvent::Motion`. Plan 8 defines `MotionEvent` in `en-app/src/motion/events.rs` and says plans 6 and 7 `cx.emit(MotionEvent::..)` from the entity that applies the change. en-editor cannot depend on en-app, so following plan 8 literally would not compile. Following plan 6 gives plan 8 a second vocabulary to translate.
   - Separately, "one cue per user gesture" (Task 8 `one_cue_per_gesture`) contradicts Task 9 ("`CookieChanged` one per changed cookie, after the checkbox cue").

   *Fix (applied).*
   - **One type.** `MotionEvent` is defined once, in `crates/en-editor/src/motion.rs`, a pure module (std only). Plan 6 Task 8 creates it with plan 8's variant list exactly as plan 8's Shared interfaces give it, plan 7's variants included, and with `from_user: bool` on `ListFinished` now (plan 8 Task 5 adds it later otherwise).
   - **Who owns what.** Plan 8 owns the variant list, and a new variant is added there. Plan 6 owns the file.
   - **Emitting.** `impl EventEmitter<MotionEvent> for OrgEditor`, so plan 8's "`cx.emit(MotionEvent::..)` from the entity that applies the change" holds word for word.
   - **What plan 6 emits.** Only the variants it is the source of: `CheckboxToggled`, `ListFinished`, `TodoChanged` (the TODO path goes through the editor after B8) and `TableRealigned`. Plan 6's other cue variants are dropped, because nothing subscribes to them. Plan 8 adds a variant when it animates something new.
   - **Pinned semantics.**
     - Offsets are byte offsets in the text after the edit.
     - `TableRealigned.first_row/last_row` are the byte offsets of the starts of the first and last changed lines.
     - `ListFinished` fires when a user tick or TODO change makes a parent's children all done that were not all done before. It fires once per gesture, for the outermost such parent, with `from_user: true`.
     - Undo, redo and file open emit nothing.
     - An editor with `path() == None` emits nothing.
     - A gesture emits one batch, in the same turn, after `apply`.
   - **Coordinator action (plan 8 is not edited here).** Plan 8 Task 2's `motion/events.rs` becomes `pub use en_editor::motion::MotionEvent;`. Its `TableRealigned` comment ("line range") should read "byte offsets of the first and last changed line starts". Its Task 5 no longer needs to add `from_user`. If plan 8 runs before plan 6, plan 8 Task 2 creates `en-editor/src/motion.rs` with this content, and plan 6 Task 8 finds it already there.
2. **`LineContext::Timestamp` is both ambiguous and a forward dependency (Builder's calls "Which line", Shared interfaces, Task 1).**
   - One enum value cannot say both "this is an item line" and "the caret touches a timestamp". So `C-RET` on `- call <2026-11-21 Sat>` with the caret on the stamp would not insert an item.
   - Task 1's `context_at_cases` must also recognise timestamps four tasks before `timestamp.rs` exists (5b).

   *Fix (applied).*
   - `LineContext` is the line's kind only: `Heading(idx)`, `ListItem(idx)`, `TableRow`, `Text`.
   - `timestamp_at` is a separate query. The Shift-arrow handlers check it first, in Org's `org-shiftup` order: timestamp, then heading, then item, then the fallback. `C-c .` checks it too, to edit a stamp under the caret.
   - Task 1 recognises a table row by its line alone: the first non-blank character is `|`, outside a closed block. Task 6b-1's `table_at` must agree with that rule (a test asserts it).
   - The timestamp-edge cases move from Task 1 to Task 5b.
3. **The item-insert golden driver would record the wrong Org command (Task 2a, open question 1).**
   - The driver "calls `org-insert-item`/`org-insert-heading-respect-content`". Emacs shows that `org-insert-heading-respect-content` on an item inserts a heading, and that `org-insert-item` with default settings moves the item's children under the new item. Either way, "Emacs wins" would then enforce goldens that contradict Task 2b's `insert_after_respects_content`.
   - Open question 1's "`C-RET` makes the item (plan 5's heading key, which Org also uses for items)" is also false. Org's C-RET on an item makes a heading.

   *Fix (applied).*
   - The `insert-item` op calls `org-insert-item` (`(org-insert-item t)` for `insert-item-checkbox`) with `org-M-RET-may-split-line` bound to nil. Cases put the caret at the end of the item's first line, and one case puts it right after the bullet, where Org inserts the new item before.
   - No item case calls `org-insert-heading-respect-content`.
   - Open question 1 now says plainly that the default is a product call: it changes what plan 5's `C-RET` does on an item line (heading → item). Any plan 5 outline golden with `C-RET` on an item goes to `KNOWN_DIFFS`, citing question 1.
4. **The golden comparison tests could not compile or gate green as staged (Tasks 2a–4, 5a–5d, 6a–6c).**
   - `list_golden.rs` runs "each case through the module the later tasks add". An `#[ignore]`d test still has to compile, and `insert_item` does not exist until 2b.
   - Un-ignoring it "there" (2b) would run the indent, cookie and `todo:` cases, which only 2c, 3 and 4 implement, so the gate would fail.

   *Fix (applied).*
   - Each comparison test dispatches through a `match` on the op name, with an `ENABLED_OPS` list. A case whose op is not enabled is skipped and counted.
   - The task that implements an op adds its arm and its name, and the test is not `#[ignore]`d from that task on.
   - The last task of each family asserts that no case was skipped: Task 4 for lists, 5d for dates, 6c-2 for tables.
5. **`M-S-↑/↓` have no row in the Emacs preset (Builder's calls "Contextual keys", Tables, Task 12).**
   - Table row insert and delete are "`M-S-↓` inserts a row above, `M-S-↑` deletes the row", by branching existing rows. But plan 5 binds `move_subtree_up/down` to `alt-up`/`alt-k` and `alt-down`/`alt-j` in the Emacs preset, and nothing binds `alt-shift-up`/`alt-shift-down` there. There is no command to branch.
   - On Windows, `alt-shift-up/down` *is* plan 5's move-subtree key (Org's `M-↑/↓`), so "the key" and "the gesture" differ across presets.

   *Fix (applied).*
   - New rows `editor::shift_meta_up` / `editor::shift_meta_down` (`org-shiftmetaup` / `org-shiftmetadown`): Emacs `alt-shift-up` / `alt-shift-down`; Windows and macOS "—".
     - In a table they delete / insert a row.
     - Anywhere else nothing changes, and the echo is `Not in a table`. Org drags the line there (`org-drag-line-backward/forward`), which plan 6 does not build.
   - A dispatch table in Builder's calls states that branching is by **command id**, not key. So in every preset, plan 5's `move_subtree_*` moves a table row or an item, `promote`/`demote` move a column or indent an item, and `promote_subtree`/`demote_subtree` insert or delete a column or indent an item's subtree.
6. **`C-c RET` contradicts itself (Keys, Task 12, Task 13).** See "Checks asked for".

   *Fix (applied).*
   - Task 12 and Task 13 use the key table: `editor::table_hline_move` on `ctrl-c alt-enter` (`C-c M-RET`).
   - In a table, `C-c RET` stays plan 5's heading insert.
   - The alternative is a question for the user (below).
7. **Task 4's `repeater_reset_updates_cookie` assumes a repeater reset that does not exist.** Plan 4 leaves the keyword at DONE and the date where it was (`todo_ui.rs`: `REPEATER_MESSAGE`, "repeaters are not applied yet"). Emacs resets the child to TODO and moves the date, so its parent cookie stays `[0/1]`. The test cannot pass without building repeaters, which would reopen plan 4's repeater question, a user default.

   *Fix (applied).* The test becomes `repeater_done_counts_as_done`: plan 4's DONE stays, so the cookie counts the child as done. `todo:` golden cases on repeating children go to `KNOWN_DIFFS`, citing plan 4's repeater default.
8. **The app's TODO path bypasses the narrowing rule (Global Constraints "Narrowing and folds", Task 4, Task 9).** The TODO change is applied in `en-app/src/todo_ui.rs::finish` with `OrgEditor::apply`, not with plan 6's `apply_op`. After Task 4, a child's TODO change inside a narrowed subtree would rewrite the parent's cookie outside the narrow. Emacs does not do that (checked above), and the plan's constraint forbids it. No test covers it.

   *Fix (applied).*
   - Task 9 routes `finish` through `OrgEditor::apply_op`, which drops splices outside the narrowed range and emits `TodoChanged` and `ListFinished`.
   - New tests: `narrowed_todo_change_keeps_outer_cookie` and `todo_change_emits_todo_changed`.
9. **Two forward dependencies in Part B.**
   - (a) Task 11 tests `table_size_default_5x2`, and the answer goes to `Editor::apply_*`. But `C-c |` and its table-size apply are built in Task 12.
   - (b) Task 7 binds every new command id, and removes the Emacs `select_up`/`select_down` rows. But the actions and stubs came only in Task 8. en-app's `every_preset_row_loads` (`crates/en-app/tests/keys.rs:112` on `loop/plan4-editing`) builds every bound command as an action, so Task 7's gate would fail. Between the two tasks, Emacs `S-↑/↓` would also do nothing.

   *Fix (applied).*
   - Task 12 runs before Task 11. The order note sits under Part B, and Task 12 creates `apply_table_size`.
   - Task 7 creates the actions and the stub handlers in `en-editor/src/actions.rs`, as plan 5 Task 7 does. The `shift_up`/`shift_down` stubs select exactly as `select_up`/`select_down` did.
10. **Four tasks are too big for one ~30-turn implementer.**
    - 5c combines `org-read-date`'s input forms with insert and planning (13 tests).
    - 6b combines the table model, a hand-written display-width table checked against Emacs, and realign (15 tests and a perf budget).
    - 6c holds ten table ops (18 tests).
    - 10 combines Shift-arrow dispatch with three prompts and their apply path (12 tests).

    *Fix (applied).* The tasks are split, with letter suffixes so no other number moves:
    - 5c-1 (typed dates, insert timestamp) and 5c-2 (schedule, deadline, remove);
    - 6b-1 (table model, display width) and 6b-2 (realign);
    - 6c-1 (cell motion, rows, rules) and 6c-2 (columns, moves, create, convert);
    - 10a (Shift-arrows) and 10b (date and priority commands).

    Review Focus pointers and File map rows are re-pointed, and Review Focus 1's `realign_changes_only_changed_rows` now points to 6b-2 (it named 6c).

## Minors

Applied:

1. `OpError` is `Copy` with `message(self) -> &'static str`, but Org's priority error names the file's range (`#+PRIORITIES: A E C` gives `'A' and 'E'`). The variant becomes `NoSuchPriority { highest: char, lowest: char }`, and the editor formats the echo.
2. `Defaults` has a hand-written `Default`. The new priority fields default to `A`/`C`/`B` there, and existing struct literals use `..Defaults::default()`.
3. Org recomputes every cookie in the section on a tick, not only the ticked item's ancestors (checked above). Builder's calls says so, and Task 2a adds a stale-unrelated-cookie case. Cookie counts are computed on the text after the edit and mapped back to the original offsets, because a recomputed cookie can sit after the tick.
4. `org-checkbox-hierarchical-statistics` decides whether a cookie counts direct children or all boxes below it. It does not decide the `[-]` state. The wording is fixed.
5. Org's `S-←/→` on a timestamp is `org-timestamp-up/down-day`: the day changes whatever field the caret is on. `S-↑/↓` change the field under the caret. Task 5b adds `shift_day`.
6. `S-←/→` cycle the bullet only on an item's first line (Org's `org-at-item-p`). A continuation line falls back to selecting.
7. `DatePurpose` was undefined, and the stale-answer test said both "refused" and "re-found". Now `AskDate { purpose: DatePurpose { Insert { active }, Schedule, Deadline }, version, at }`. When the version differs on answer, nothing changes and the echo is `Buffer changed while the prompt was open`.
8. `C-c -` on a heading (Org converts it to an item) refuses with `Not on a list item` in plan 6. It is in "Notes for later" next to `org-toggle-heading`.
9. `C-c .` with the caret on a timestamp edits that stamp and keeps its repeater and warning, as Org's `org-time-stamp` does. Task 5a has a golden case and Task 5c-1 a test.
10. Shifted punctuation: `ctrl-c !` and `ctrl-c |` also get `ctrl-c shift-1` and `ctrl-c shift-\` rows (Emacs and macOS), and Windows `ctrl-alt-shift-.` also gets `ctrl-alt->`, as plan 4 did for redo (`ctrl-?`, `ctrl-shift-/`). Task 7 presses both forms headless.
11. Property tests use seeded loops on `org-fixtures`' generators (as `random_edit` does), because plan 6 adds no dependency.
12. The drivers convert Emacs's point (a character position in a buffer decoded without CR and BOM) to a byte offset in the file's bytes, as plan 5's outline driver does.
13. Removing the Emacs `select_up`/`select_down` rows: Task 7 greps the tests that press `shift-up`/`shift-down` in the Emacs preset. Those that check selection still pass through the fallback, and only registry assertions change.
14. Task 13's Windows checklist adds this: Ctrl+Alt+arrow keys can be taken by a graphics driver's screen-rotation hotkeys.

Ledgered, not applied:

15. Plan 5's `M-S-RET` (`insert_todo_heading`) does not update the parent's TODO cookie. Org does, because `org-insert-todo-heading` calls `org-todo`. This is a follow-up issue after plan 6: one call to `update_cookies` after plan 5's insert.
16. Windows and macOS have no key for table row insert/delete, column move or single-item indent (`M-←/→`), so these are M-x only there. The user's Windows check will show whether keys are wanted.
17. Task 5a (about 60 cases over four op families) is the largest remaining task. If it runs past 30 turns, the coordinator can split the cases into two briefs (timestamps and dates; planning and priority) over the same driver.
18. Plan 5's `HeadingMoved` emit point is not plan 6's. Plan 8's contract names plan 5 for it.

## Questions for the user

1. **`C-c RET` in a table.** Org's `C-c RET` is `org-ctrl-c-ret`: in a table it inserts a rule and moves below it, and elsewhere it inserts a heading.
   - *Default (as written):* `C-c RET` inserts a heading everywhere, as plan 5 has it. The table rule-and-move goes on `C-c M-RET` (and M-x `org-table-hline-and-move`).
   - *Org-exact:* a new command `editor::ctrl_c_ret` takes plan 5's `ctrl-c enter` row. It behaves the same as today outside tables, and in a table it does Org's rule-and-move.
2. **Open question 1, corrected (not new).** Org's `C-RET` on a list item makes a heading, and Org makes an item with `M-RET`, which is zen here. The default, `C-RET` on an item makes an item, changes plan 5's behaviour on item lines. The other plan 6 questions (Shift-arrows outside the Emacs preset, the date prompt) keep their defaults.

## Final task list

1, 2a, 2b, 2c, 3, 4, 5a, 5b, 5c-1, 5c-2, 5d, 6a, 6b-1, 6b-2, 6c-1, 6c-2, 7, 8, 9, 10a, 10b, 12, 11, 13. That is 24 tasks, in this order: Task 12 runs before Task 11. The Opus branch review is still in Task 13.
