# Task 6c-1 review: table cell motion, rows and rules

Range: `36407b8..708a2e8` (`1058d05` tests, `708a2e8` `table_ops.rs` with `next_cell`, `next_row`, `insert_row`,
`delete_row`, `insert_hline`; `NoPreviousField` in `OpError`; `table_golden.rs` enables `tab`, `s-tab`, `ret`,
`insert-row`, `delete-row`, `hline` and `hline-and-move`).

**Verdict: APPROVED**

Bar: blocking means it breaks behaviour or tests, or loses or damages user text, or breaks the safety boundary
(splices stay in the table's lines; CRLF, BOM and EOF are kept; the caret is never before the BOM or between `\r`
and `\n`). Nothing found reaches that bar. The findings below are minors for the ledger.

## Checks run

- `RUSTFLAGS=-D warnings cargo test -p org-core`: everything passes. That includes `table_ops` (11 tests) and
  `table_goldens_match_emacs` with the seven ops enabled.
- Read every splice site:
  - Realigned rows are replaced only from `p` to `ce`, which leaves the indentation and the line ending alone.
  - Added rows are zero-width inserts at a source row's `ls`, at the last row's `nx` (`== range.end`), or at its `ce`
    with the file's newline put first when the file has no final newline.
  - `delete_row` removes `ls..nx`.
  - `insert_hline` (no move) inserts at `nx`, or at `ce` when there is no final newline.

  All of these are inside `table.range`. When a row is added at the end of a file with no final newline, the last
  row's `eol` is set in `Row` and the same newline is added by the splice. The caret sum in `done` therefore matches
  the bytes written.
- Checked how the ops follow Emacs 30.2's `org-table-next-field`, `-previous-field`, `-next-row`, `-insert-row`,
  `-kill-row`, `-insert-hline` and `-hline-and-move`:
  - `forward` follows `next-field` step by step: the error branch adds a row below, a blank tail does a second
    search, the `^[ \t]*|[^-]` jump counts a bare `|` row as a data row, and only-rules adds a row above them.
  - `next_row`'s line split matches `org-return` (`[ \t]*$` / `bolp`).
  - `delete_row`'s caret fallback matches `forward-line -1` when the next line is not a row.
- I ran 23 extra cases through Emacs 30.2 with the project's driver (`tools/org-golden-table.el`, same env, in a
  tempdir) and compared them with a scratch test (since deleted). 19 match byte for byte with the same point:
  - ret on a rule (at the start and mid-rule), ret from a wide row to a short one, ret on a lone `|` row;
  - tab with a `#+TBLFM:` after the table, tab on a rules-only table, tab over two trailing rules, tab on an
    unterminated last row, tab from the indentation, tab on empty cells;
  - s-tab on a rule, s-tab with a rule as the first row, s-tab in the indentation;
  - insert-row on a rules-only table;
  - hline-and-move with a `#+TBLFM:` after the table, hline-and-move on a last rule;
  - delete-row before a `#+TBLFM:` line, delete-row with tab indentation;
  - hline with tab indentation.

  The 4 that differ are findings 1, 2 and 4, plus the known `hline-eof-no-newline` case again.
- Odd-input sweep (scratch, deleted): every op at every char-boundary offset of 22 odd tables, each with no prefix,
  an LF prefix and a CRLF prefix. The tables included `|`, `||`, `|-`, a bare `|` row, tabs in cells and in the
  indentation, trailing blanks, a BOM with CRLF, a combining mark and CJK, a table under a list item, a table after a
  closed src block, a lone `\r` at EOF, and a CRLF table ending in `|`.
  - No panic and no splice outside the table.
  - The caret was always on a char boundary, never before the BOM, and (except ret's split and delete) still in a
    table.
  - Cell text was kept apart from finding 5. The only caret between `\r` and `\n` is finding 3.
- Checked the KNOWN_DIFFS by re-running Emacs:
  - `tab-wide`: under `LC_ALL=C.UTF-8`, Emacs gives exactly our output (`|    1 | 22 |`), so it is the same
    `LC_ALL=C` pixel-width effect as `align-cjk`.
  - `hline-eof-no-newline` and `hline-and-move-eof-no-newline`: Emacs glues the rule onto the last row, which breaks
    the table; `hline-and-move` then builds a 4-column mess. Adding the newline first is the sane choice.
- The code commit changed two test expectations, and both changes are corrections. In
  `crlf_new_rows_use_crlf`, RET after the last pipe at offset 9 puts the caret at 9 + 2 = 11, not 12. The BOM tab
  case now starts mid-cell (offset 5); from offset 3 the right answer would be the first cell. The delete caret bound
  in `splices_stay_in_table` was relaxed to the line before the table, which is Org's `forward-line -1`. The BOM
  bound (≥ 3) still applies.

## Findings (all minor)

1. **`insert_hline` (no move) on a row that does not end in `|`.** Emacs runs `org-table-align` first in that case
   (`(unless (string-match-p "|[ \t]*$" ...) (org-table-align))`). We build the rule from the unaligned cells.
   - Input: `| 1 | 22` followed by `| 3 | 4 |`.
   - Ours: `| 1 | 22` / `|---+---|`.
   - Emacs: the table is realigned, giving `| 1 | 22 |` / `|---+----|`.

   No text is lost and the next realign redraws the rule. Either realign first on an unterminated row, or record it as
   a known diff.
2. **`insert_hline` on a row with blanks after the last `|`.** Emacs copies the trailing blanks onto the rule
   (`|---+----|  `). `rule_like` trims them. This is cosmetic, and ours is arguably better. No change needed beyond
   the ledger.
3. **A lone `\r` at EOF (`| a |\r`, no `\n`).** `line_bounds` counts that `\r` as content. `insert_hline` then
   inserts `"\n|---+--|\n"` after it, which makes a `\r\n` pair in an LF file and leaves the caret (6) between `\r`
   and `\n`. The rule also gets an extra `--` column from the `\r` "cell". This input is degenerate and no text is
   lost. It would be fixed by treating a trailing `\r` as a blank in `rule_like`/`is_rule` and in the caret clamp.
4. **Mixed indentation.** With `| a | b |` followed by `  | 1 | 2 |`, Emacs's align re-indents every row to the first
   row's indentation. `realign` (6b-2) keeps each row's own. This shows through tab, ret and insert-row, because they
   realign. It is not text loss. It belongs to `realign`, so record it there (a golden plus KNOWN_DIFFS, or follow
   Emacs).
5. **A malformed rule loses its text when a realigning op runs.** For example, `|-x-|` becomes `|---|`. That is
   Org's own rule: any `|-` line is a rule, and `org-table-align` redraws it. It is inherited from `realign`. This is
   a note only, not a change.
6. **The property test is weaker than it looks.**
   - It counts all runs together (`ran > 2000`), so an op that always returned `Err` would still pass. Count per op.
   - It never asserts that the caret is not between `\r` and `\n`, and never checks that cell text is kept.
   - Its generator has no tabs, no trailing blanks, no bare `|` rows and no lone `\r`.

   The sweep above covered these gaps and found only finding 3, so this is about hardening the test for 6c-2.
   Worth adding the per-op count and the CRLF-caret assertion when 6c-2 extends `splices_stay_in_table`.
7. **The plan says product-call diffs go to the user.** `hline-eof-no-newline` and `hline-and-move-eof-no-newline`
   are product calls, so the coordinator should list them for the user. They already have a comment in KNOWN_DIFFS.
8. **Cost.** Each realigning op scans the entry twice: `table_at` runs in `Work::new` and again inside `realign`, and
   the row text is copied into `String`s. This is linear in the table, so it is fine. It could be one walk if tables
   of 10,000 rows ever show up in a profile.
