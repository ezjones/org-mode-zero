# Review: #125, plan 5 Task 2b (insert_heading matches Emacs 30.2)

Commits: `f71b237..HEAD` (`b78ce20` tests, `f19285d` fix). Reviewer: Opus.

**Verdict: APPROVED**

Bar: blocking = breaks behaviour, tests, or the plan's one safety boundary. Nothing blocking found.

## How it was checked

- I read the diff against Emacs 30.2's own source (`/usr/share/emacs/30.2/lisp/org/org.el.gz`:
  `org-insert-heading`, `org--blank-before-heading-p`, `org-N-empty-lines-before-current`). Each step
  of `insert_heading_with` and `blank_before` maps onto a line of that code. That includes the 30.2
  `outline-next-heading` (any level) used when the heading is at bob, and the point-max "skip spaces
  and tabs, bolp" case.
- I ran a differential fuzz outside the repo (a scratch crate in `/tmp`, `CARGO_TARGET_DIR=/tmp/en-target-review`):
  - About 11,700 random documents. Lines came from a pool: headings at levels 1-3 (some empty, some
    with tags or TODO), `*`, multibyte text, empty and whitespace-only lines, drawers, keywords and
    list items.
  - Each document had LF or CRLF line endings, an optional BOM, and one of several endings (with or
    without a final newline, trailing blank lines, trailing spaces). Empty files and BOM-only files
    were included.
  - The caret went at a random line and character column, including EOF. Each case ran
    `insert_heading` or `insert_todo_heading`.
  - Every output was compared with `emacs --batch -Q` running `org-insert-(todo-)heading-respect-content`
    on the same file, comparing both the bytes and the caret's line and column.
- Results:
  - No panics.
  - Every splice starts and ends on a char boundary, never splits an old `\r\n`, and starts at or
    after the BOM. The BOM stays first, and the returned caret is a char boundary at or after the BOM.
  - The caret equals Emacs's point in every case where the bytes match.
  - The bytes match Emacs in all cases except one class (finding 1).
- The plan-1 tests changed in `tests/ops.rs` now hold Emacs's bytes, and the fuzz and the goldens
  agree with them: `insert_heading_after_last_line_without_newline`,
  `insert_heading_in_preamble_is_level_one_at_preamble_end`, `insert_heading_caret_after_stars`, and
  the preamble line of `bom_survives_every_op`. The commit message names all of them.
  `KNOWN_DIFFS` is empty. No other op or test changed, and no crate outside `org-core` calls
  `insert_heading` yet.

## Findings (all minor)

1. **An undocumented divergence from Emacs: a whitespace-only line just before the first heading.**
   This is the preamble case with the caret before the first heading, where the line just before
   that heading is only spaces or tabs, so `auto` makes `blank` true. It accounts for about 1.5% of
   the random cases and is the only class of byte difference.
   - Emacs's `org-N-empty-lines-before-current` ends with `move-to-column`. It puts the stars after
     the whitespace and writes a line that is not a heading:
     `"  \n* A\n"` becomes `"  * \n\n\n* A\n"`, and with `insert-todo-heading` there is no `TODO`
     either.
   - `empty_lines_before` drops the column, so ours writes a real heading at column 0:
     `"\n* \n  \n\n* A\n"`.
   - Ours is the better result, and no golden covers it. But it is not written down anywhere.
   - Suggest:
     - a one-line comment in `empty_lines_before` saying that `move-to-column` is deliberately not
       followed;
     - a unit test that pins our bytes;
     - or, per the plan's product-call rule, a note for the user.
2. **`diff_splice` checks for `\r` only in `old` at the suffix boundary.** In a file with mixed line
   endings, `new` could have a `\r` just before the kept suffix where `old` has none. The insert
   would then end in `\r`, and the kept `\n` would follow it in the new text. An old `\r\n` is never
   split and the bytes stay exact. I could not produce this with uniform line endings.
3. **Cost per `C-RET`.** Each call copies the whole text, makes up to about 5 `insert_str`
   memmoves, and runs a full prefix/suffix diff, so it is O(file). The plan allows an outline command
   one O(lines) step, so this is acceptable. Building the splice locally, around the insertion point,
   would avoid it on a 3.5 MB journal.
4. **Code shape.**
   - `blank_before` builds a dummy `Buf { s: String::new(), nl: "", .. }` only to call
     `line_before_empty`, which takes the text as an argument anyway. A free function would be
     clearer.
   - `emacs_insert_eof_without_newline_ends_with_newline` repeats
     `insert_heading_after_last_line_without_newline` exactly.
5. **A caret inside the BOM (`caret < 3`) is treated as the preamble.** Because of this,
   `"\u{FEFF}* A\n"` at caret 0 inserts the new heading before A. This predates the change, and
   callers never put the point before the BOM (repo rule). Noted only.
