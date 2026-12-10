# Task 6b-2 review: table realign

Range: `1f882ae..ba9ce98` (`4ba36c3` tests, `ba9ce98` `realign` in `table.rs`; `table_golden.rs` enables `align`).

**Verdict: APPROVED**

Bar: blocking means it breaks behaviour, tests or the safety boundary (no text lost or damaged, splices stay
in table rows, CRLF/BOM/byte offsets, idempotence, bounded cost for 10,000 rows). Nothing found reaches it.

## Checks run

- `RUSTFLAGS=-D warnings cargo test -p org-core --test table --test table_golden`: 21 pass (1 ignored), golden test passes.
- `cargo test --release -p org-core --test table -- --ignored realign_10000`: median 2.00 ms against the 50 ms budget.
  `gate.sh --full` runs `cargo test --release --workspace -- --ignored`, so the budget test runs there.
- Read Emacs 30.2's `org-table-align`, `org-table--align-field`, `org-table-to-lisp`, `org-table-save-field`,
  `org-table-current-column` and `org-table-goto-column` (`/usr/share/emacs/30.2/lisp/org/org-table.el.gz`) against
  `realign`. These all match: the `>=` fraction rule, how empty cells and cookies count, "first letter cookie wins",
  `<N>` with no letter counting as non-empty text, left-biased centring, trimming only blanks and tabs, a width of at
  least 1, short rows padded, rules rebuilt as `(w+2)` dashes joined by `+`, and only changed rows replaced.
- Caret: Emacs counts separators before point (`[+|]` on a rule line), then goes to the Nth `|` of the new line and
  steps over one blank. `realign` does the same. The `shift` from earlier changed rows is added before the caret row's
  own splice. Offsets in the indentation go to the line start, offsets past the last `|` go to the line end. A rule
  row with more `+` than columns falls back to the line end (`nth` gives `None`) and does not panic.
- Splices run from the row's first `|` to its content end. They never cover the indentation, the `\r\n`/`\n` or the
  BOM (`range.start` is after the BOM). The property test `realign_splices_stay_in_table` covers BOM, CRLF, indents, EOF
  with no newline, rules and wide characters, at every char-boundary offset. It checks that splices stay inside rows,
  that nothing overlaps, that bytes outside the table are the same and that a second realign gives no splices.
- Cost: one `table_at` (an entry scan, see 6b-1 finding 2), one walk over the lines, one pass for widths and one pass
  to build rows. Nothing is quadratic.
- KNOWN_DIFFS (5), checked by re-running the driver in a tempdir:
  - `align-cjk`, `align-emoji`, `align-combining`: the claim holds. Under `LC_ALL=C` Emacs pads with bogus widths. Under
    `LC_ALL=C.UTF-8` Emacs 30.2 gives output byte for byte equal to ours on all three cases.
  - `align-tabs`: Emacs gives 9 under both locales and we give 10. This is a product call and its comment is clear.
  - `align-not-table`: justified. Emacs moves point to the start of the buffer; returning `NotInTable` is the right API.

## Findings

1. **Minor: mixed indentation is not normalised.** Emacs rebuilds every row with the first row's indentation
   (`indent` = `[ \t]*|` at `org-table-begin`). `realign` keeps each row's own `text[ls..p]`. Emacs turns
   `"| a |\n  | bb |\n"` into `"| a  |\n| bb |\n"`; we give `"| a  |\n  | bb |\n"`, so the bars still do not line up.
   Our result is idempotent and loses nothing. The fix is cheap: use the first row's `text[ls..p]` for every row and
   start each splice at `ls` instead of `p`, which is still inside the row's line. Add a golden.
2. **Minor: degenerate tables differ from Emacs.** All three cases were checked against Emacs 30.2:
   - a table whose rows hold no cells, `"|\n"`: Emacs gives `"||"`, we give `"|   |"`.
   - `"|\n|-|\n"`: Emacs gives `"||\n||"`, we give `"|   |\n|---|"`.
   - a rule-only table takes its column count from the first line in Emacs (`"|-----|\n|-+-|"` gives 1 column, `"|---|"`),
     but from the widest rule in ours (2 columns).

   These are rare and harmless. Match them, or list them in `KNOWN_DIFFS` with a golden.
3. **Minor: `is_number` is narrower than `org-table-number-regexp`.** `string-match-p` runs with `case-fold-search` set
   to `t`, so Emacs counts `NaN`, `Inf`, `1X2` (the `x` matches case-insensitively) and `-0x1F` (an optional `[<>]?[-+]?`
   before the hex, and `.` allowed in it). It also counts `16#FF` (the `[0-9]+#...` form) and `uinf`. None of these
   count in ours, so the column's alignment can flip: Emacs right-aligns `NaN/Inf/x/y`, we left-align it. Checked
   against Emacs. Add these to the golden set.
4. **Minor: `realign` panics on an offset that is not a char boundary** (`text[p.min(at)..at]`, `table.rs:210`).
   `table_at` does not panic there (6b-1's fuzz showed that). Editor carets are always on boundaries, so this is not
   blocking. Flooring `offset` to a char boundary would make the op total, as `table_at` is.
5. **Minor: goldens could drop three KNOWN_DIFFS.** `tools/org-golden-table.sh` runs with `LC_ALL=C`. Running the
   `align-*` cases with `LC_ALL=C.UTF-8` would make `align-cjk`/`-emoji`/`-combining` real goldens, and 6c-1's
   wide-character cases would then be checked as well.
6. **Minor: the `align-tabs` product call goes to the user** (Global Constraints: "a product-call difference goes to
   the user"). Make sure it is in the batched user checks. Note that how a tab in a cell is drawn also depends on the
   renderer's tab stops, not only on `display_width`.
7. **Minor, carried over:** 6b-1 finding 1 (`display_width` differs from `string-width` on about 2,600 code points) is
   still open. Realign now turns that into padding that differs from Emacs for those scripts.
