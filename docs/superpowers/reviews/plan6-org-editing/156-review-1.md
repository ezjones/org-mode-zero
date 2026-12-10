# Task 2b review 1 (issue #156): insert item, cycle bullet, renumber

Scope: `git diff 779abe5..HEAD` (5d926ec tests, 804947d code): `crates/org-core/src/list_ops.rs`,
`tests/list_ops.rs`, `tests/list_golden.rs`, `lib.rs`. Plan "Task 2b", Global Constraints, Review Focus 1.

Bar: blocking = breaks behaviour or tests, loses or damages user text, or breaks the safety boundary.

## How it was checked

- `cargo test -p org-core --test list_ops --test list_golden`: 17 + 1 pass. The golden arms for `insert-item`,
  `insert-item-checkbox` and `cycle-bullet` run and match, and `KNOWN_DIFFS` is unchanged.
- I fuzzed both ops from a scratch crate outside the repo: 580k calls, one at every char boundary of random
  documents. The documents mixed CRLF, BOM, tabs, multibyte text, closed and unclosed blocks, drawers,
  tables, headings, blank runs and EOF without a newline. Results:
  - no panic, and no caret off a char boundary or before the BOM;
  - no splice splits `\r\n`, and no inserted newline differs from the file's;
  - every removed byte was a space or a bullet token;
  - every splice stayed inside the list's line range.
  - So the byte-level safety holds.
- A second fuzz re-scanned each output and compared every item's parent before and after the op.
- I ran Emacs 30.2 (`emacs --batch -Q`, temp buffers only) on about 25 probe inputs to compare.

## Findings

1. **BLOCKING: a shrinking bullet can move a child item out of its parent.** `fix_splices` shifts every line
   under an item left by the bullet's lost width (`shift_line`, `by < 0`). It removes up to that many spaces
   with no floor, so a child item indented less than the shift lands at or left of its parent's new indent
   and becomes a sibling. Cases (Emacs output from `org-ctrl-c-minus` / `org-insert-item`):
   - `cycle_bullet("10. a‸\n - x\n")`: ours `1) a\n- x\n`, where `x` is now top level. Emacs: `1) a\n   - x\n`.
   - `cycle_bullet("9) a‸\n10) b\n  - x\n")` (2-space children, `10)` to `-`): ours `- a\n- b\n- x\n`. Emacs:
     `- a\n- b\n  - x\n`.
   - `insert_item("9. a‸\n10. b\n - x\n")` renumbers `10.` to `3.`: ours `... 3. b\n- x\n`. Emacs:
     `... 3. b\n   - x\n`.

   The re-scan fuzz (random 0-5 space indents) changed parents in 1486 of 7826 cycles and 1057 of 7826
   inserts. Real lists hit it with two-space children under `10.`+ items, when cycling to `-`/`+` or when
   renumbering a list that started above 1.

   No bytes other than spaces are lost and undo restores it. But the op silently changes the list's tree,
   which Org never does, and later ops (indent, move, checkbox cookies in Task 3) act on the wrong parent.

   Fix: in `fix_splices`, never move a child *item* line to or below its parent's new indent. Org's rule
   (`org-list-struct-fix-ind`) puts a child item at the parent's new indent plus the parent's bullet length.
   A clamp to at least the parent's new indent + 1 is the minimum. Add the three cases above as tests
   (Emacs's bytes), or put them in `KNOWN_DIFFS` with a comment if only the clamp is done. Continuation
   text lines may keep the current shift: Emacs also moves `10. a\n more` to `1) a\nmore`.

2. Minor: Org always re-indents child items to the parent's content column, and ours keeps their odd indent.
   `insert_item("- a\n    - b‸\n")`: Emacs `- a\n  - b\n  - \n`, ours `- a\n    - b\n    - \n`. Tab-indented
   children (`9. a\n\t- x`, cycle) become `   - x` in Emacs and stay as they are here. This is the
   implementer's first doubt, confirmed. No text is lost. It is a `KNOWN_DIFFS`/golden candidate, and it goes
   away if finding 1 is fixed with Org's full rule.

3. Minor: the description-item insert-before boundary stops one blank short. Org's boundary is the end of
   the tag text plus the blanks after it, so a caret just before `::` inserts before. With the caret at the
   `:` of `- tag :: text`, Emacs inserts before and ours inserts after. This is the implementer's second
   doubt, confirmed. Fix: skip blanks after `t.end` in `before_boundary`, and add a golden case.

4. Minor: a numbered item with ` :: ` is treated as a description item. Org only takes a tag on `-`, `+`
   and `*` bullets. `insert_item("1. foo :: bar‸\n2. baz\n")`: ours inserts `2.  :: `, Emacs inserts `2. `.
   The cause is the `tag` parse in `list.rs` from Task 1, which takes any bullet. `before_boundary` uses
   the tag too, and Org ignores it there for ordered bullets. No golden covers this.

5. Minor: `cycle_bullet` on a blank line inserts `- `. Emacs (`org-ctrl-c-minus`) gives `Not at an item`.
   It should refuse with `NotInList`.

6. Minor, for the user: on plain text lines `cycle_bullet` matches Emacs. This answers the implementer's
   third doubt. Emacs prepends `- ` to any text line under `C-c -`, including a line inside a closed src
   block, `:PROPERTIES:`, `SCHEDULED:`, `#+TITLE:` and `# comment`. Ours does the same, and turning
   `:PROPERTIES:` into `- :PROPERTIES:` breaks the drawer. The behaviour is faithful and undoable, so this
   is not a diff. It could be a product question: should the editor refuse on drawer, planning and
   keyword lines?

7. Minor: Org rewrites the spacing after the bullet and ours keeps it. On any list write, Org rewrites
   `-   a` and `-\ta` to `- a`, and a new item gets one space. Ours keeps the existing spacing and copies it
   to the new item. This is cosmetic and keeps the user's bytes. It is a `KNOWN_DIFFS`/golden candidate.

8. Minor: `insert_item` on a line inside a closed block inside an item adds an item after the item, while
   Emacs does nothing. `context_at` gives `Text` there, so the editor's dispatch never calls it. The
   doc comment's "Off an item it does nothing" is still not quite true for that line.

9. Minor: the description insert leaves an empty term. Real `org-insert-item` prompts `Term:`. The golden
   was made in batch with an empty answer, so ours leaves `-  :: ` with the caret before ` :: `. This
   matches the golden. A term prompt is an editor-side product call for a later task.

10. Minor (tests): `splices_stay_in_item_range` uses only LF, ASCII and spaces. Adding CRLF, BOM,
    multibyte words, tabs and a closed block to its generator would let it cover Review Focus 1 itself.
    The scratch fuzz above found nothing on those inputs. Also, the plan's test name
    `insert_in_description_list_adds_tag_prompt_text` is spelled `..._keeps_the_tag_slot`. `list.rs` was
    listed under Modify but is unchanged, which is fine.

## Verdict

CHANGES REQUIRED, for finding 1 only. Fix the child-item shift floor and add the three Emacs cases as tests.
Everything else is minor and ledgered.

## Fix check (729b958 test, 2e978f2 fix), finding 1

- The three cases from finding 1 now give Emacs 30.2's bytes and caret exactly (`emacs --batch -Q`). This
  includes the whole text of the `insert_item("9. a‸\n10. b\n - x\n")` case: `1. a\n2. ‸\n3. b\n   - x\n`.
  The cycle half is fixed: the child-drop fuzz's parent changes on `cycle_bullet` fell from 1486 to 528 of
  7826. The rest are inputs with odd sibling indents, which are finding 2's territory.
- **Still blocking: the new item that `insert_item` writes is not clamped.** `fix_splices` now floors the
  shift of existing child items. But `insert_item` computes the new line's indent separately
  (`first_shift`, from the parents' unclamped `acc`). When the new item is a sibling of a clamped child,
  it drops out of the parent:
  - `insert_item("9. a\n10. b\n - ‸x\n")` (insert before): ours `1. a\n2. b\n- ‸\n   - x\n`. The new item is
    top level, a sibling of `b`. Emacs: `1. a\n2. b\n   - ‸\n   - x\n`.
  - `insert_item("9) a\n10) b\n  - x‸\n")`: ours `... 2) b\n   - x\n - ‸\n`. The parent is right but the
    indent is not. Emacs: `   - ‸`.
  - The fuzz's insert parent changes are unchanged (1038 of 7826).
  - Fix: give the new line the same clamped shift as its siblings, the indent `fix_splices` would give
    an existing item at that place. For example, have `fix_splices` return the per-plan shift and floor
    and use them for `plan[pos]` instead of recomputing. Add both cases as tests.
- Minor (ledger): the fix commit 2e978f2 also rustfmt-reformats about 30 unrelated org-core files
  (1642+/409-), and that hides the 17-line fix. Separately, the clamp compares indent bytes with columns,
  so a tab-indented parent can still lose a space-indented child (rare).

Verdict: CHANGES REQUIRED (new-item indent on the insert path only).

## Fix check 2 (d76b41e test, 5962e80 fix, 16c613d undo of the reformatting), finding 1

- Both insert cases now give Emacs 30.2's bytes and caret exactly (`/usr/bin/emacs --batch -Q`):
  - `insert_item("9. a\n10. b\n - ‸x\n")` gives `1. a\n2. b\n   - ‸\n   - x\n`.
  - `insert_item("9) a\n10) b\n  - x‸\n")` gives `1) a\n2) b\n   - x\n   - ‸\n`.
  - The three cases from finding 1 still match.
- The new line now uses `clamped_shift` with the shift and floor that `fix_splices` returns, so the clamp
  is the one its siblings get.
- 16c613d undoes the reformatting: `git diff 9d7c12f..HEAD -- crates` touches only `list_ops.rs` and
  `tests/list_ops.rs`.
- Child-drop fuzz, items only:
  - Consistent 2-space indents per depth: 0 parent changes, out of 12751 `cycle_bullet` and 12751
    `insert_item` runs.
  - Random 0-5 space indents: 125 cycle and 98 insert changes. The insert count was 1038 before this fix
    (run with continuation lines). Every remaining case has siblings at different indents (e.g.
    `   1. x` and `  99. x` under one parent), which get different clamps. That is finding 2's territory:
    Org re-indents all siblings to one column.
- Continuation text lines can still leave an item when a bullet shrinks (`10. a\n more`), as in Emacs.

Verdict: APPROVED. Finding 1 is resolved. Findings 2-10 stay ledgered minors.
