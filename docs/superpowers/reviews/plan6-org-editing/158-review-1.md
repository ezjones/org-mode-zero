# Task 3 review 1 (issue #158): tick a checkbox, update cookies up the tree

Scope: `git diff 46f7043..HEAD` (8f1c382 tests, 02f29c6 code): `crates/org-core/src/cookies.rs` (new),
`src/list.rs` (`item_layout`, `find_cookie` made crate-visible), `src/list_ops.rs` (`map_caret` crate-visible),
`src/ops/splice.rs` (three `OpError`s), `tests/cookies.rs`, `tests/list_golden.rs`. Plan "Task 3", Builder's
calls ("Checkboxes and cookies"), Global Constraints, Review Focus 2.

Bar: blocking = breaks behaviour or tests, loses or damages user text, panics, or breaks the safety boundary
(splices outside the entry's lines, overlapping splices). Everything else is a minor.

## How it was checked

- Read the whole diff against Org 9.7's `org-ctrl-c-ctrl-c` (item and plain-list branches),
  `org-list-struct-fix-box` and `org-update-checkbox-count` (`/usr/share/emacs/30.2/lisp/org/`).
- Every test the plan names for Task 3 is there; the 20 `ctrl-c-ctrl-c` / `toggle-checkbox(-add)` goldens
  run and match, `KNOWN_DIFFS` gains nothing.
- Panic and overlap hunt, from a scratch test file (deleted, never committed): 27 hand-picked inputs and
  3,000 random documents, every op (`toggle_checkbox`, `toggle_checkbox_item` with and without `add`,
  `update_cookies`, `update_heading_cookie`) at every char boundary. Shapes: CRLF, a lone `\r`, BOM (also
  mid-text), EOF with and without a newline, `-\t[X]`, `1. [@3] [ ]`, `[@é]`, `[@` unclosed, a box at line
  end, a cookie right after the bullet or box (`- [1/2]`, `- [ ]\t\t[1/2]`, the zero-width box insert at a
  cookie's start), multibyte text around cookies, level-40 headings, unclosed blocks, tables, drawers.
  No panic, `apply_splices` never hit an overlap, every caret was on a char boundary. The box splice and a
  cookie on the same line cannot overlap: a box character is never a digit, `/` or `%`, and a box is
  followed by a blank or the line end.
- CRLF offsets: `line_bounds` drops the `\r`, so box, cookie and add-box splices all land before it.
- Ran Emacs 30.2 (`emacs --batch -Q`, the repo's `tools/org-golden-list.el`, scratch HOME) on 12 probe
  inputs in `/tmp/review158` (outside the repo). Results below.

## Findings

1. **BLOCKING: a tick rewrites a cookie inside a table row; Org leaves it alone.** `cookies.rs`,
   `cookie_splices`: the line loop skips `l.blank || l.opaque || l.comment` but not `l.table`, so a cookie in
   a table cell is rewritten with the entry's (or, inside an item, that item's) count. That changes bytes
   Org never touches (plan: "a checkbox toggle changes only the `[ ]` bytes and the cookies it must") and
   misaligns the table. Emacs 30.2, `C-c C-c` on line 4:

   ```
   * H                 Emacs:  * H              ours:  * H
   | [0/5] |                   | [0/5] |               | [1/2] |
   - [ ] a                     - [ ] a                 - [ ] a
   - [ ] b                     - [X] b                 - [X] b
   ```

   Fix: add `|| l.table` to that skip (covers table rows in the entry body and inside an item's range).
   `update_heading_cookie` only scans the heading line and is not affected. Add a test (and a golden if
   wanted) for this case.

2. Minor: **a cookie on a parent's continuation line after a nested child counts the child.** Emacs 30.2,
   `C-c C-c` on `b`:

   ```
   - a [/]             Emacs:  - a [1/1]        ours:  - a [1/1]
     - [ ] b                     - [X] b                 - [X] b
     text [/]                    text [1/1]              text [0/0]
   - [ ] c                     - [ ] c                 - [ ] c
   ```

   Root cause predates this diff (`list.rs`, `scan_entry`): an item's range ends only at the next item of any
   depth or the list's end, so the `  text` line (not deeper than `b`'s bullet, so in Org it belongs to `a`)
   falls in `b`'s range and `item_of_line` gives it to `b`. Rare (cookies sit on first lines). For the Task 13
   branch review: the same attribution may make `move_item`/`indent_item` on `b` carry `a`'s text.

3. Minor (plan-sanctioned): **a tick does not run Org's list repair.** Org's item branch runs
   `org-list-struct-fix-ind`/`-fix-bul` before `-fix-box`, so a tick also renumbers, normalises the bullet's
   trailing blank and re-indents a child. Ours changes only boxes and cookies, as the Global Constraints
   say. Emacs 30.2:
   - `1. [ ] a\n5. [ ] b\n`, tick `b`: Emacs `2. [X] b`, ours `5. [X] b`.
   - `-\t[ ] a\n-\t[ ] b\n`, tick `b`: Emacs `- [ ] a\n- [X] b`, ours keeps the tabs.
   - `- [ ] a\n - [ ] b\n`, tick `b`: Emacs re-indents `b` to two spaces, ours keeps one.
   - `1. [ ] a\n3. [X] p\n   - [X] c\n`, tick `p`: Emacs renumbers to `2.` and says nothing (the struct
     changed); ours refuses with `Cannot toggle this checkbox: all subitems checked`.
   If goldens are ever made of these, they belong in `KNOWN_DIFFS` citing that constraint.

4. Minor (product call, follows CLAUDE.md's "drawers and closed blocks are `Text`"): Org parses lists and
   cookies inside drawers and quote/center/special blocks. Emacs 30.2:
   - `* H [/]\n:LOGBOOK:\n- [X] x\n:END:\n- [ ] a\n`, tick `a`: Emacs `* H [2/2]`, ours `* H [1/1]`.
   - `* H [/]\n#+begin_quote\n- [ ] q\n#+end_quote\n- [ ] a\n- [ ] b\n`, tick `b`: Emacs `[1/3]`, ours `[1/2]`.
   - A `x [/]` line inside `:DRW:`: Emacs rewrites it to `[0/0]`, ours leaves it.
   Ours errs on the side of touching less. Worth a line to the user if parity here matters.

5. Minor: `toggle_checkbox_item(.., add: true)` on a box at the line end (`- [X]\n`) leaves `- ` with a
   trailing blank; Emacs 30.2 gives `- [ ]` (its presence toggle on that shape keeps a box). Edge case, no
   key binds the `add` form yet.

6. Minor: `ORDERED` (Org refuses an out-of-order tick) and `COOKIE_DATA` (`todo`, `recursive`) are not
   honoured. The plan allows leaving `COOKIE_DATA` as a note; neither is mentioned in the code or the task
   report. Say so in the report or a `cookies.rs` doc line.

7. Minor (readability): `tick_updates_all_ancestors`'s second assertion builds its expected text with two
   chained `.replace()` calls; write the expected string out.

## Verdict

CHANGES REQUIRED (finding 1 only; 2-7 are minors for the ledger).

## Fix check

Fix check (2a04871, 9a35015): finding 1 resolved. `cookie_splices` now skips `l.table`, which covers table rows
in the entry body and inside an item's range (indented rows included, as `table` is tested after the
indent). The new test `tick_leaves_table_cookies_alone` matches the Emacs 30.2 repro. `cookies` (20) and
`list_golden` pass. No new blocking problem. Verdict: APPROVED (minors 2-7 stand for the ledger).
