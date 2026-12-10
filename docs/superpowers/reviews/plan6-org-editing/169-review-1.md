# Task 6c-2 review: table columns, moves, create and convert

Range: `79aec26..ad5609a` (`5126dc7` tests, `ad5609a` code). The code adds `insert_column`, `delete_column`,
`move_row`, `move_column`, `create_table`, `convert_region`, `parse_table_size` and `DEFAULT_TABLE_SIZE` in
`crates/org-core/src/table_ops.rs`, seven `OpError` variants in `ops/splice.rs`, and enables every table golden op
with `no_table_case_skipped`.

**Verdict: CHANGES REQUIRED**

Bar: blocking means it breaks behaviour or tests, loses or damages user text (splices outside the table, CRLF or BOM
handling, panics on odd input such as non-char-boundary offsets, empty cells, unterminated rows, huge sizes), or
breaks the plan's safety rules. Everything else is a minor. Accepted before this review: KNOWN_DIFFS
`insert-col-cjk`, `convert-cjk` and `create-mid-line`, and `move_row` not rewriting `#+TBLFM`.

## Checks run

- I read every new splice site:
  - The column ops and `move_row` go through `Work::done`. Every splice there is inside a source row's line (`p..ce`,
    or `ls..ce` now that a row whose indentation changed is replaced from `ls`). Line endings stay as they were.
  - `move_row` at EOF with no final newline appends the file's newline to the last row's splice, or inserts it at
    `ce`. That is still inside `table.range`.
  - `convert_region` makes one trimmed splice per changed line inside its window (the region's lines plus the
    neighbouring `|` lines), and its prefix and suffix trims are moved back to char boundaries.
  - `create_table` makes one zero-width insert, at the line start or at the caret.
- Ran a scratch sweep from a crate in `/tmp`, outside the repo. Every op was called at every byte offset (char
  boundary or not) of 19 odd tables, each with 4 prefixes (none, LF, CRLF, a heading):
  - The tables included `|`, `||`, `|-`, unterminated rows, tabs in cells and indentation, mixed indentation,
    `#+TBLFM`, CRLF without a final newline, BOM with CRLF, combining marks and CJK, a table under a list item, and
    a lone `\r` at EOF.
  - `create_table` was called at every offset of 9 documents, with sizes `None`, 1x1, 3x4, 0x1, `usize::MAX`x2 and
    1000x1000.
  - `convert_region` was called on every `s..e` pair of 13 documents (quoted CSV, tabs, blank lines, headings, BOM,
    CRLF at EOF, CJK).

  Results:
  - At char-boundary offsets there was no panic and no splice outside the table. The caret was always on a
    boundary, never before the BOM, and never between `\r` and `\n`. The BOM was always kept, and moves did not drop
    any cell text.
  - Non-boundary offsets panic (finding 2).
  - `parse_table_size` handles overflow (`None`), and `create_table` rejects 0 and huge sizes.
- Ran 44 extra cases through Emacs 30.2 with the project's driver (`tools/org-golden-table.el`, same env, files in
  `/tmp`). I compared them with the ops in a scratch binary that mirrors `run_table_golden`.
  - 29 match byte for byte with the same point. They cover:
    - the unterminated-row cases `dc-unterm-mid` (caret on a middle cell of an unterminated row),
      `ic-unterm-last` and `mcr-unterm-other`. Finding 1 fires only when the caret is in or past an unterminated
      last cell;
    - delete-col before the first pipe (with and without indentation), at EOL and on a rule;
    - insert-col at BOL, at EOL, on a rule and with an unterminated row;
    - move-col on a rule, at EOL, past an unterminated last cell and with short rows;
    - move-row with mixed indentation, before `#+TBLFM`, up to EOF with no newline and with a rule at EOF;
    - create with a BOM and in a list;
    - convert with blank lines, inside a table, with a leading tab, with unterminated or spaced quotes, with a
      heading and with CRLF at EOF.
  - The rest are finding 1, minors 4 to 7 and 12, and the known CJK and mid-line-caret classes again (`mcr-wide`,
    `cv-wide-blank`, a 1x1 and an indented mid-line create).
- `cargo test -p org-core` was not re-run here: the gate passed on `ad5609a`.

## Findings

### Blocking

1. **`delete_column` on an unterminated row deletes the column left of the caret.**
   - The column is `min(pipes before caret, pipes in row - 1)`. That clamp is right for a closed row with the caret
     after its last pipe. On an unterminated row (`| a | b | c`, very common while typing a row) it counts one cell
     too few.
   - Results, checked against Emacs 30.2:
     - Caret on `c` in `| a | b | c\n| 1 | 2 | 3 |\n` gives `| a | c |\n| 1 | 3 |\n`. Column `b` and its data are
       gone from every row, and `c` survives.
     - Caret on `b` in `| a | b\n| 1 | 2 |\n` deletes column `a`.
     - Caret on the trailing `x` of `| a | b |  x` deletes column `b`.
   - Emacs never deletes a column the caret is not on. In all three cases it leaves the unterminated cell alone and
     removes only the caret's column from the closed rows.
   - Fix: count the caret row's cells as pipes − 1, plus 1 when the text after the last pipe is not blank. Clamp
     `col` to that.
   - Either result is acceptable: deleting the caret's column in every row, or Emacs's exact quirk. If it differs
     from Emacs, record it in a golden plus `KNOWN_DIFFS`.
   - Add a test for each of the three inputs above.
2. **Non-char-boundary offsets panic.**
   - Affected: `insert_column`, `delete_column`, `move_row`, `move_column` and `convert_region` (`region.start` or
     `region.end` inside a multi-byte character).
   - They slice `content[..pos]`, `text[l.ls..offset]` and `text[..pos]` in `line_start_of` with the raw offset.
     `create_table` already snaps its offset down to a boundary.
   - The editor's caret and selection are always on boundaries, so no user path reaches this today. The review bar
     lists it, though.
   - The same panic exists in the pre-6c-2 `realign`, `next_cell`, `next_row`, `insert_row` and `delete_row`. The
     6b and 6c-1 sweeps used only boundary offsets.
   - Fix: snap `offset` down to a char boundary at the top of every public function, as `create_table` does.
     Alternatively, have `Work::new` return the snapped offset and use only that.
     - Snapping inside `Work::new` alone is not enough. `data_pos`, `move_row`, `next_row`, `delete_row` and
       `insert_hline` all clamp and slice the raw `offset` argument themselves.
     - Also snap `table::realign` and both ends of `convert_region`'s region.
   - Extend `splices_stay_in_table` to every byte offset. Today it filters with `is_char_boundary`.

### Minor (ledger)

3. `create_table` at an offset between `\r` and `\n` splits the CRLF. `"text more\r\n"` at 10 gives
   `"text more\r\r\n|---…\r\n\n"`: a lone `\r` and a bare `\n`. The plan 4 caret rule keeps the editor from passing
   that offset. Snapping such an offset back before the `\r` (or forward past the `\n`) would close it.
4. `convert_region` with trailing blanks (`a b  \nc d\n`) adds an empty last column (`| a | b |   |`). Emacs gives
   `| a | b |`. No text is lost. There is no golden for it.
5. `convert_region` next to an indented table (`  | x | y |\na b\n`, convert line 2) leaves the new row unindented
   and the caret at 14. Emacs indents it to the table's indentation (caret 16). Converting already-indented table
   rows puts the caret at 2, where Emacs gives 0. The text is the same.
6. Unterminated rows in `move_column` and `delete_column`:
   - We also swap or delete the unterminated row's trailing cell (`mcl-unterm`, `mcl-unterm-other`,
     `dc-unterm-other`, `dc-unterm-single`).
   - Emacs leaves that cell alone, because its regexps need a closing pipe.
   - Ours is the saner result. No golden covers it, and if kept it is a product call for `KNOWN_DIFFS`.
7. Mid-line `create_table` with 1 row keeps the caret-column indent (`t\n |   |\n`). The 1x1 text matches Emacs; only
   the caret differs (5 against 0, the known `create-mid-line` class). Nothing to do beyond noting that the
   `create-mid-line` KNOWN_DIFFS comment also covers 1-row and indented mid-line creates.
8. `create_table` caps tables at 1,000,000 cells. The plan says "no cap", and the refusal message (`Table size must
   be COLUMNSxROWS, both at least 1`) is misleading for `2000x1000`. Either drop the cap or give it its own wording.
9. `parse_table_size` accepts `X` and `+3`. Org splits only on ` *x *` and would read `+3` as 3. Harmless.
10. The signature differs from the plan's shared interface: `create_table(doc, offset, size: Option<(cols, rows)>,
    region)` against `cols, rows`. That is fine, but Task 12's `apply_table_size` should be written against the real
    one. The plan's `convert_region` is also public now, beside `create_table`.
11. `splices_stay_in_table` was not extended to `create_table` or `convert_region`, although Step 1 asks for it
    "extended to these ops". There is no property check that convert's splices stay inside the region's lines plus
    the adjacent table lines. The sweep above found none outside, but a regression would go unseen. Add both ops in
    the same fix round as finding 2's every-byte-offset extension.
12. `move_column` right with the caret inside an unterminated last cell (`| a | b | c` at `c`) gives the same text
    as Emacs (a realign), but the caret lands at 13 where Emacs gives 10. The edge check counts the pipes after the
    caret (here 0), so it says nothing. No text is lost.

## Fix check (`02ab016..6c2d9db`)

**Verdict: APPROVED**

I checked findings 1 and 2 only, against `5feb41c` (tests) and `6c2d9db` (code).

1. **Fixed.** `delete_column` now counts the caret row's cells as `pipes - 1`, plus 1 when the text after the last
   pipe is not blank, and clamps `col` to that.
   - I traced all three review inputs: `| a | b | c`, `| a | b` and `| a | b |  x`. Each now deletes the caret's own
     column: the unterminated cell is truncated, and the closed rows lose that column. No neighbouring column is
     touched.
   - A closed row with the caret after its last pipe has an empty tail, so it keeps the old clamp. `delete-col-last`
     still matches Emacs.
   - `delete_column_unterminated_row` covers the three cases.
2. **Fixed.** `floor_boundary` is called first in every public function that takes an offset: `realign`,
   `next_cell`, `next_row`, `insert_row`, `delete_row`, `insert_hline`, `insert_column`, `delete_column`,
   `move_row` and `move_column`, plus both region ends of `convert_region`.
   - That covers `data_pos` and the functions that slice the raw `offset` themselves.
   - `table_at` and `create_table` were already safe.
   - `splices_stay_in_table` now runs every byte offset. The splice-range assertions still apply to the 14 table ops
     only; create and convert are only checked for not panicking, so minor 11 stays partly open.
   - `non_boundary_offsets_do_not_panic` covers every op.
   - `cargo test -p org-core --test table_ops --test table_golden` passes: 22 tests.
