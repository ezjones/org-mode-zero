# Review 1: #123, plan 5 Task 1 (org-core: `move_to`, `insert_at`, TODO heading, helpers)

Range: `loop/plan4-editing..HEAD` (0c0684b tests, 948a52d impl). The bar: a finding blocks only if it breaks behaviour or tests, or loses or corrupts user text. Everything else is a minor.

## What was checked

- **Spec match.** `move_to` follows the "Shared interfaces -> org-core" rules. `k` comes from `t` for Before, `subtree_end_idx(t)` for After/Into, and `headlines.len()` for FileTop. The new root level is `t.level` / `t.level+1` / 1. `k == i || k == e` re-levels in place with `moved` empty. A no-op has empty splices and `caret = line_start`. The `moved` formulas for `k < i` and `k > e` are the spec's. Bytes come from `prepare`/`place_at` with `convert=false` (no line-ending conversion in one document). `insert_at` converts.
- **Brute-force check (scratch crate in /tmp, not committed).** Every outline of 1-5 headings at levels 1-3, odd headings with a body line. Eight variants: LF/CRLF x BOM/none x final newline/none, some with a preamble. Every `idx` was tried with every `Before/After/Into(t)` and `FileTop`: 167,448 Ok results and 29,352 refusals, 0 failures. For each Ok result:
  - The new headings `(level, title)` equal a tree model: remove `i..e`, insert at `k` (or `k-n`), re-level by the delta.
  - Every `Moved {from, to}` maps the old titles onto the new indices. `moved` is empty exactly when `k == i || k == e`.
  - The caret equals the new `line_start` of the root, or the old one for a no-op.
  - The BOM stays at byte 0, once. A CRLF file has no bare `\n`, and an LF file has no `\r`.
  - The lines (stars stripped) are the same multiset as before: no text is lost, merged or duplicated. A file that had a final newline keeps it.
  - Every refusal is `IntoOwnSubtree`.
- **The stricter `IntoOwnSubtree`.** The code also refuses any target `t` strictly inside `i..e`. Beyond the spec's rule, this adds only `After(t)`/`Into(t)` where `t` is a descendant of `idx` and `subtree_end_idx(t) == e`: 7,488 cases in the run, all with `t` a descendant. The spec would turn these into an in-place re-level that puts the heading "after its own child". That is not a legal move: the plan's drag resolver calls a drop inside its own subtree "no target", and Org's refile refuses it. The test `into_own_subtree_refused` (`Into(1)` on `* A\n** a\n`) requires it anyway. No legal move is refused: `Before(i)`, `After(i)` and FileTop on the last tree are no-ops, not errors. Acceptable tightening.
- **Both directions with ancestors.** `Before(parent)` (k < i) and `After/Into(ancestor)` where `k > e` or `k == e` all re-level correctly. Example: `* T\n** x\n*** I\n`, `move_to(2, Into(0))` gives `** I` in place.
- **`map_offset`.** Matches the Task 1 text:
  - an offset strictly inside a removal goes to its start;
  - at the removal's end it goes to start plus the insert length;
  - a zero-width insert at `p` pushes `p`;
  - a removal starting at `p` leaves it;
  - sorting by `(from, to)` handles a zero-width insert at a removal's start.
- **`headline_on_line`.** `offset < next_line || offset <= line_end` is right for the last line with no final newline. An offset of `len` after a final newline is `None`, which is correct. Offsets inside the BOM are `None`.
- **`heading_matching`.** Needs an exact `line_start` plus an equal full path.
- **Tests and gate.** `cargo test -p org-core --test move_to --test ops` passes (15 + 28). The `move_up_down_equal_plan1` and `move_to_into_equals_refile` oracles pass on `journal(200_000, 3)`. The CLAUDE.md "Plan 5 (outline) rules" section is present.

## Findings

1. (minor) `insert_todo_heading` follows the plan's rule ("first active keyword of the current keyword's sequence"), but Emacs 30.2 does something else. In `org-insert-todo-heading` (org.el:6675), with no prefix arg, as `org-insert-todo-heading-respect-content` calls it, the new heading gets the current heading's own keyword when it is not a done keyword. A done heading or one with no keyword gets `(car org-todo-keywords-1)`, the first keyword of the first sequence. So on a `WAIT` heading Emacs inserts `WAIT`, not `NEXT`. On a done keyword of the second sequence, Emacs inserts the first sequence's first keyword. The test `insert_todo_heading_first_keyword` asserts the plan's rule (`* Y t` gives `* X`). Task 2a's only TODO case, `#+TODO: NEXT | DONE`, probably won't tell the two rules apart. Suggestion: add a Task 2a case on a non-first active keyword and one on a done keyword, so Task 2b settles it ("Emacs wins").
2. (minor) The plan's `eof_without_newline` wording says "the file's own final-newline state is kept". The code, like plan 1's `move_up`/`swap` (and the oracle test forces them to match), adds a final newline when the last, unterminated subtree moves away from the end: `* A\n* B` becomes `* B\n* A\n`. No text is lost, and the test asserts this result. Task 2a's "down on the last subtree with no final newline" golden will decide which one Org does.
3. (minor) `insert_todo_heading` falls back to the first sequence that *has* an active keyword (`find_map`), not strictly the first sequence's first active keyword. They differ only for a sequence with no active states (`#+TODO: | DONE`). Harmless.
4. (minor) `move_to` with `idx` out of range returns `NotOnHeading`, and a bad target returns `InvalidTarget`. The spec doesn't say which. Fine as is, but Task 8 should not show `Not on a heading` for a stale sidebar index.
5. (minor) `move_to` checks `t` inside `i..e` and then `k` inside `i..e` separately. Once the first check is there, the second fires only for `Before(t)` with `t` inside, which the first check already catches. Redundant but harmless.

Verdict: APPROVED
