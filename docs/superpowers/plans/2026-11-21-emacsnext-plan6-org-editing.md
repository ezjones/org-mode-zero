# emacsnext Plan 6 — Org editing basics: lists and checkboxes, dates and priorities, tables — Implementation Plan

Loop label / slug: `plan6-org-editing`. High-risk (every op rewrites user text inside org-core, and the app saves it through plan 4's door): one Opus review of the branch before it lands (Task 13). Tasks marked **high-risk** below carry the most of it.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** the in-file Org editing basics the user asked for ("keep adding all the basic functionality so we have more parity with org", requests file section 1, first and last bullets):
- **Lists and checkboxes:** a new list item continues the list (bullets, numbers, checkboxes); `C-c C-c` ticks a checkbox and updates `[n/m]` and `[n%]` cookies up the tree, heading cookies included; `C-c -` cycles the bullet style; indent, outdent and move an item.
- **Dates and priorities:** `C-c .` and `C-c !` insert a timestamp, `C-c C-s` and `C-c C-d` schedule and set a deadline (a date prompt in the minibuffer); Shift-arrows change the field of a timestamp under the caret (repeaters and times kept); Shift-up/down on a heading change its priority.
- **Tables:** Tab and Shift-Tab realign and move between cells, RET goes to the next row, insert and delete rows and columns, `C-c -` a horizontal rule, `C-c |` creates a table.
- **Motion hooks (requests section 2):** plan 6 emits plan 8's `MotionEvent`s that it is the source of (`CheckboxToggled`, `ListFinished`, `TodoChanged`, `TableRealigned`) from `OrgEditor`, after the edit is applied. The one `MotionEvent` type lives in `crates/en-editor/src/motion.rs` (Task 8; see "Motion hooks" below). Plan 8 animates them. Nothing is animated here, and no event ever delays the edit.

Agenda and capture (requests section 1, middle bullets) are plan 7, not here.

**Architecture:**
- **org-core** (no GPUI, no dependencies) gets four pure modules, each returning `Splice`s and a caret: `list.rs` (parse and ops), `timestamp.rs` (parse, format, change a field, parse a typed date), `planning.rs` and `priority.rs` (heading-line ops), `table.rs` (parse, align, cell motion, row and column ops). Plan 4's `set_todo` also updates parent cookies. Emacs 30.2 makes goldens for all of it, and where it disagrees, Emacs wins.
- **en-ext** gets the new command rows and keys for all three presets.
- **en-editor** classifies the line under the caret (heading, list item, table row, timestamp) in one place and dispatches the existing keys by context, as plan 5's `M-←/→` already fall back by line. Each op is one undo step.
- **en-app** adds the date prompt on plan 3's minibuffer and runs the prompts for priority.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0`, plan 1–5 crates. No new dependencies. Emacs 30.2 (`/usr/bin/emacs`, Org 9.7.11) runs only in `tools/` scripts to make goldens; tests and the gate never need it.

**Spec:** `docs/superpowers/specs/2026-11-17-emacsnext-design.md`. The plan argues from "org-core" (ops are splices), "en-editor" (one undo step per op), "Keys", and `docs/superpowers/specs/2026-11-21-emacsnext-user-requests.md` sections 1 and 2.

**Base:** written against `loop/plan4-editing` (plan 4: save door, `set_todo`, `Stamp`, planning-line helpers, `shift_left`/`shift_right` on headings) and `loop/plan5-outline` (plan 5: `move_to`, the outline key table, `editor::insert_heading` on `C-RET`, `alt-enter` still zen). Plans 4 and 5 are merged to main before Task 1 starts. Where plan 5 or a later fix renamed something, follow the code on main and the plan's intent, and say so in the task report.

## Open questions for the user

Each question has a default. The plan is written to its default, so work does not wait on an answer.

1. **Plain RET in a list item.** Org's RET only inserts a newline; `M-RET` makes the next item, and here `M-RET` is zen (#112). Org's `C-RET` on an item makes a *heading* (checked in Emacs 30.2, architect ruling 1), so making it an item here is a product call: it changes plan 5's `C-RET` on item lines from heading to item.
   - *Default:* RET stays a newline in a list (Org's behaviour). `C-RET` on an item inserts the next item after the current item's whole subtree (Org's `org-insert-item` with `org-M-RET-may-split-line` nil), `C-S-RET` and `M-S-RET` the same with a `[ ]`. `C-RET` on a heading or body line is plan 5's heading insert, unchanged. The Emacs preset also keeps `C-c RET`, which inserts a heading even on an item. A plan 5 outline golden with `C-RET` on an item goes to `KNOWN_DIFFS` citing this question.
   - *Alternative:* a setting `list_enter_continues` (off) where RET at the end of an item makes the next item, and RET on an empty item ends the list. Not built unless you want it; it is Task 9's last step if the answer is yes.
2. **Shift-arrows outside the Emacs preset.** `Shift+←/→/↑/↓` select text on Windows and macOS (Emacs preset: only `←/→` are Org's, plan 4; `↑/↓` select today).
   - *Default:* in the Emacs preset, `S-↑/↓` become Org's (priority, timestamp, plain text still selects when the caret is on nothing Org-ish); `S-←/→` keep plan 4's TODO states and now also change a timestamp or cycle a list bullet. Windows gets `Ctrl+Alt+arrows` for the same four commands. macOS has no key (M-x only), because every nearby chord is taken.
3. **The date prompt.** Org's calendar popup is a keyboard-driven month grid.
   - *Default:* a minibuffer line with a live preview (`=> Tue 2026-11-24`), taking Org's input forms: `+1w`, `++2d`, `fri`, `12-1`, `2026-12-01`, `14:30`, `.` and an empty answer for today. No calendar grid in plan 6; plan 8 or later may add one.

## Builder's calls (decided here; the user can override)

- **Org-exact, checked by Emacs.** Like plans 4 and 5, our own elisp drivers (`tools/org-golden-list.el`, `tools/org-golden-date.el`, `tools/org-golden-table.el` with `.sh` wrappers copied from `tools/org-golden-outline.sh`) run Emacs 30.2 `--batch -Q` over inputs written fresh for this repo, with `LC_ALL=C TZ=UTC`, a fixed "now" (`2026-11-21 Sat 10:00`), lock, backup and auto-save files off, and `y-or-n-p`/`yes-or-no-p` stubbed to record a prompt and return nil. Their output is committed as test expectations. A case prints the final text and `point=<byte offset>` in `<case>.after.point`, so the caret is checked too. Each comparison test has a `KNOWN_DIFFS` list that fails when an entry matches (it cannot go stale), as in plan 5 Task 2a. Org defaults are the target: the user's config sets only `org-insert-heading-respect-content t` (in the user's Emacs config), which plan 5 already follows.
- **Which line a command acts on** (the one place that decides is `org_core::context_at(doc, offset) -> LineContext`, Task 1):
  - The line's kind only: `Heading(idx)`, `ListItem(idx)` (the item's first line and its continuation lines), `TableRow` (first non-blank character `|`, outside a closed block; Task 6b-1's `table_at` agrees), `Text`.
  - A timestamp under the caret is a separate query, `timestamp_at(doc, offset)` (Task 5b), not a `LineContext` value: the Shift-arrow handlers ask it first, in Org's `org-shiftup` order (timestamp, then heading, then item, then the fallback), and `C-c .` asks it to edit a stamp under the caret. Every other command goes by the line's kind, so `C-RET` on `- call <2026-11-21 Sat>` inserts an item wherever the caret is.
  - A code or example block's lines, a drawer, and a comment line are `Text` for lists and tables: `- x` inside `#+begin_src` is not an item (CLAUDE.md: blocks match only when closed before the next headline or EOF).
  - A command on a context it does not serve says Org's text (`Not on a list item`, `Not in a table`, `Not on a timestamp`, `C-c C-c can do nothing useful here`) through `EditorEvent::Message`.
- **Contextual keys, no new key for an old gesture.** `Tab`, `RET`, `M-←/→/↑/↓`, `M-S-←/→`, `C-RET` and `C-S-RET` are plan 4 and 5 commands. Their handlers branch on `context_at`; their registry rows do not change. Only the new commands in the table below get new rows (plan 5 binds no `M-S-↑/↓` in the Emacs preset, so `shift_meta_up/down` are new rows).
- **Dispatch is by command id, never by key,** so it holds in every preset whatever key the preset uses (plan 5: Windows `alt-shift-up` is `move_subtree_up`):

| command (plan) | heading | list item | table row | other |
|---|---|---|---|---|
| `editor::promote` / `demote` (5, `M-←/→`) | plan 5 | outdent / indent the item alone | move the column left / right | plan 5 (word motion) |
| `editor::promote_subtree` / `demote_subtree` (5, `M-S-←/→`) | plan 5 | outdent / indent with its children | delete the column / insert one left of the caret's | plan 5 |
| `editor::move_subtree_up` / `down` (5, `M-↑/↓`) | plan 5 | move the item with its children | move the row up / down | plan 5 |
| `editor::shift_meta_up` / `down` (6, `M-S-↑/↓`) | no change, `Not in a table` | no change, `Not in a table` | delete the row / insert a row above | no change, `Not in a table` (Org drags the line; not in plan 6) |
| `editor::insert_heading` / `insert_todo_heading` (5, `C-RET`, `C-S-RET`) | plan 5 | insert an item / a `[ ]` item (question 1) | plan 5 | plan 5 |
| `editor::cycle_local` / `cycle_global` (4, `Tab`, `S-Tab`) | plan 4 | plan 4 | next / previous cell | plan 4 |
| `editor::newline` (4, `RET`) | plan 4 | plan 4 (newline) | next row | plan 4 |

- **Lists.**
  - Bullets `-`, `+`, `*` (only when indented, so it is never a heading), `1.` and `1)`; counter `[@n]`; checkbox `[ ]`, `[X]`, `[-]`; description `tag ::`.
  - Nesting by indentation; an item ends at the next line indented no deeper than its bullet that is not blank, or at the second blank line in a row, or at a headline (Org's rules; the goldens check the blank-line cases).
  - Inserting an item copies the bullet, the indentation and, for numbers, renumbers the following siblings (`org-list-repair`). `C-RET` on a checkbox item adds `[ ]`.
  - `C-c -` cycles `-`, `+`, `1.`, `1)` by Org's `org-list-demote-modify-bullet`-free order (the golden decides) and applies to the whole list. On a plain text line it makes it an item. On a table row it is the horizontal rule (Org's `org-ctrl-c-minus`).
- **Checkboxes and cookies.** `C-c C-c` on a checkbox item toggles `[ ]`/`[X]`; a parent with a checkbox shows `[-]` when children are mixed and flips with them (Org's `org-list-struct-fix-box`). Cookies count direct children only (`org-checkbox-hierarchical-statistics` `t`, Org's default). Cookies `[n/m]` and `[n%]` on an item and on a heading are recomputed in the same splice set: Org recomputes *every* cookie in the section on a tick, a stale unrelated one included (checked in Emacs 30.2), so plan 6 does too. Counts are computed on the text after the edit and mapped back to offsets in the original text. A heading cookie counts child TODO headings when it has any, otherwise the checkboxes in its entry (Org's default `org-hierarchical-todo-statistics` `t`; the goldens decide the edge cases). `COOKIE_DATA` is honoured for `checkbox`, `todo` and `recursive` only if the goldens agree with a small rule; otherwise it is a note for later. Changing a TODO state with plan 4's `set_todo` updates the parent heading's cookie too (Task 4), because Org does.
- **Timestamps.** Parsed and written by hand in org-core (no orgize, which is only read-side display detail). Forms: `<2026-11-21 Sat>`, with `10:00`, `10:00-11:30`, repeater `+1w` `++1w` `.+1w`, warning `-2d`, and ranges `<a>--<b>`. Only the field under the caret changes, so repeaters, times and warnings survive. The weekday name is recomputed with English day names (as `Stamp::inactive`).
- **Shift-arrows on a timestamp** follow `org-timestamp-change`: `S-↑/↓` change year, month, day, hour, minute, and repeater or warning unit by caret position; minutes step by Org's rounding (the golden decides); caret on the weekday name or a bracket changes the day. `S-←/→` change the day whatever field the caret is on (`org-timestamp-up-day`). The caret stays on the same field.
- **Shift-arrows on an item** (`S-←/→` cycle the bullet) act only on the item's first line (Org's `org-at-item-p`); a continuation line falls back to selecting.
- **Priorities.** `[#A]` after the keyword; range from `#+PRIORITIES: A C B` (highest, lowest, default) if present, else `A C B`. `S-↑` raises, `S-↓` lowers, wrapping as Org does; on a heading with none it sets the default first. `C-c ,` asks for a letter, space removes.
- **Planning.** `C-c C-s` and `C-c C-d` write or replace the `SCHEDULED:`/`DEADLINE:` part of the planning line in Org's order and spacing (golden), keeping `CLOSED:` and any repeater of the old stamp. `M-x org-remove-schedule` and `org-remove-deadline` (no keys) remove one; an empty planning line is deleted with its newline, as plan 4's CLOSED removal does.
- **Tables.**
  - Parse `|` rows (indented allowed) and `|-` rule rows; keep a `#+TBLFM:` line and `#+NAME`/`#+CAPTION` lines untouched; formulas are not computed.
  - Realign pads cells to the column width with Org's alignment: a column is right-aligned when at least 60% of its non-empty cells are numbers (`org-table-number-fraction` is 0.5 in the goldens' Emacs; the golden decides), width cookies `<10>`, `<l>`, `<r>`, `<c>` honoured. Widths use display width: the wide-character table (CJK, emoji) is hand-written in org-core because org-core has no dependencies, and tested against Emacs's `string-width` in the golden.
  - Realign only splices rows whose text changes. Typing in a cell does not realign until Tab, RET or `C-c C-c` (Org).
  - `Tab`: realign, next cell; in the last cell of the last row, a new row. `S-Tab`: previous cell. `RET`: realign, next row (the golden decides the column), a new row at the end. `M-S-↓` inserts a row above, `M-S-↑` deletes the row, `M-S-→` inserts a column left of the caret's, `M-S-←` deletes it, `M-↑/↓` move the row, `M-←/→` the column. `C-c -` inserts a rule below, `C-c M-RET` (`ctrl-c alt-enter`, see Keys) a rule and moves below it, `C-c |` makes a table (a region becomes a table, else a prompt `Table size CxR`, default `5x2`, as Org).
  - `C-c C-c` in a table realigns. Not in plan 6: sort, transpose, field editing (`C-c ``), `S-RET` copy-down and formulas.
- **Line endings, BOM and depth.** Added newlines follow the file's first line ending (CRLF or LF); the BOM stays at byte 0 and the caret never sits before it; headings have no depth cap (heading cookies at level 40 work).
- **Motion hooks: plan 8's `MotionEvent`, defined once.**
  - The type lives in `crates/en-editor/src/motion.rs` (pure, std only), because en-app depends on en-editor and `OrgEditor` cannot name a type in en-app. Plan 8 owns the variant list (its Shared interfaces, plan 7's variants included, plus `from_user` on `ListFinished`). Plan 6 Task 8 owns the file. Plan 8's `en-app/src/motion/events.rs` is `pub use en_editor::motion::MotionEvent;`. Whichever plan runs first creates the file with that list, and a new variant is added to plan 8's list.
  - Emitted with `impl EventEmitter<MotionEvent> for OrgEditor` and `cx.emit(..)`, from `OrgEditor::apply_op` after the splices are applied, in the same main-thread turn. An editor with `path() == None` emits nothing. Undo, redo and file open emit nothing.
  - Plan 6 emits only:
    - `CheckboxToggled { offset, checked }` for the box the user toggled (`offset` = its `[`);
    - `TodoChanged { offset, from, to }` for a TODO change (heading line start, keywords before and after);
    - `ListFinished { offset, from_user: true }`, when a tick or TODO change makes a parent's children all done that were not all done before (once per gesture, for the outermost such parent: its line start, or the list's first item when the list has no parent item and no heading);
    - `TableRealigned { first_row, last_row }`, the byte offsets of the starts of the first and last changed lines, only when a table op changed a row.
  - All offsets are in the text after the edit. One gesture emits one batch in this order: `CheckboxToggled` or `TodoChanged`, then `ListFinished`; table ops emit one `TableRealigned`. Reduce-motion lives in plan 8; plan 6 only emits.
- **Keys.** New rows, all in `crates/en-ext/src/lib.rs` only, `in_mx: true`, context `OrgEditor`:

| id | M-x name | Emacs | Windows | macOS | menu |
|---|---|---|---|---|---|
| `editor::ctrl_c_ctrl_c` | `org-ctrl-c-ctrl-c` | `ctrl-c ctrl-c` | `ctrl-alt-c` | `ctrl-c ctrl-c` | Edit/82 `Tick / Realign` |
| `editor::toggle_checkbox` | `org-toggle-checkbox` | `ctrl-c ctrl-x ctrl-b` | — | — | — |
| `editor::ctrl_c_minus` | `org-ctrl-c-minus` | `ctrl-c -` | `ctrl-alt--` | `ctrl-c -` | — |
| `editor::timestamp` | `org-timestamp` | `ctrl-c .` | `ctrl-alt-.` | `ctrl-c .` | Edit/84 `Insert Timestamp…` |
| `editor::timestamp_inactive` | `org-timestamp-inactive` | `ctrl-c !`, `ctrl-c shift-1` | `ctrl-alt-shift-.`, `ctrl-alt->` | `ctrl-c !`, `ctrl-c shift-1` | — |
| `editor::schedule` | `org-schedule` | `ctrl-c ctrl-s` | `ctrl-alt-s` | `ctrl-c ctrl-s` | Edit/86 `Schedule…` |
| `editor::deadline` | `org-deadline` | `ctrl-c ctrl-d` | `ctrl-alt-d` | `ctrl-c ctrl-d` | Edit/88 `Deadline…` |
| `editor::remove_schedule` / `remove_deadline` | `org-remove-schedule` / `org-remove-deadline` | — | — | — | — |
| `editor::priority` | `org-priority` | `ctrl-c ,` | `ctrl-alt-p` | `ctrl-c ,` | — |
| `editor::shift_up` / `shift_down` | `org-shiftup` / `org-shiftdown` | `shift-up` / `shift-down` | `ctrl-alt-up` / `ctrl-alt-down` | — | — |
| `editor::table_create` | `org-table-create-or-convert-from-region` | `ctrl-c \|`, `ctrl-c shift-\` | `ctrl-alt-t` | `ctrl-c \|`, `ctrl-c shift-\` | — |
| `editor::shift_meta_up` / `shift_meta_down` | `org-shiftmetaup` / `org-shiftmetadown` | `alt-shift-up` / `alt-shift-down` | — | — | — |
| `editor::table_hline_move` | `org-table-hline-and-move` | `ctrl-c alt-enter` | — | — | — |

  - `editor::shift_left`/`shift_right` (plan 4) gain Windows `ctrl-alt-left/right`; the Emacs rows `select_up`/`select_down` on `shift-up`/`shift-down` are removed (Org's `shift_up`/`shift_down` fall back to selecting, as plan 4's `shift_todo` does).
  - No Windows row begins with `ctrl-x` or `ctrl-c`; `no_conflicts`, `no_shadowing`, `no_prefix_clash` pass in every preset. `Ctrl+Alt` rows are checked against AltGr layouts only by the user's visual check (Task 13).
  - Org's `C-c RET` is `org-ctrl-c-ret` (rule and move in a table, heading elsewhere). Plan 5's approved `ctrl-c enter` row stays `editor::insert_heading`, so `C-c RET` inserts a heading in a table too, and rule-and-move uses `ctrl-c alt-enter` (`C-c M-RET`). Org-exact `C-c RET` would move plan 5's row to a new command and is a question for the user (architect ruling 1); the Task 7 report says so. M-x `org-table-hline-and-move` always works.
  - Shifted punctuation gets both spellings, as plan 4's redo does (`ctrl-?`, `ctrl-shift-/`): `ctrl-c !` and `ctrl-c shift-1`, `ctrl-c |` and `ctrl-c shift-\`, Windows `ctrl-alt-shift-.` and `ctrl-alt->`. Task 7 presses both forms headless.

## Global Constraints

Plans 1–5's constraints stay binding: CLAUDE.md "Rules", "Plan 2 rules", "Plan 3 rules", plan 4's editing rules and plan 5's outline rules. Restated and added:

- **All edits are splices.** Every op returns `Splice`s plus a caret over the source text; untouched bytes stay exactly as they were; nothing re-emits text from a tree. A realign touches only rows that change, a checkbox toggle changes only the `[ ]` bytes and the cookies it must.
- **One door for user files.** No new writer. Edits change the buffer; bytes reach disk only through plan 4's `save_file`. Test writes into a tempdir end `// gate: allowed`. Tests never touch `~/org` or the Windows Documents\org folder; the user's check uses `~/emacsnext-scratch/check`.
- **Org's rules, checked by Emacs.** Goldens decide bytes and caret. A difference that is a product call goes to the user (`tools/board.sh wait`), stays in `KNOWN_DIFFS` with a comment, and Task 9-12 tests assert the op's bytes as they are.
- **Never lose or damage text.**
  - Every op is idempotent where Org's is, and refuses with a message rather than guess (a half-open table, a timestamp with an unparsable field, a list inside an unclosed block).
  - Property test: for random documents and positions, an op's splices never touch bytes outside the line range it names (checked per module).
  - Undo restores the bytes exactly.
- **One undo step per command**, including cookies updated up the tree in the same step. Undo shows the edited place and restores no fold state (plan 4).
- **Narrowing and folds.** An op whose splices (cookies of ancestors included) reach outside a narrowed range updates only inside it and says nothing else; it never refuses a tick. This is Org's behaviour (a TODO change under `org-narrow-to-subtree` leaves the parent's cookie alone, checked in Emacs 30.2). It holds for the TODO path too: Task 9 routes plan 4's `todo_ui::finish` through `apply_op`. An edit inside a fold reveals it (plan 4's `typing_at_folded_heading_end_reveals_and_aborts` rule).
- **Line endings, BOM, depth** as in "Builder's calls".
- **Per-keystroke work is unchanged.** Ops scan the caret's own block (list, table, entry) and the ancestors' cookies; they never scan the whole file, except a heading cookie, which scans its own entry. Plain typing never calls into these modules, beyond `context_at` at a command key.
- **Motion events** are plan 8's `MotionEvent` (one type, `en-editor/src/motion.rs`), emitted only as "Motion hooks" says; a test per emitting task asserts the events and that the text, caret and undo stack equal the result with no subscriber. No event code path reads the clock.
- **Keys** only in `en-ext`'s tables; every new command in all three presets ("—" allowed); a key string is spelled nowhere else.
- **Headless tests** use `#[gpui_kit::test]`, assert on text, offsets, rows, motion events and echo text, never font metrics; Linux runs set `WAYLAND_DISPLAY=`.
- **Every task:** test first (Expected: FAIL), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. Task 13 runs `tools/gate.sh --full`.

## Review Focus

For the one Opus review of the branch (Task 13). Most likely to bite first.

1. **No text lost or damaged by a list or table op.** Blank-line list ends, items inside blocks, a list at EOF without a newline, CRLF and BOM, a table with a wide character. → Task 1 `item_in_src_block_is_text`, `blank_line_ends_list`; Task 2b `splices_stay_in_item_range`; Task 6b-2 `realign_changes_only_changed_rows`, `crlf_table_keeps_crlf`; Task 6c-1 and 6c-2 `splices_stay_in_table`.
2. **Cookies are right up the tree and in one undo step.** Nested items, checkbox heading cookie versus TODO-child heading cookie, `[n%]`, a tick under a narrowed root. → Task 3 `tick_updates_all_ancestors`, `partial_shows_dash`; Task 4 `todo_change_updates_parent_cookie`; Task 9 `tick_is_one_undo_step`, `narrowed_tick_updates_inside_only`, `narrowed_todo_change_keeps_outer_cookie`.
3. **Timestamps keep what they are not changing.** Repeaters, warnings, times, ranges, weekday recomputed. → Task 5b `change_day_keeps_repeater_and_time`, `range_changes_one_side`; goldens.
4. **Planning and priority edits match Org byte for byte,** including `CLOSED:` order and the empty planning line. → Task 5c-2, 5d goldens.
5. **Context dispatch does not steal old keys.** `Tab` still cycles folds on text, `RET` still breaks a line, `M-↑` still moves a heading, `S-↑` still selects when the caret is on nothing Org-ish. → Task 8 `old_keys_unchanged_on_text`; Task 10a `shift_up_on_text_selects`; Task 12 `tab_on_text_still_cycles`.
6. **Keys per preset.** No shadowing, no `ctrl-x`/`ctrl-c` prefix on Windows, `alt-enter` still zen. → Task 7 `plan6_keys_per_preset`, `windows_has_no_ctrl_x_or_ctrl_c_prefix`.
7. **Motion events never change the result, and match plan 8's contract.** → Task 8 `motion_event_does_not_change_text`, `events_use_plan8_contract`; Task 9 `todo_change_emits_todo_changed`.

---

## Shared interfaces

### org-core (Tasks 1–6c-2; no GPUI, no dependencies)

```rust
pub enum LineContext { Heading(usize), ListItem(usize), TableRow, Text }   // the line's kind only; a timestamp under the caret is timestamp_at
pub fn context_at(doc: &Document, offset: usize) -> LineContext;

// list.rs
pub enum Bullet { Dash, Plus, Star, Dot(u32), Paren(u32) }
pub enum Check { None, Empty, Done, Partial }
pub struct Item { pub bullet: Bullet, pub indent: usize, pub range: Range<usize>, pub check: Check,
                  pub counter: Option<u32>, pub tag: Option<Range<usize>>, pub cookie: Option<Range<usize>>, pub parent: Option<usize>, pub children: Vec<usize> }
pub fn list_item_at(doc: &Document, offset: usize) -> Option<ListRef>;      // list of items + index of the item
pub fn insert_item(doc: &Document, offset: usize, with_checkbox: bool) -> Result<OpResult, OpError>;
pub fn cycle_bullet(doc: &Document, offset: usize) -> Result<OpResult, OpError>;
pub fn indent_item(doc: &Document, offset: usize, subtree: bool, out: bool) -> Result<OpResult, OpError>;
pub fn move_item(doc: &Document, offset: usize, down: bool) -> Result<OpResult, OpError>;
pub fn toggle_checkbox(doc: &Document, offset: usize) -> Result<OpResult, OpError>;     // C-c C-c on an item
pub fn update_cookies(doc: &Document, offset: usize) -> Vec<Splice>;                    // item and heading cookies from offset up

// timestamp.rs
pub struct Timestamp { pub range: Range<usize>, pub active: bool, pub date: (i32, u8, u8), pub time: Option<(u8, u8)>, pub end_time: Option<(u8, u8)>,
                       pub repeater: Option<(Range<usize>, char, u32, char)>, pub warning: Option<(Range<usize>, u32, char)> }
pub enum Field { Year, Month, Day, Hour, Minute, RepeaterValue, RepeaterUnit, WarningValue, WarningUnit }
pub fn timestamp_at(doc: &Document, offset: usize) -> Option<Timestamp>;
pub fn change_field(doc: &Document, offset: usize, delta: i32) -> Result<OpResult, OpError>; // S-up/down: the field under the caret
pub fn shift_day(doc: &Document, offset: usize, delta: i32) -> Result<OpResult, OpError>;    // S-left/right: the day (org-timestamp-up-day)
pub fn parse_date(input: &str, now: Stamp, default: Option<&Timestamp>) -> Result<DateAnswer, DateError>; // org-read-date's forms
pub fn insert_timestamp(doc: &Document, offset: usize, ans: &DateAnswer, active: bool) -> OpResult; // on a stamp: edits it, keeps repeater and warning

// planning.rs, priority.rs
pub enum PlanKind { Scheduled, Deadline }
pub fn set_planning(doc: &Document, heading: usize, kind: PlanKind, ans: Option<&DateAnswer>) -> Result<OpResult, OpError>; // None removes
pub fn priority_step(doc: &Document, heading: usize, up: bool) -> Result<OpResult, OpError>;
pub fn set_priority(doc: &Document, heading: usize, letter: Option<char>) -> Result<OpResult, OpError>;

// table.rs
pub struct Table { pub range: Range<usize>, pub rows: Vec<TableRow> /* Cells(Vec<Range>) | Rule */, pub formulas: Vec<Range<usize>> }
pub fn table_at(doc: &Document, offset: usize) -> Option<Table>;
pub fn realign(doc: &Document, offset: usize) -> Result<OpResult, OpError>;
pub fn next_cell(doc: &Document, offset: usize, back: bool) -> Result<OpResult, OpError>;  // Tab / S-Tab; adds a row at the end
pub fn next_row(doc: &Document, offset: usize) -> Result<OpResult, OpError>;               // RET
pub fn insert_row(..)/delete_row(..)/insert_column(..)/delete_column(..)/move_row(.., down)/move_column(.., right);
pub fn insert_hline(doc: &Document, offset: usize, and_move: bool) -> Result<OpResult, OpError>;
pub fn create_table(doc: &Document, offset: usize, cols: usize, rows: usize, region: Option<Range<usize>>) -> Result<OpResult, OpError>;
```

New `OpError` variants (messages in `OpError::message`; `OpError` stays `Copy`): `NotInList`, `NotInTable`, `NotOnTimestamp`, `NoSuchPriority { highest: char, lowest: char }` (the editor formats Org's `Priority must be between 'A' and 'C'` from the fields; `message` returns a fixed fallback), `BadDate`, `TableTooWide` is not needed (no cap). `Defaults` and `FileSettings` gain the priority range; `Defaults`' hand-written `Default` gives `A`, `C`, `B`, and existing struct literals use `..Defaults::default()`. `Timestamp`/`DateAnswer` derive `Debug, Clone, PartialEq, Eq`; every public type does (CLAUDE.md).

### en-editor (Tasks 8–12)

The one motion type (plan 8's contract, defined here so `OrgEditor` can emit it; plan 8's `en-app/src/motion/events.rs` re-exports it):

```rust
// motion.rs (pure, std only). Variant list owned by plan 8 (Shared interfaces); plan 6 emits the four marked "plan 6".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MotionEvent {
    CheckboxToggled { file: PathBuf, offset: usize, checked: bool },          // plan 6: the toggled box's `[`, after the splice is applied
    ListFinished { file: PathBuf, offset: usize, from_user: bool },           // plan 6: see Builder's calls "Motion hooks"
    TodoChanged { file: PathBuf, offset: usize, from: Option<String>, to: Option<String> }, // plan 6 (plan 4's TODO path via apply_op)
    TableRealigned { file: PathBuf, first_row: usize, last_row: usize },      // plan 6: byte offsets of the first and last changed line starts
    CaptureOpened,                                                            // plan 7
    CaptureFiled { file: PathBuf, heading_offset: Option<usize> },            // plan 7
    CaptureAborted,                                                           // plan 7
    AgendaViewChanged { from: String, to: String },                           // plan 7
    HeadingMoved { file: PathBuf, from: usize, to: usize },                   // plan 5 refile/move
}

// editor.rs
impl EventEmitter<MotionEvent> for OrgEditor {}
pub enum DatePurpose { Insert { active: bool }, Schedule, Deadline }
// EditorEvent gains: AskDate { purpose: DatePurpose, version: u64, at: usize }, AskPriority { heading: usize, version: u64 }, AskTableSize { version: u64, at: usize }
// (en-app's EditorEvent match has a `_ => {}` arm, so these compile before Task 11 handles them.)
// An answer whose `version` is not the editor's current version changes nothing and echoes `Buffer changed while the prompt was open`.
pub fn apply_op(&mut self, r: OpResult, events: Vec<MotionEvent>, cx: &mut Context<Self>) -> bool; // one undo step; drops splices (and their events) outside a narrowed range
```

---

## File map

| File | Role | Task |
|---|---|---|
| `crates/org-core/src/{context.rs, list.rs, list_ops.rs}`, `tests/{list.rs, list_ops.rs, list_golden.rs}`, `tools/org-golden-list.{sh,el}`, `tests/golden/list/*` | list model, item ops, cookies | 1, 2a, 2b, 2c, 3 |
| `crates/org-core/src/ops/{todo.rs, todo_line.rs}`, `tests/todo_cookie.rs` | TODO change updates parent cookie | 4 |
| `crates/org-core/src/{timestamp.rs, date.rs, planning.rs, priority.rs}`, `tests/{timestamp.rs, date.rs, planning.rs, priority.rs, date_golden.rs}`, `tools/org-golden-date.{sh,el}`, `tests/golden/date/*` | timestamps, dates, planning, priority | 5a, 5b, 5c-1, 5c-2, 5d |
| `crates/org-core/src/{table.rs, table_ops.rs, width.rs}`, `tests/{table.rs, table_ops.rs, table_golden.rs}`, `tools/org-golden-table.{sh,el}`, `tests/golden/table/*` | tables | 6a, 6b-1, 6b-2, 6c-1, 6c-2 |
| `crates/en-ext/src/lib.rs`, `tests/keys.rs` | keys, menus | 7 |
| `crates/en-editor/src/{motion.rs (new: the one `MotionEvent` type), context.rs (new), editor.rs, actions.rs}` | motion events, `apply_op`, context dispatch | 8 |
| `crates/en-editor/src/{list_cmds.rs, date_cmds.rs, table_cmds.rs}`, `tests/{list_cmds.rs, date_cmds.rs, table_cmds.rs}`; `crates/en-app/src/todo_ui.rs` (TODO path through `apply_op`) | commands | 9, 10a, 10b, 12 |
| `crates/en-app/src/{date_prompt.rs (new), workspace.rs}`, `tests/date_prompt.rs` | date, priority and table-size prompts | 11 |
| `docs/perf.md`, `CLAUDE.md` | timings, plan 6 rules | 1, 13 |

---

## Part A — org-core (no GPUI)

### Task 1: org-core — `context_at` and the list model

**Files:**
- Create: `crates/org-core/src/{context.rs, list.rs}`, `crates/org-core/tests/list.rs`
- Modify: `crates/org-core/src/{lib.rs, ops/splice.rs}` (`OpError` variants), `CLAUDE.md`: a "Plan 6 (org editing) rules" section, one line per Global Constraint.

**Interfaces:**
- Consumes: plan 1's `Document`, block and drawer scanners (blocks and drawers closed before the next headline).
- Produces: `LineContext`, `context_at`, `Item`, `list_item_at`, plus `list_of(doc, offset)` returning the whole list's items with parents and children.

- [ ] **Step 0:** Check the base: `git log --oneline main` shows plans 4 and 5, and `grep -n "fn move_to\|fn set_todo" crates/org-core/src -r` finds both. If not, stop and tell the coordinator.
- [ ] **Step 1: Write the failing tests** (`tests/list.rs`), each input written fresh:
  - `bullets_recognised`: `-`, `+`, indented `*`, `1.`, `1)`, `[@3]` counter, `tag ::`, checkboxes `[ ] [X] [-]`.
  - `star_at_column_zero_is_heading`: `* A` is a heading, ` * a` is an item.
  - `nesting_by_indent`: parents and children of a three-level list.
  - `blank_line_ends_list`: one blank line keeps the list, two end it; a blank then a deeper-indented paragraph belongs to the item.
  - `item_in_src_block_is_text`: and in an unclosed block, which is plain text, so it IS an item (CLAUDE.md rule).
  - `heading_ends_list`.
  - `crlf_and_bom_offsets`: item ranges are byte ranges into the original text.
  - `context_at_cases`: heading line, item line, item continuation line (is the item), table row (first non-blank `|`; `|` inside a closed src block is `Text`), an item line holding a timestamp (still `ListItem`), body text. Timestamp edges are Task 5b's (`timestamp_at`).
  - Property test `list_ranges_partition_lines`: random generated lists never overlap and cover whole lines. Property tests in plan 6 are seeded loops over `org-fixtures`' generators (as `random_edit` is), no new dependency.
- [ ] **Step 2:** `cargo test -p org-core --test list`. Expected: FAIL.
- [ ] **Step 3:** Implement. The scan is local: find the list around `offset` by walking lines up and down within the entry (per-keystroke rule).
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): context_at and the list model`.

### Task 2a: Emacs goldens for list ops (driver, cases, comparison)  [high-risk: golden quality]

**Files:**
- Create: `tools/org-golden-list.{sh,el}`, `crates/org-core/tests/golden/list/<case>.{before.org,cmd,after.org,after.point}`, `crates/org-core/tests/list_golden.rs`
- Modify: `.gitattributes` (`crates/org-core/tests/golden/list/* -text`)

**Interfaces:** `.cmd` lines `line=<L> col=<C> op=<op>` (1-based line, column in chars) with `op` one of `insert-item`, `insert-item-checkbox`, `cycle-bullet`, `indent`, `outdent`, `indent-subtree`, `outdent-subtree`, `move-up`, `move-down`, `ctrl-c-ctrl-c`, `toggle-checkbox`, `todo:<KW>` (a TODO change on heading N, for Task 4). `insert-item` calls `org-insert-item` and `insert-item-checkbox` calls `(org-insert-item t)`, both with `org-M-RET-may-split-line` bound to nil. Never `org-insert-heading-respect-content`: on an item it makes a heading. With the default split, `org-meta-return` moves the item's children under the new item. Insert cases put the caret at the end of the item's first line, and one case right after the bullet, where Org inserts before. The driver also calls `org-cycle-list-bullet`, `org-indent-item`, `org-outdent-item`, `org-indent-item-tree`, `org-outdent-item-tree`, `org-move-item-up/down`, `org-ctrl-c-ctrl-c`, `org-toggle-checkbox`, `org-todo`. Point is printed as a byte offset into the file's bytes: Emacs's point counts characters in a buffer decoded without CR and BOM, so the driver converts it, as plan 5's outline driver does.

- [ ] **Step 1:** Write about 40 cases: every bullet kind; insert after a nested item (respect content) and at the end of the list, with and without a trailing newline; numbered renumbering; a counter; `C-RET` on a checkbox item; on a description item; cycle bullet in a nested list; indent/outdent with children; move item with children; tick one, tick the last child, untick; `[1/3]` and `[33%]` on an item and on a heading; a heading cookie over TODO children and over checkboxes; a cookie in a heading that has both; nested lists with a cookie at each level; CRLF; a list at EOF with no newline; a list inside a block; blank-line-ended lists; a tick in a section that also holds a stale unrelated cookie (Org rewrites it); `todo:DONE` on a repeating child (it goes to `KNOWN_DIFFS`, see Task 4).
- [ ] **Step 2:** Run `tools/org-golden-list.sh`. Every case gets `.after.org` and `.after.point`, or `.error`. Check CRLF with `xxd` and that no lock or backup file appeared. Commit the goldens.
- [ ] **Step 3:** Write `list_goldens_match_emacs` with `KNOWN_DIFFS` as described. It dispatches each case through a `match` on the op name with an `ENABLED_OPS` list. Here the list is empty and the match has only the `todo:` arm (`set_todo` exists). A case whose op is not enabled is skipped and counted, so the test compiles and passes now without `#[ignore]`. Each later task adds its arms and op names (2b, 2c, 3, 4). Task 4 asserts that no case was skipped. The same scheme is used for `date_golden.rs` (last: 5d) and `table_golden.rs` (last: 6c-2).
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `test(core): Emacs 30.2 goldens for list ops`.

### Task 2b: org-core — insert item, cycle bullet, renumber  [high-risk]

**Files:**
- Create: `crates/org-core/src/list_ops.rs`, `crates/org-core/tests/list_ops.rs`
- Modify: `crates/org-core/src/{lib.rs, list.rs}`, `crates/org-core/tests/list_golden.rs` (enable `insert-item`, `insert-item-checkbox`, `cycle-bullet`)

**Interfaces:** `insert_item`, `cycle_bullet`, and `renumber(list)` (internal, used by Task 2c).

- [ ] **Step 1: Write the failing tests:**
  - `insert_after_respects_content`: with the caret after the bullet's text start, the new item goes after the item's nested children and continuation lines (Org's `org-insert-item`, split off), at the item's indent, with the same bullet; numbered lists renumber the rest (`1.` `2.` `3.` become `1.` `2.` `3.` with the new one in place).
  - `insert_with_checkbox_adds_box`; `insert_in_description_list_adds_tag_prompt_text` (the golden decides the text).
  - `eof_without_newline_gets_one`, `crlf_insert_uses_crlf`.
  - `cycle_bullet_whole_list`: all siblings change together, nested lists are left alone.
  - `splices_stay_in_item_range`: property test, random lists, splices only within the list's line range.
  - `caret_lands_after_bullet` (and after the checkbox); `caret_before_bullet_text_inserts_before` (golden).
  - `cycle_bullet_on_heading_refused`: `cycle_bullet` (the `C-c -` op, which also turns a plain text line into an item) on a heading changes nothing and gives `NotInList` (`Not on a list item`). Org converts the heading to an item; see Notes for later.
  - The golden cases for these ops pass.
- [ ] **Step 2:** `cargo test -p org-core --test list_ops --test list_golden`. Expected: FAIL.
- [ ] **Step 3:** Implement. Differences from Emacs: fix the code, or list them in `KNOWN_DIFFS` with a comment and ask the user if it is a product call.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): insert list item, cycle bullet, renumber`.

### Task 2c: org-core — indent, outdent and move an item  [high-risk]

**Files:** Modify: `crates/org-core/src/list_ops.rs`, `crates/org-core/tests/list_ops.rs`, `tests/list_golden.rs` (enable the indent, outdent and move ops).

**Interfaces:** `indent_item(.., subtree, out)`, `move_item(.., down)`. `M-←/→` act on the item alone (its children keep their place relative to the list: Org's `org-indent-item`), `M-S-←/→` on its subtree; `M-↑/↓` swap the item with its sibling, children and continuation lines with it.

- [ ] **Step 1: Write the failing tests:** `indent_item_only`, `indent_subtree`, `outdent_first_child_refused_message`, `move_down_with_children`, `move_up_at_top_message` (`Cannot move item up` family: the golden gives the text), `numbered_moves_renumber`, golden cases pass, `caret_follows_item`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): indent, outdent and move list items`.

### Task 3: org-core — tick a checkbox, update cookies up the tree  [high-risk]

**Files:** Create: `crates/org-core/src/cookies.rs`, `crates/org-core/tests/cookies.rs`. Modify: `crates/org-core/src/{list_ops.rs, lib.rs}`, `tests/list_golden.rs` (enable `ctrl-c-ctrl-c`, `toggle-checkbox`).

**Interfaces:** `toggle_checkbox`, `update_cookies`. A tick returns the splices for the `[ ]` bytes, every ancestor item's checkbox (`[-]` when mixed), and every cookie of the section that changes (ancestors', the owning heading's, and any stale one Org rewrites), all as one `OpResult`. Counts come from the text after the edit; splice offsets are in the original text. The heading cookie rule is in "Builder's calls".

- [ ] **Step 1: Write the failing tests:**
  - `tick_updates_all_ancestors`: three nested levels with `[n/m]` and `[n%]` at each.
  - `partial_shows_dash`, `last_child_ticks_parent`, `untick_reverts_parent`.
  - `heading_cookie_counts_checkboxes`, `heading_cookie_counts_todo_children_when_present`, `cookie_with_no_children_is_0_0`.
  - `tick_without_cookie_touches_only_box`; `tick_item_without_checkbox_is_message` (Org: "C-c C-c can do nothing useful here" is for non-items; an item without a box ticks nothing and says `Item has no checkbox`, the golden decides).
  - `level_40_heading_cookie`; `crlf_cookie_bytes`; `percent_rounding_matches_emacs`.
  - `ctrl_c_ctrl_c_on_text_is_message`; `tick_rewrites_stale_unrelated_cookie` (golden).
  - Golden cases pass.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement; the heading cookie scans its own entry only.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): tick checkboxes and update cookies up the tree`.

### Task 4: org-core — a TODO change updates the parent heading's cookie  [high-risk: changes plan 4's `set_todo`]

**Files:** Modify: `crates/org-core/src/ops/{todo.rs, todo_line.rs}`, `crates/org-core/src/cookies.rs`, `tests/list_golden.rs` (enable the `todo:` cases; assert no case is skipped). Create: `crates/org-core/tests/todo_cookie.rs`.

**Interfaces:** `set_todo` and `cycle_todo` add the parent heading's cookie splice (and the cookie of a grandparent with `recursive`, only if the goldens show Org does) to their `OpResult`. Plan 4's expectations stay byte-identical when there is no cookie. The parent's cookie sits on the parent's heading line, earlier in the text than the keyword, `CLOSED:` and log splices, so the splices never overlap. Plan 4 does not apply repeaters (`REPEATER_MESSAGE`: the keyword stays DONE and the date does not move), so a repeating child counts as done. Org resets it to TODO, so those `todo:` goldens go to `KNOWN_DIFFS` citing plan 4's repeater default.

- [ ] **Step 1: Write the failing tests:** `todo_change_updates_parent_cookie` (`[0/2]` becomes `[1/2]` and `[50%]`), `done_to_todo_reverts`, `no_cookie_no_change` (plan 4's goldens still pass untouched), `top_level_heading_has_no_parent`, `repeater_done_counts_as_done` (plan 4's DONE stays; `[0/1]` becomes `[1/1]`), golden `todo:<KW>` cases pass, a cookie in a parent outside a later narrowed range has correct offsets (the editor drops it under narrowing, Task 9).
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement and run plan 4's `todo` goldens: they must still pass without changes.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): TODO changes update parent statistics cookies`.

### Task 5a: Emacs goldens for dates, planning and priorities

**Files:** Create: `tools/org-golden-date.{sh,el}`, `crates/org-core/tests/golden/date/<case>.{before.org,cmd,after.org,after.point}`, `crates/org-core/tests/date_golden.rs`. Modify: `.gitattributes`.

**Interfaces:** `.cmd` ops: `shift:<up|down|left|right>` at `line=/col=` (calls `org-timestamp-change` via `org-shiftup` etc. with `org-support-shift-select` nil), `read-date:<input>` (prints the answer of `org-read-date nil nil <input>` with the fixed now, and the text `org-time-stamp` would insert), `insert-ts` / `insert-ts-inactive:<input>`, `schedule:<input>`, `deadline:<input>`, `unschedule`, `priority-up`, `priority-down`, `priority:<char>`. The driver feeds prompts through the `from-string` argument and stubs `org-read-date`'s interactive part.

- [ ] **Step 1:** Write about 60 cases:
  - **Shift on timestamps:** every caret position of `<2026-11-21 Sat 10:00-11:30 +1w -2d>` (year, month, day, weekday name, hour, minute, end time, repeater value and unit, warning value and unit, brackets); month roll-over; day names; inactive stamps; a range `<a>--<b>` on each side; Feb 29; level-40 headings.
  - **Dates:** `+1w`, `++2d`, `-3d`, `fri`, `+fri`, `12-1`, `2026-12-01`, `14:30`, `.`, empty, `next friday` (check what Org does), `tomorrow` (probably an error), `+1m`, `1.5.` and wrong input, plus `--` ranges.
  - **Insert:** `C-c .` and `C-c !` in text, and with the caret on an existing stamp with a repeater (Org edits it and keeps the repeater).
  - **Planning:** schedule on a bare heading, a heading with `CLOSED:`, with a property drawer, with an existing `DEADLINE:`, rescheduling an item with a repeater, unschedule leaving an empty line (gets deleted), a heading at EOF without newline, CRLF.
  - **Priority:** up/down from none, from `A`, from the lowest (wrap), with `#+PRIORITIES: A E C`, with a keyword and tags, set to a letter, set to space.
- [ ] **Step 2:** Run `tools/org-golden-date.sh`. Check CRLF with `xxd`. Commit the goldens.
- [ ] **Step 3:** Write `date_goldens_match_emacs` with `KNOWN_DIFFS` and the `ENABLED_OPS` scheme of Task 2a (enabled in 5b, 5c-1, 5c-2, 5d; 5d asserts no case is skipped).
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `test(core): Emacs 30.2 goldens for dates, planning and priorities`.

### Task 5b: org-core — timestamps: parse, format, change the field under the caret  [high-risk]

**Files:** Create: `crates/org-core/src/timestamp.rs`, `crates/org-core/tests/timestamp.rs`. Modify: `lib.rs`, `tests/date_golden.rs` (enable `shift:*`).

**Interfaces:** `Timestamp`, `timestamp_at`, `change_field` (`S-↑/↓`), `shift_day` (`S-←/→`, `org-timestamp-up-day`), `Field`, weekday and days-in-month helpers (Zeller or day-number arithmetic; no dependency).

- [ ] **Step 1: Write the failing tests:**
  - `parse_forms`: every form in "Builder's calls", and a non-timestamp `<foo>` gives None.
  - `timestamp_at_edges`: the caret on `<`, inside, on `>` and just after it (Org's `org-at-timestamp-p 'lax`: the golden decides the edge), and on a stamp inside an item or heading line.
  - `change_day_keeps_repeater_and_time`, `change_month_clamps_day` (Jan 31 + 1 month: the golden decides), `weekday_recomputed`, `range_changes_one_side`, `hour_wraps_into_next_day`, `repeater_unit_cycles_h_d_w_m_y`, `caret_stays_on_field`, `unparsable_field_refused`.
  - `shift_day_ignores_field`: `S-→` with the caret on the year moves the day.
  - `shift_not_on_timestamp_is_message`.
  - Property test `roundtrip_format_is_identity` for well-formed stamps.
  - Shift goldens pass.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): timestamps and changing the field under the caret`.

### Task 5c-1: org-core — typed dates and inserting a timestamp  [high-risk]

**Files:** Create: `crates/org-core/src/date.rs`, `crates/org-core/tests/date.rs`. Modify: `lib.rs`, `tests/date_golden.rs` (enable `read-date:*`, `insert-ts*`).

**Interfaces:** `parse_date(input, now, default)` (pure; `now` is passed in, so tests need no clock), `insert_timestamp`. `DateAnswer { date, time, end_time, repeater, warning }` and `DateError` (message text from the golden, e.g. `Invalid date: …`).

- [ ] **Step 1: Write the failing tests:**
  - `date_inputs_match_org` (table-driven from the golden).
  - `insert_ts_at_caret_inside_text`, `insert_ts_replaces_selection_text_is_not_touched` (insert only), `insert_inactive_uses_brackets`.
  - `insert_ts_on_stamp_edits_it_keeping_repeater` (Org's `org-time-stamp` on an existing stamp: golden).
  - `crlf_and_bom_untouched` (an insert adds no newline; the BOM stays at byte 0).
  - Read-date and insert goldens pass.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): date input and timestamp insert`.

### Task 5c-2: org-core — schedule, deadline, remove  [high-risk]

**Files:** Create: `crates/org-core/src/planning.rs`, `crates/org-core/tests/planning.rs`. Modify: `lib.rs`, `tests/date_golden.rs` (enable `schedule:*`, `deadline:*`, `unschedule`).

**Interfaces:** `set_planning(doc, heading, kind, ans)` (None removes), consuming 5c-1's `DateAnswer`.

- [ ] **Step 1: Write the failing tests:**
  - `schedule_bare_heading_adds_line`, `schedule_after_closed_keeps_order`, `schedule_with_drawer`, `reschedule_keeps_repeater`, `deadline_and_scheduled_order`, `remove_deletes_empty_line`, `crlf_planning`, `eof_no_newline`.
  - `not_on_heading_is_message` (the editor passes the owning heading; the preamble gives `Not on a heading`).
  - `level_40_heading_planning`.
  - Planning goldens pass.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement; reuse plan 4's planning-line scanner and its CLOSED handling.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): schedule and deadline`.

### Task 5d: org-core — priorities

**Files:** Create: `crates/org-core/src/priority.rs`, `crates/org-core/tests/priority.rs`. Modify: `crates/org-core/src/settings.rs` (`#+PRIORITIES:` into `FileSettings` and `Defaults`: highest, lowest, default; `Defaults::default()` gives `A`, `C`, `B`), `lib.rs`, `tests/date_golden.rs` (enable `priority*`; assert no date case is skipped).

- [ ] **Step 1: Write the failing tests:** `up_from_none_sets_default`, `up_at_highest_wraps_like_org`, `down_at_lowest_wraps`, `priorities_line_changes_range`, `set_letter`, `remove_with_space`, `keyword_and_tags_untouched`, `invalid_letter_message` (`NoSuchPriority { highest, lowest }`; the text `Priority must be between 'A' and 'C'` form comes from the golden), `priorities_line_parse_errors_use_defaults`, goldens pass, `no_date_case_skipped`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): heading priorities`.

### Task 6a: Emacs goldens for tables

**Files:** Create: `tools/org-golden-table.{sh,el}`, `crates/org-core/tests/golden/table/<case>.{before.org,cmd,after.org,after.point}`, `crates/org-core/tests/table_golden.rs`. Modify: `.gitattributes`.

**Interfaces:** `.cmd` ops: `align`, `tab`, `s-tab`, `ret`, `insert-row`, `delete-row`, `insert-col`, `delete-col`, `move-row-up/down`, `move-col-left/right`, `hline`, `hline-and-move`, `create:<CxR>`, `convert-region:<from>-<to>`, `width:<string>` (prints `string-width`, for 6b-1); the driver calls `org-table-align`, `org-table-next-field`, `org-table-previous-field`, `org-return`, `org-table-insert-row`, `org-table-kill-row`, `org-table-insert-column`, `org-table-delete-column`, `org-table-move-row`, `org-table-move-column`, `org-table-insert-hline`, `org-table-hline-and-move`, `org-table-create`, `org-table-convert-region`.

- [ ] **Step 1:** Write about 50 cases: numeric and text columns, the 60% rule edge, empty cells, `<10>` and `<r>` cookies, wide characters (CJK, an emoji, a combining accent), tabs in cells, a row with fewer cells, an indented table, a table at EOF with no newline, CRLF, a table under a list item, a `#+TBLFM:` line below, rules `|-+-|`, Tab at the last cell, S-Tab at the first, RET at the last row, insert and delete at first and last row and column, the only row, move edge refusals, `C-c |` with a region of tab- and comma-separated text and without; plus `width:` cases over the wide and combining ranges `width.rs` covers.
- [ ] **Step 2:** Run `tools/org-golden-table.sh`. Check CRLF with `xxd`. Commit.
- [ ] **Step 3:** Write `table_goldens_match_emacs` with `KNOWN_DIFFS` and the `ENABLED_OPS` scheme of Task 2a (enabled in 6b-1, 6b-2, 6c-1, 6c-2; 6c-2 asserts no case is skipped).
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `test(core): Emacs 30.2 goldens for tables`.

### Task 6b-1: org-core — table model and display width  [high-risk]

**Files:** Create: `crates/org-core/src/{table.rs, width.rs}`, `crates/org-core/tests/table.rs`. Modify: `lib.rs`, `tests/table_golden.rs` (enable `width:*`), `crates/org-core/src/context.rs`.

**Interfaces:** `Table`, `table_at`, `display_width(&str) -> usize` (hand-written wide/combining ranges, tested against the golden's `string-width` values).

- [ ] **Step 1: Write the failing tests:**
  - `table_range_stops_at_non_table_line`, `rule_rows_recognised`, `tblfm_kept_outside_rows`, `indented_table`, `short_row_cells`.
  - `table_in_src_block_is_text`; `context_table_row_agrees_with_table_at` (every line `table_at` covers is `TableRow` in `context_at`, and no other line is).
  - `crlf_and_bom_cell_ranges`: cell ranges are byte ranges into the original text.
  - `display_width_matches_emacs` (the `width:` goldens).
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement. Scan only the table's own lines (per-keystroke rule).
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): table model and display width`.

### Task 6b-2: org-core — realign  [high-risk]

**Files:** Modify: `crates/org-core/src/table.rs`, `crates/org-core/tests/table.rs`, `tests/table_golden.rs` (enable `align`).

**Interfaces:** `realign`.

- [ ] **Step 1: Write the failing tests:**
  - `realign_pads_to_widest`, `numbers_right_aligned_over_fraction`, `cookie_width_and_align`, `wide_chars_use_display_width`, `short_row_padded`.
  - `realign_changes_only_changed_rows`, `aligned_table_gives_no_splices`, `crlf_table_keeps_crlf`, `eof_no_newline`.
  - `caret_cell_and_offset_in_cell_kept`.
  - `realign_10000_rows_budget` (release-only in `--full`, as plan 4's perf tests are).
  - Align goldens pass.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement. A table of 10,000 rows realigns inside the budget (`docs/perf.md` line in Task 13).
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): table realign`.

### Task 6c-1: org-core — table cell motion, rows and rules  [high-risk]

**Files:** Create: `crates/org-core/src/table_ops.rs`, `crates/org-core/tests/table_ops.rs`. Modify: `lib.rs`, `tests/table_golden.rs` (enable `tab`, `s-tab`, `ret`, `insert-row`, `delete-row`, `hline`, `hline-and-move`).

**Interfaces:** `next_cell`, `next_row`, `insert_row`, `delete_row`, `insert_hline`. Each returns the realigned table's splices and the Org caret.

- [ ] **Step 1: Write the failing tests:** `tab_moves_and_realigns`, `tab_at_end_adds_row`, `s_tab_first_cell_message`, `ret_next_row_column_per_golden`, `ret_at_end_adds_row`, `insert_row_above`, `delete_only_row_deletes_table_or_message` (golden), `hline_below`, `hline_and_move_caret`, `crlf_new_rows_use_crlf`, `splices_stay_in_table` (property test over these ops), goldens pass.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): table cell motion, rows and rules`.

### Task 6c-2: org-core — table columns, moves, create and convert  [high-risk]

**Files:** Modify: `crates/org-core/src/table_ops.rs`, `crates/org-core/tests/table_ops.rs`, `tests/table_golden.rs` (enable the rest; assert no table case is skipped).

**Interfaces:** `insert_column`, `delete_column`, `move_row`, `move_column`, `create_table` (with a region: convert).

- [ ] **Step 1: Write the failing tests:** `insert_column_left`, `delete_last_column`, `move_row_edges_message`, `move_column_with_rules`, `create_default_5x2`, `convert_region_csv_and_tabs`, `create_uses_file_line_ending`, `splices_stay_in_table` (extended to these ops), goldens pass, `no_table_case_skipped`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): table columns, moves and create`.

---

## Part B — keys, commands, prompts

Order of Part B: 7, 8, 9, 10a, 10b, **12, then 11** (Task 12 creates `Editor::apply_table_size`, which Task 11's table-size prompt answers into).

### Task 7: en-ext — plan 6 keys in all three presets; menus

**Files:** Modify: `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/keys.rs`, `crates/en-editor/src/actions.rs` (an action and a stub handler for every new command id), `crates/en-app/src/commands.rs` (if the Edit menu needs it, as plan 5 Task 7), and the tests that assert the Emacs `select_up`/`select_down` rows (grep `shift-up`/`shift-down` in `crates/*/tests`; only registry assertions change).

The actions land here because en-app's `every_preset_row_loads` builds every bound command as an action, so a row without its action fails the gate. Every new command gets a stub handler that echoes `Not implemented`. The exceptions are `shift_up`/`shift_down`, whose stubs select exactly as `select_up`/`select_down` did (extending an existing selection), so Emacs `S-↑/↓` keep selecting until Task 10a. Tasks 9–12 replace the stubs.

**Interfaces:** the rows in "Builder's calls" (Keys), `editor::shift_meta_up`/`shift_meta_down`, the shifted-punctuation alias rows, the Windows `ctrl-alt-left/right` for `shift_left`/`shift_right`, and the removed Emacs `select_up`/`select_down` rows. Menu: Edit gains `Tick / Realign`, `Insert Timestamp…`, `Schedule…`, `Deadline…` after plan 5's items, separated by a rule; labels come from `key_label`.

- [ ] **Step 1: Write the failing tests:** `plan6_keys_per_preset` (every row of the table, three presets), `no_conflicts_no_shadowing_no_prefix_clash` (all presets), `windows_has_no_ctrl_x_or_ctrl_c_prefix`, `alt_enter_still_zen`, `emacs_shift_up_is_org`, `emacs_alt_shift_up_is_shift_meta`, `plan5_ctrl_c_enter_unchanged` (still `editor::insert_heading`), `shifted_punctuation_both_forms` (headless: pressing `ctrl-c` then `!` and `ctrl-c` then `shift-1` both dispatch `editor::timestamp_inactive`; the same for `|`), `edit_menu_labels_per_preset`, `every_plan6_command_has_name_and_description`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(ext): plan 6 command and key rows`.

### Task 8: en-editor — the motion type, `apply_op` and context dispatch

**Files:**
- Create: `crates/en-editor/src/{motion.rs, context.rs}`, `crates/en-editor/tests/motion.rs`
- Modify: `crates/en-editor/src/{editor.rs, actions.rs, lib.rs}`

**Interfaces:**
- `MotionEvent`, exactly as in Shared interfaces (plan 8's list). If `motion.rs` already exists because plan 8 ran first, check that it matches and do not redefine it. Also `impl EventEmitter<MotionEvent> for OrgEditor`.
- `DatePurpose`, and `EditorEvent::{AskDate, AskPriority, AskTableSize}` with their `version`.
- `Editor::line_context()`: cached per version and caret line; the fallback for plain keys.
- `Editor::apply_op(r, events, cx)`. It applies an `OpResult` as one undo step (plan 4's `apply` with `EditKind::Op`), drops splices outside a narrowed range together with their events, sets the caret, reveals folds, and then emits the events. It emits nothing when `path()` is None or when `apply` refuses.
- All plan 6 handlers use `apply_op`. (The actions and their stubs already exist from Task 7.)

- [ ] **Step 1: Write the failing tests:**
  - `motion_event_does_not_change_text`: text, caret and undo stack are the same with and without a subscriber.
  - `events_use_plan8_contract`: offsets in the new text, emitted after the splice is applied, in the same turn.
  - `no_path_emits_nothing`; `undo_redo_emit_nothing`.
  - `apply_op_is_one_undo_step`, `apply_op_reveals_fold`, `apply_op_drops_splices_outside_narrow`.
  - `old_keys_unchanged_on_text`: `Tab`, `RET`, `M-↑` on plain text and headings behave as in plan 5, and Emacs `S-↑` on text still selects.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): MotionEvent, apply_op and context dispatch for plan 6`.

### Task 9: en-editor — list items, checkboxes, `C-c C-c`, `C-c -`; the TODO path through `apply_op`  [high-risk]

**Files:** Create: `crates/en-editor/src/list_cmds.rs`, `crates/en-editor/tests/list_cmds.rs`. Modify: `crates/en-editor/src/{outline.rs (plan 5's C-RET handlers), editor.rs}`, `crates/en-app/src/todo_ui.rs` (`finish` calls `apply_op`, not `apply`), `crates/en-app/tests/` (the TODO test file plan 4 made; grep `todo_ui`).

**Interfaces:**
- Handlers for items, per the dispatch table: `C-RET`/`C-S-RET` on an item, the `promote`/`demote`, `promote_subtree`/`demote_subtree`, `move_subtree_*` and `shift_meta_*` commands on an item, `C-c C-c`, `C-c C-x C-b`, `C-c -`, and `S-←/→` on an item's first line (cycle the bullet).
- Events:
  - a tick emits `CheckboxToggled`, then at most one `ListFinished`;
  - plan 4's TODO change, now applied by `apply_op` from `todo_ui::finish`, emits `TodoChanged { from, to }`, then at most one `ListFinished`.

- [ ] **Step 1: Write the failing tests:**
  - Items: `ctrl_ret_on_item_inserts_item`, `ctrl_ret_on_heading_still_inserts_heading`, `ctrl_shift_ret_adds_checkbox`, `ctrl_ret_on_item_with_caret_on_timestamp_inserts_item`, `meta_arrows_on_item_vs_heading` (by command id, Emacs and Windows keys).
  - Ticks: `tick_is_one_undo_step`, `narrowed_tick_updates_inside_only`, `tick_emits_checkbox_then_list_finished`, `fold_revealed_when_tick_inside_fold`, `typing_after_tick_undoes_separately`.
  - `C-c C-c` and `C-c -`: `ctrl_c_ctrl_c_on_text_echoes_nothing_useful`, `ctrl_c_minus_on_text_makes_item`, `ctrl_c_minus_on_table_is_hline` (needs Task 12; the case is added there).
  - TODO path: `narrowed_todo_change_keeps_outer_cookie` (narrowed to a child, the parent's cookie outside is unchanged, as in Emacs), `todo_change_emits_todo_changed`, `todo_change_with_cookie_is_one_undo_step`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement. If the user answered yes to question 1, add `list_enter_continues` (setting, default off) in `en-app/settings.rs` and the RET branch, with `ret_on_empty_item_ends_list`.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): list item, checkbox and bullet commands`.

### Task 10a: en-editor — Shift-arrows on timestamps, priorities and items  [high-risk]

**Files:** Create: `crates/en-editor/src/date_cmds.rs`, `crates/en-editor/tests/date_cmds.rs`. Modify: `crates/en-editor/src/{editor.rs, actions.rs}`.

**Interfaces:** `shift_up`/`shift_down`/`shift_left`/`shift_right` go in Org's `org-shiftup` order:
1. A selection selects, as before.
2. `timestamp_at` the caret: `S-↑/↓` call `change_field`, `S-←/→` call `shift_day`.
3. `Heading`: `S-↑/↓` change the priority (`priority_step`); `S-←/→` keep plan 4's TODO states.
4. `ListItem` on the item's first line: `S-←/→` cycle the bullet.
5. Anything else selects as before.

No motion event: plan 8 animates none of these.

- [ ] **Step 1: Write the failing tests:** `shift_up_on_timestamp_changes_field`, `shift_right_on_timestamp_changes_day`, `shift_keeps_caret_on_field`, `shift_up_on_timestamp_in_heading_changes_stamp_not_priority`, `shift_up_on_heading_changes_priority`, `shift_left_on_heading_still_cycles_todo`, `shift_right_on_item_cycles_bullet`, `shift_right_on_item_continuation_selects`, `shift_up_on_text_selects`, `shift_with_selection_selects`, `shift_in_other_heading_inside_narrow`, `each_shift_is_one_undo_step`, `windows_ctrl_alt_arrows_dispatch`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): Shift-arrows on timestamps, priorities and items`.

### Task 10b: en-editor — insert timestamp, schedule, deadline, priority  [high-risk]

**Files:** Modify: `crates/en-editor/src/{date_cmds.rs, editor.rs, actions.rs}`, `crates/en-editor/tests/date_cmds.rs`.

**Interfaces:**
- `C-c .`, `C-c !`, `C-c C-s`, `C-c C-d` emit `EditorEvent::AskDate { purpose, version, at }`. `C-c ,` emits `AskPriority { heading, version }`. `C-c .` on a stamp passes it as the default, and the answer edits that stamp.
- The app answers by calling `Editor::apply_date(answer, purpose, version)` or `apply_priority(letter, version)`.
- An answer whose `version` is not the editor's current version changes nothing and echoes `Buffer changed while the prompt was open`.
- `org-remove-schedule` and `org-remove-deadline` apply at once.
- `NoSuchPriority { highest, lowest }` is formatted as Org's text.

- [ ] **Step 1: Write the failing tests:** `insert_timestamp_at_caret`, `insert_timestamp_on_stamp_edits_it`, `schedule_writes_planning_line`, `schedule_from_body_line_uses_owning_heading`, `remove_schedule_deletes_empty_line`, `apply_date_is_one_undo_step`, `date_answer_for_stale_version_refused`, `priority_letter_and_space`, `invalid_priority_message_names_range`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): timestamp, planning and priority commands`.

### Task 11: en-app — the date, priority and table-size prompts (runs after Task 12)

**Files:** Create: `crates/en-app/src/date_prompt.rs`, `crates/en-app/tests/date_prompt.rs`. Modify: `crates/en-app/src/{workspace.rs, settings.rs}`.

**Interfaces:**
- On `AskDate`, the workspace opens plan 3's minibuffer:
  - prompt `Date+time: `, with a live preview from `org_core::parse_date` using the system clock (`now` is injected, and tests pass a fixed `Stamp`);
  - history `org-date`;
  - Enter applies, an empty answer means today (`.`), and `C-g` cancels;
  - errors stay in the minibuffer (`Invalid date`).
- `AskPriority`: prompt `Priority A-C, SPC to remove: `.
- `AskTableSize`: prompt `Table size CxR: `, default `5x2`.
- The answer goes back through `Editor::apply_date` / `apply_priority` (Task 10b) / `apply_table_size` (Task 12), with the version from the ask. The prompt never writes the open file.

- [ ] **Step 1: Write the failing tests:** `preview_updates_per_keystroke`, `enter_applies_to_the_asking_editor` (even if another tab became active), `escape_cancels_and_changes_nothing`, `invalid_stays_open`, `history_recalled`, `empty_means_today`, `priority_letter_and_space`, `table_size_default_5x2`, `prompt_never_calls_door_write`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): date, priority and table size prompts`.

### Task 12: en-editor — table commands  [high-risk] (runs before Task 11)

**Files:** Create: `crates/en-editor/src/table_cmds.rs`, `crates/en-editor/tests/table_cmds.rs`. Modify: `crates/en-editor/src/{editor.rs, actions.rs}`, `crates/en-editor/tests/list_cmds.rs` (the `ctrl_c_minus_on_table_is_hline` case).

**Interfaces:** `Tab`/`S-Tab`, `RET`, `C-c C-c`, `C-c -`, `C-c M-RET` (`editor::table_hline_move`; plan 5's `C-c RET` still inserts a heading in a table), and the commands of the dispatch table in Builder's calls (`M-↑/↓/←/→`, `M-S-↑/↓/←/→` by command id), `C-c |` branch on `TableRow`. Events: one `TableRealigned` per op that changed a row. `AskTableSize` for `C-c |` without a region, answered through `Editor::apply_table_size(cols, rows, version)`, created here (Task 11 builds the prompt).

- [ ] **Step 1: Write the failing tests:** `tab_in_cell_moves_and_realigns`, `tab_on_text_still_cycles`, `tab_on_heading_still_cycles`, `ret_in_table_next_row`, `ret_on_text_still_newline`, `meta_down_in_table_moves_row_not_heading`, `meta_shift_right_inserts_column`, `ctrl_c_minus_in_table_is_hline`, `ctrl_c_pipe_with_region_converts`, `each_op_is_one_undo_step`, `typing_in_cell_does_not_realign`, `realign_event_has_changed_line_starts_only`, `aligned_table_emits_no_event`, `ctrl_c_ret_in_table_still_inserts_heading`, `ctrl_c_meta_ret_hline_and_move`, `shift_meta_down_in_table_inserts_row`, `shift_meta_up_on_text_says_not_in_table`, `apply_table_size_creates_table`, `apply_table_size_stale_version_refused`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): table commands`.

### Task 13: full gate, Windows check and the branch review

**Files:**
- Modify: `docs/perf.md`: a "Org editing" line with the time of `C-c C-c` on a checkbox in a 50-item list inside `journal.org` and of a Tab realign on a 2,000-row table (Windows, both scratch roots); `CLAUDE.md`: plan 6's keys in one line.

- [ ] **Step 1:** Run `tools/gate.sh --full`. Expected: `gate: passed`.
- [ ] **Step 2:** Make scratch roots outside `~/org` and the Windows org folder: `~/emacsnext-scratch/check/` and `C:\Users\<user>\emacsnext-scratch\check\`. They hold: a file with nested lists (bullets, numbers, descriptions, checkboxes, `[n/m]` and `[n%]` cookies at each level, heading cookies over TODO children and over checkboxes); a file with timestamps (plain, time, range, repeater, warning, inactive) and headings with `SCHEDULED:`, `DEADLINE:`, `CLOSED:` and priorities; a file with tables (numbers, text, wide characters, rules, a `#+TBLFM:`); one CRLF and one BOM file; a 2,000-row table; `en-cli gen-fixtures`'s `journal.org`. Copies of the user's corpus are fine to read; none is committed.
- [ ] **Step 3:** Run `tools/run-windows.sh --build`, take the two timings and record them in `docs/perf.md`. Commit `docs: org editing timings on Windows`.
- [ ] **Step 4:** Ask for the Opus branch review (Review Focus above). It gets one fix round, then the same reviewer checks the fix.
- [ ] **Step 5:** Ask for the visual check with `tools/board.sh wait <#this issue> "Visual check on Windows: run tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check' (and again with --root 'C:\Users\<user>\emacsnext-scratch\check') and try …"`, with this checklist:
  - **Lists (Emacs preset):** `C-RET` on a bullet, a numbered item (the rest renumber), a checkbox item, a nested item; `C-S-RET`; `M-←/→/↑/↓` and `M-S-←/→` on items; `C-c -` cycles the bullets; `C-c C-c` ticks, and the item, parent and heading cookies update; `C-/` undoes the tick and its cookies together; the same inside a narrowed subtree.
  - **Dates:** `C-c .` and `C-c !` with `+1w`, `fri`, `12-1`, `14:30`, empty; `C-c C-s` and `C-c C-d` on a plain heading, one with `CLOSED:`, and one already scheduled with a repeater; `M-x org-remove-schedule`; `S-↑/↓/←/→` with the caret on each part of a stamp, repeaters and times stay; `S-↑/↓` on a heading changes `[#A]`; `C-c ,`; change a TODO child and see the parent's `[n/m]` change.
  - **Tables:** Tab through cells, at the last cell a row appears; S-Tab; RET; `M-S-↓/↑/→/←`; `M-↑/↓/←/→` on a row and column; `C-c -`, `C-c M-RET` (and `C-c RET` in a table still inserts a heading); `C-c |` with and without a region; wide characters stay aligned; typing in a cell does not realign until Tab.
  - **Old keys:** Tab on text and headings still folds, RET on text still breaks, `M-↑` on a heading still moves it, `S-↑` on text still selects, `alt-enter` is still zen.
  - **Windows preset:** `Ctrl+Alt+C`, `Ctrl+Alt+.`, `Ctrl+Alt+S`, `Ctrl+Alt+D`, `Ctrl+Alt+P`, `Ctrl+Alt+arrows`, `Ctrl+Alt+T`; the Edit menu shows the keys. Say if a `Ctrl+Alt` key types a character on the user's keyboard layout (AltGr), or if `Ctrl+Alt+arrows` rotate the screen (some graphics drivers bind them).
  - **Files stay Org-clean:** open each edited file in Emacs and check it looks as the app made it (`git diff --no-index` against pristine copies shows only the intended lines), CRLF and BOM files keep both.

  The user's notes become follow-up issues. The plan is done when the user resumes the issue.

## Notes for later plans

- Agenda and capture: plan 7. Motion layer and reduce-motion: plan 8, which subscribes to `OrgEditor`'s `MotionEvent`s (the type in `en-editor/src/motion.rs`; plan 8's `motion/events.rs` re-exports it). Rich views (property cards, kanban): plan 9.
- Plan 5's `M-S-RET` (`insert_todo_heading`) leaves a parent's TODO cookie stale; Org updates it (`org-insert-todo-heading` calls `org-todo`). A follow-up: one `update_cookies` call after plan 5's insert.
- `C-c -` on a heading: Org converts it to an item (`org-toggle-item`); plan 6 refuses with `Not on a list item`.
- Windows and macOS have no key for table row insert/delete (`shift_meta_up/down`), column move and single-item indent (`promote`/`demote`): M-x only there until the user asks for keys.
- Not in plan 6: table formulas (`#+TBLFM:`, `C-c C-c` recalculation), sort and transpose, field editing, `S-RET` copy-down, the calendar popup, clicking a checkbox with the mouse (a natural fit for plan 8's checkbox animation), item folding with Tab, `C-c C-x` property and effort commands, clock lines, `org-toggle-heading`, changing a checkbox with `S-←/→` on a box, and `COOKIE_DATA` beyond the cases the goldens support.
