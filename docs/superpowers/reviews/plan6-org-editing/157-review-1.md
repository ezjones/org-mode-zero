# Task 2c review 1 (issue #157): indent, outdent and move list items

Scope: `git diff 662ea7b..HEAD` (772abff tests, 22017d0 code): `crates/org-core/src/list_ops.rs`,
`src/ops/splice.rs`, `tests/list_ops.rs`, `tests/list_golden.rs`. Plan "Task 2c", Global Constraints, Review
Focus 1.

Bar: blocking = breaks behaviour or tests, loses or damages user text, panics, or breaks the safety boundary
(splices outside the list's line range). Everything else is a minor.

## How it was checked

- `cargo test -p org-core --test list_ops --test list_golden`: 29 + 1 pass. All 14 indent, outdent and move
  goldens run (the `ENABLED_OPS` arms are there) and match. `KNOWN_DIFFS` is unchanged.
- I fuzzed `indent_item` (all four forms) and `move_item` (both directions) from a scratch crate outside the
  repo: 227k calls, one at every char boundary of 3,000 random documents, but not between `\r` and `\n`. The
  documents mixed CRLF, BOM, EOF without a newline, tab and odd indents, checkboxes, multibyte text,
  continuation lines, src blocks inside items, blank lines and a heading. Outside the panics in finding 1:
  - the multiset of content lines (bullet removed) was the same before and after;
  - the BOM stayed, no splice started before it, and the caret never sat before it;
  - every caret was on a char boundary.
- I ran Emacs 30.2 (`/usr/bin/emacs --batch -Q`, temp buffers, scratch HOME) on 7 probe inputs.

## Findings

1. **BLOCKING: `diff_splice` panics on multibyte text.** `list_ops.rs:509`:
   `p = old[..p].rfind('\n')...`. Here `p` is the length of the common *byte* prefix, which can end inside a
   UTF-8 character, and then `old[..p]` panics. Any move whose two items start with the same lead byte hits
   it:
   - `move_item("- é\n- è\n", 0, true)` panics, and so does `up` at 6;
   - so do `"- 日\n- 月\n"` and `"- aé\n- aè\n"`.

   In the fuzz, 277 of 227k calls panicked, all at this line. A panic in a keystroke command takes the app
   down with unsaved edits. The fix is to search the bytes instead:
   `p = o[..p].iter().rposition(|&b| b == b'\n').map_or(0, |q| q + 1);`
   Also add multibyte item text to `indent_and_move_splices_stay_in_the_list`, which now uses only ASCII
   `item{n}`, and add a unit case like `down("‸- é\n- è\n")`.

2. Minor: **each op does work proportional to the whole file.** `restage` runs `Document::parse` over the
   whole of `text1`. `apply_splices` and `diff_splice` also copy and compare the whole file, twice per op.
   On a 3.5 MB file this costs 15 ms per `indent_item` and 7.6 ms per `move_item`; `insert_item` takes 2 µs.
   The Global Constraint "Ops scan the caret's own block ... they never scan the whole file" is broken. The
   result is still correct. To fix, renumber a re-scan of the list's own lines (a slice from the list start
   to the list end plus the delta), and diff only that range.
3. Minor: **tab-indented items.** `shift_line` removes only spaces. Outdenting `"- a\n\t- b\n"` (alone or
   with its subtree) returns `Ok` with no splices, a silent no-op. Emacs gives `"- a\n- b\n"`. When indenting
   `"- a\n- b\n\t- c\n"`, the child stays at its tab. Emacs gives `"- a\n  - b\n  - c\n"`. No text is lost.
   At the least, refuse with a message rather than return an empty `Ok`.
4. Minor: **child indents that don't match are left as they are.** Indenting `b` in
   `"- a\n    - x\n- b\n  - c\n"` gives `"- a\n    - x\n    - b\n  - c\n"`. That leaves one sibling group at
   columns 4 and 2, which `prev_sibling`/`next_sibling` (equal indent) then won't treat as siblings. Emacs
   normalises to `"- a\n  - x\n  - b\n  - c\n"`.
5. Minor: when Emacs writes the list it turns `-\ta` into `- a`, and ours keeps the tab: `"-\ta\n- b\n"`
   indented gives ours `"-\ta\n  - b\n"`, Emacs `"- a\n  - b\n"`. This belongs to `renumber` (Task 2b) more
   than to this task. Ledger it.
6. Minor: `diff_splice` returns one splice over every line between the first and last change. For example,
   indenting an item that holds a 3-line src block gives one `(4, 26)` replacement instead of per-line
   inserts. The bytes come out the same, but the editor's offset mapping collapses any mark or anchor inside
   that span. Moves need this anyway; indents could return `s1`+`s2` composed per line.
7. Minor: given an offset between `\r` and `\n`, which the editor never passes, `move_item` can return a caret
   past the end: 153 in a 152-byte output (`"...\r\n    1. [X] x日\r‸\n    - [X] ßè\r\n      more日"`, down).
   Clamping the caret would be cheap insurance.
8. Minor: for these ops, the goldens hold no CRLF, BOM, blank-line, EOF-without-newline or block cases. The
   unit tests cover CRLF, EOF and the BOM for moves. The property test has no tabs, BOM, blocks or multibyte
   text, which is why finding 1 got through.

The structure is good. Sibling rules match Org's same-parent, same-indent rule. Blank lines stay put on a
move. The EOF line end goes to whichever item ends up last. CRLF is kept, and the BOM is never touched. The
error messages match the goldens.

## Verdict

**CHANGES REQUIRED.** Finding 1 must be fixed, with a multibyte case added to the property test. Findings 2-8
are minors for the ledger. Finding 2 is a Global Constraint and is worth doing in the same fix round if it is
cheap.

## Fix check (a09ddd5, 8a6f2ac)

- Finding 1: **FIXED.** `"- é\n- è\n"` (down at 0, up at 6), `"- 日\n- 月\n"` and `"- aé\n- aè\n"` now swap
  without a panic.
- 9. **BLOCKING (new, same function): the suffix loop in `diff_splice` underflows.** When old is a pure
  suffix of new, `p == 0` and `s == o.len()`, so `o[o.len() - s - 1]` underflows (`list_ops.rs:521`). This
  is reachable: `indent_item(.., subtree: true, out: false)` (`M-S-→`) on the only item of a one-line list
  that starts the file, with no BOM, shifts the whole list one column, and old ends up a suffix of new.
  `"- a\n"`, `"- a\ntext\n"` and `"- a"` all panic. My earlier fuzz missed this because every document
  started with `intro\n`. Fix: cap `s` at `o.len() - p - 1` when `p == 0`, or stop the loop at
  `s < o.len()`. Add a unit case for each input.
- Verdict stays **CHANGES REQUIRED** until finding 9 is fixed.

## Fix check 2 (58774d8, 448cdac)

- Finding 9: **FIXED.** At byte 0, `M-S-→` now gives `" - a\n"`, `" - a\ntext\n"` and `" - a"`, and multibyte
  one-line lists shift the same way. None of them panics.
- I went through `diff_splice` by hand for the edge cases:
  - **The suffix trim stays in bounds.** `s <= cap = min(len) - p`, and the loop reads `o[o.len() - s - 1]`
    only while `s < o.len()`.
  - **The splice is never reversed.** `from <= to` and `p <= n.len() - s` both hold.
  - **Both cuts land on char boundaries.** `p` is 0, 3 (the BOM) or just after a `\n`. When `s > 0`, the
    suffix starts in old after a `\n` or at 0, and its first byte is the same in new, so it is a lead byte.
  - **Old a pure suffix of new:** the splice is an insert at 0.
  - **Old a pure prefix of new:** the splice starts after old's last `\n`.
  - **Empty old:** `s` is 0, so the splice is `0..0` with all of new inserted.
- `list_ops` 31 pass and `list_golden` 1 passes. No new blocking finding.

## Verdict after fix checks

**APPROVED.** Findings 1 and 9 are fixed. Findings 2-8 stay minors for the ledger.
