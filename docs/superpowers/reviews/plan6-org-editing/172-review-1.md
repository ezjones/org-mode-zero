# Task 9 review: list items, checkboxes, `C-c C-c`, `C-c -`, and the TODO path through `apply_op`

Range: `1b400c4..40593b2` (`c28930d` tests, `40593b2` code). The code adds `crates/en-editor/src/list_cmds.rs`
(item, tick and bullet handlers, `tick_events`, `todo_events`), the list-item branches in `outline.rs`
(`relevel`, `move_subtree`, `insert_heading`), the real handlers in `editor.rs` for `CtrlCCtrlC`,
`ToggleCheckbox`, `CtrlCMinus` and `ShiftMetaUp/Down`, and `todo_ui::finish` now applies through `apply_op` with
`todo_events`.

**Verdict: CHANGES REQUIRED** (finding 1 only; findings 2-10 are minors)

Bar: blocking means it breaks behaviour or tests, loses or damages user text, or breaks the plan's safety boundary
(one door for writes, narrowing, one undo step per command). Everything else is a minor.

## Checks run

- I read the whole diff and the code it calls: `apply_op` and `line_context` (`context.rs`),
  `splice_inside_narrowing`, `apply` and `clamp` (`editor.rs`), `toggle_checkbox`/`toggle_checkbox_item`
  (`cookies.rs`), `list_item_at`/`item_subtree_range`/`item_layout` (`list.rs`), `map_offset`, and plan 4's
  `set_todo` caret.
- Writes: no new writer; every handler ends in `apply_op` then `apply(.., EditKind::Op)`, so one undo step, cookies
  included. Read-only is checked by `outline_writable` before each writing handler (`shift_meta` writes nothing).
- Narrowing: splices outside the narrowed range are dropped by `apply_op` (Task 8). The tick and the TODO change
  never refuse because of it.
- Tests: `cargo test -p en-editor --test list_cmds` passes (16/16), `--test motion` passes (10/10), and
  `cargo test -p en-app --test todo` passes (14/14). The task's gate run `.superpowers/gate/20261122-033409` has no
  failing test.
- Scratch cases: I put a test file in `crates/en-editor/tests`, ran it, and deleted it, so nothing of it is committed.
  - A tick at EOF without a final newline: correct text, and `CheckboxToggled` then `ListFinished`.
  - A tick in a CRLF file: CRLF kept, same events.
  - A nested tick after a BOM: `ListFinished` at 3, the parent item after the BOM.
  - Two lists in one entry: see finding 3.
  - Emacs `ctrl-c enter` on an item gives `"* H\n- a\n- \n- b\n"`, an item.
- Emacs 30.2 (`/usr/bin/emacs --batch -Q`, `LC_ALL=C TZ=UTC`, `org-insert-heading-respect-content t`, as the user's
  config sets it), on `* H\n- a\n- b\n` with the caret in an item:
  - `org-ctrl-c-ret` gives `* H\n- a\n- b\n* \n`, a heading after the subtree.
  - `org-insert-heading-respect-content` (`C-RET`) gives the same.

## Findings

1. **BLOCKING: `C-c RET` on a list item now inserts an item, not a heading.**
   - The Emacs preset binds both `ctrl-enter` and `ctrl-c enter` to `editor::insert_heading`
     (`crates/en-ext/src/lib.rs:368`). Dispatch is by command id, so the new `ListItem` branch in
     `OrgEditor::insert_heading` (`outline.rs`) catches both keys. M-x `org-insert-heading-respect-content` shares
     the id too. As a result, nothing in any preset inserts a heading from an item line any more.
   - This breaks a behaviour the plan states outright:
     - Question 1's default: "The Emacs preset also keeps `C-c RET`, which inserts a heading even on an item."
     - Review Focus 5: context dispatch must not steal old keys.
     - It is also Org's behaviour with the user's config (the Emacs run above).
   - No test covers `C-c RET` on an item.
   - The plan contradicts itself here. Builder's calls (Keys, line 107) keeps plan 5's `ctrl-c enter` row on
     `editor::insert_heading`, and with dispatch by command id that row cannot also keep question 1's default.
   - Minimal fix:
     - Give the Emacs `ctrl-c enter` row its own command id in `en-ext` (for example `editor::ctrl_c_ret`, M-x
       `org-ctrl-c-ret`, in every preset's table, `—` outside Emacs), running plan 5's heading insert with no item
       branch.
     - Add `ctrl_c_ret_on_item_inserts_heading`.
     - Re-run `no_conflicts`, `no_shadowing` and `no_prefix_clash`.
   - This restores the default the user approved, so the coordinator can record it as a tightening amendment. If
     moving the row off `editor::insert_heading` counts as changing line 107, it goes to the architect or the user
     instead.
2. **Minor: `S-←/→` bullet cycling is deferred to Task 10a.**
   - Task 9's Interfaces line lists it, but its Step 1 test list does not. Task 10a owns the handler order and
     `shift_right_on_item_cycles_bullet`.
   - Today `S-←/→` on an item still selects, as in plan 4, so nothing regressed.
   - Accepted. Ledger it, and make sure the Task 10a brief carries it.
3. **Minor: `ListFinished` can name the heading while another list in its entry is still open.**
   - For a top-level list, `tick_events` names the owning heading as soon as *this* list's boxes are all ticked.
   - A heading's cookie counts every box of its entry. Scratch case `* H\n- [ ] a\n\npara\n- [ ] b\n`, ticking `a`,
     emits `ListFinished { offset: 0 }` with `b` still open.
   - Events never change text, but this does not match Review Focus 7's "match plan 8's contract". Fix: check every
     list of the entry, or name the list's first item when the entry has more than one list.
4. **Minor: a heading with TODO children falls back to the list's first item.**
   - The plan says to name the heading's line whenever there is a heading. The code names the list's first item when
     the owning heading has TODO children, because its cookie counts headings, not boxes.
   - That is defensible, but it is a deviation. Say so in the task report.
5. **Minor: event offsets and the caret are not re-mapped after narrowing drops a splice.**
   - `todo_events`, `tick_events`, and `set_todo`'s caret map offsets through *all* splices, the dropped ones
     included. When a dropped splice before the narrowed range changes length (a parent cookie `[9/10]` becoming
     `[10/10]`), the caret and `TodoChanged.offset` are one byte late.
   - `clamp` keeps the caret on a char boundary and off `\r\n`, so no text is at risk.
   - `narrowed_todo_change_keeps_outer_cookie` uses `[0/1]` to `[1/1]` (same length), so it does not catch this.
   - The root is in Task 8's `apply_op`: it should shift the caret and the events by the dropped splices' deltas.
6. **Minor: events are filtered only when a splice was dropped.**
   - `apply_op` filters events by the narrowed range only when it dropped a splice. Narrow to a child whose parent
     has no cookie, then finish its TODO: `ListFinished` is still emitted for the parent's line, outside the
     narrowed range.
   - The fix belongs with finding 5: always filter events by the narrowed range.
7. **Minor: no no-subscriber comparison test for Task 9's events.**
   - The Global Constraints ask for "a test per emitting task" showing that text, caret and undo stack are the same
     with no subscriber. Task 9's rig always subscribes.
   - Task 8's `motion_event_does_not_change_text` covers `apply_op` generically. A tick and a TODO-change variant is
     cheap to add.
8. **Minor: `fold_revealed_when_tick_inside_fold` does not test a reveal.**
   - It asserts that the caret is lifted out of the fold and the tick does nothing. That is right, but the reveal path
     is not exercised here.
   - Task 8's `apply_op_reveals_fold` covers it. Rename the test, for example `tick_with_caret_lifted_from_fold_does_nothing`.
9. **Minor: `M-←/→` and `M-↑/↓` on an item's continuation line act on the item.**
   - `ListItem` includes continuation lines (Builder's calls), so the handlers indent or move the item from there.
   - Org's `org-metaleft` and `org-metaup` check `org-at-item-p`, which is true only on the bullet line, so Org does
     word motion or a drag on a continuation line.
   - This follows the plan, but it differs from Org. Ledger it.
10. **Minor: `C-c -` on a heading refuses.**
    - Org's `org-ctrl-c-minus` runs `org-toggle-item` there, which turns headings into items.
    - Refusing is the conservative choice and is what org-core's `cycle_bullet` does. Note it for a later plan.

## Not findings

- **(c) ListFinished computation.**
  - The walk up the parents keeps the outermost group that went from not-done to done.
  - The after-state is re-parsed from the list's own range only, so the work stays bounded to the list.
  - Order is `CheckboxToggled` then `ListFinished`, with offsets in the new text, as Task 9's tests and the scratch
    cases show.
- **(d) Narrowed tick and TODO change.**
  - Outside splices are dropped and inside ones kept (`narrowed_tick_updates_inside_only`,
    `narrowed_todo_change_keeps_outer_cookie`).
  - A tick and a TODO change with a cookie are each one undo step (`tick_is_one_undo_step`,
    `todo_change_with_cookie_is_one_undo_step`, `typing_after_tick_undoes_separately`).
- **Dispatch by command id.** Windows `alt-shift-up` (`move_subtree_up`) and `alt-shift-left` (`promote_subtree`) act
  on items (`meta_arrows_on_item_vs_heading`). Text and heading lines keep plan 5's behaviour.
- **Outline goldens.** The plan 5 outline goldens call `org_core::insert_heading` directly. That function is
  unchanged, so no `KNOWN_DIFFS` entry is needed for question 1.

## Fix check (finding 1)

Range: `38fe074..8859fdc` (`5512c4a` test, `8859fdc` fix). **Verdict: APPROVED.**

- Finding 1 is resolved.
  - The Emacs `ctrl-c enter` row and M-x `org-insert-heading-respect-content` now run the new
    `editor::insert_heading_always`, which skips the item branch and so always inserts a heading.
  - `ctrl-enter` stays on the item-aware `editor::insert_heading`, now M-x `org-insert-item-or-heading`.
  - New tests: `ctrl_c_ret_on_item_inserts_heading`, `ctrl_c_ret_in_table_inserts_heading` and
    `mx_insert_heading_respect_content_is_the_heading_command`. `plan5_ctrl_c_enter_unchanged` and
    `outline_keys_per_preset` were updated.
- Nothing else broke: `cargo test -p en-ext -p en-editor` passes, `list_cmds` included (19/19). No other code names
  the old M-x mapping.
- Minors for the ledger:
  - The Edit menu's "New Heading" (`editor::insert_heading`) inserts an item when the caret is on an item.
  - M-x `org-insert-todo-heading-respect-content` still makes a `[ ]` item on an item. Org's command of that name
    makes a heading.
