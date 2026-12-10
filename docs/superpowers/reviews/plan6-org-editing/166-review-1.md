# Task 6b-1 review: table model and display width

Range: `1d96b30~1..dd9510c` (`table.rs`, `width.rs`, `tests/table.rs`, `table_golden.rs` enables `width`).

**Verdict: APPROVED**

Bar: blocking means it breaks behaviour, tests or the safety boundary. Nothing found reaches it.

## Checks run

- `cargo test -p org-core --test table --test table_golden`: all 9 plan tests and the golden test pass.
- Fuzz, run from a scratch crate in `/tmp` and not committed: 40,000 random documents built from `|`, `|-`, blanks, tabs, LF, CRLF, lone CR, BOM, headings, `#+begin_src`/`#+end_src`, drawers, `#+TBLFM:`, comments, list bullets and multibyte characters. It tried every offset from 0 to `len + 2`, so it covered offsets that are not char boundaries, offsets inside the BOM and offsets past EOF. There were no panics. In 271,711 hits, `table_at(..).is_some()` matched `context_at(..) == TableRow` every time. Every range (table, cell, formula) was a valid char-boundary slice inside the text, and each cell sat inside `Table.range`.
- Width tables: `ZERO` (43 ranges) and `WIDE` (86 ranges) are each sorted and non-overlapping. They overlap each other at 302A-302D and 3099-309A, and `ZERO` is checked first there (see 1b).
- Plan test list: all nine are present, with the plan's names. `table_in_src_block_is_text` also covers a closed drawer, a comment line and an unclosed block.

## Findings

1. **Minor (significant): `display_width` differs from Emacs 30.2 `string-width` on 2,605 code points (288 runs).** I compared every code point from 0 to 3FFFF against `/usr/bin/emacs --batch -Q` with `LC_ALL=C`, the same setup the goldens use. The 25 width goldens pass, but they sample only a little. The differences fall into four groups:
   - a. Combining marks we count as 1 that Emacs counts as 0. This covers most Indic scripts: Devanagari 0962-0963; Bengali 0981, 09BC, 09C1-09C4, 09CD; Gurmukhi; Gujarati; Oriya; Tamil 0BC0 and 0BCD; Telugu; Kannada; Malayalam; Sinhala. It also covers Lao 0EC8-0ECD, Tibetan 0F8D-0FBC, Myanmar 102D-1030 and others, Khmer 17B4-17D3, Hangul Jungseong/Jongseong 1160-11FF and D7B0-D7FB, Arabic 0600-0605, 061C and 06DD, Syriac 070F, NKo 07EB-07F3, 2DE0-2DFF, 2065-206F (which includes the bidi isolates 2066-2069), FB1E, FFF9-FFFB and many SMP marks.
   - b. Points we zero that Emacs does not. 302A-302D and 3099-309A are 2 in Emacs (we say 0), and 1AC1-1AFF is 1 in Emacs (we say 0).
   - c. Points that are wide in Emacs but 1 for us: 16FF0-16FF1, 18B00-18CD5, 18D00-18D08, 1AFF0-1AFFE, 1F1AD, 1FA00-1FA6D, 1FB00-1FB92, 2FFFE-2FFFF and 3FFFE-3FFFF.
   - d. Points we make wide that Emacs counts as 1. Our broad ranges include unassigned or Unicode-16 points, for example 2E9A, 2EF4-2EFF, 2FD6-2FEF, 3097-3098, 3100-3104, 3130, 31E4-31EE, 3248-324F, A48D-A48F, A4C7-A4CF, A97D-A97F, FE6C-FE6F, 187F8-187FF, 1B123-1B16F (with gaps), 1F203-1F20F, 1F266-1F2FF, 1FA75-1FA77 and 1FAE9-1FAEF.

   Effect: once realign lands (6b-2), a table holding these characters gets different padding from Emacs. Emacs would then see it as misaligned. No text is lost, so this is not blocking.

   Suggested fix, in 6b-2 or a follow-up: generate both tables from an Emacs dump. A one-line `--batch` loop over `(string-width (string u))` that prints the runs is enough. Commit the run list as a golden, add a test that checks every code point against it, and list any deliberate departures in `KNOWN_DIFFS`.
2. **Minor:** Step 3 says "scan only the table's own lines", but `table_at` scans the whole entry (`scan_entry`, then `mark_opaque`), just as `context_at` does. It needs that scan to know whether a line is inside a closed block. In a file with no headings the whole file is one entry, so each call costs O(file), and `mark_opaque` is O(lines²) in the worst case (many unclosed `#+begin_` lines). This is not per-keystroke, since only table commands call it, but keep it in mind for 6b-2's 10,000-row budget.
3. **Minor:** the plan lists `context.rs` under "Modify", but it was not changed. No change is needed: `context_at` and `table_at` both read the same `Line.table` / `opaque` flags from `scan_entry`, so they agree by construction, and both the test and the fuzz confirm it.
4. **Minor:** `display_width_matches_emacs` (`tests/table.rs`) re-parses the golden `.cmd` / `.answer` format, which the `width` arm in `table_golden.rs` already does. That gives two readers of one format.
5. **Minor:** there are no tests for offsets 1 and 2 (inside the BOM), offsets past EOF, an empty document, or a heading line right next to a table. The fuzz above covers all of these. A small property test like it would keep that coverage for 6b-2.
6. **Minor, existing before this task:** the doc comment on `list::scan_entry` says it returns `None` on a heading line. In fact it returns `Some` with no line holding the offset, and `table_at` and `context_at` both rely on `line_index` returning `None` there.
