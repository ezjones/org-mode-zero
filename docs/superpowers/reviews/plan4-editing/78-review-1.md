# Review of #78 (plan 4 Task 3, incremental reparse), round 1

Range: `41413bf..5118735` (`58025b3` tests and `random_edit`, `5118735` implementation) on `loop/plan4-editing`.
Read: `crates/org-core/src/{document.rs, scan.rs, drawer.rs, settings.rs, outline.rs, ops/splice.rs}`, `crates/org-core/tests/{edit.rs, perf.rs}`, `crates/org-fixtures/src/lib.rs` (`random_edit`, `edge_cases`), the plan (Global Constraints ~55, the Task 3 interface ~143-160, Task 3 ~439-487, Review Focus item 4).

**Bar.** A finding is blocking only if it breaks behaviour or tests, or the plan's safety boundary. Here that includes any case where `Document::edit` differs from a full `Document::parse`. Everything else is a minor.

## Verdict: APPROVED

No blocking findings. I could not make the incremental result differ from a full parse, and I tried exhaustively (below).

## What was checked

1. **Equivalence, proved by throwaway tests (deleted, not committed).** Each edit was checked three ways: `doc.edit` against `Document::parse` on `text`, `settings` and `outline`; then `Reparse` against the text (unchanged outside `old`; `new_heads` count consistent; every splice inside `old`).
   - **Exhaustive single splice:** 291,330 edits with 0 failures. That is every `(from, to)` pair of char boundaries, crossed with 21 inserts: `""`, `x`, `*`, a space, `\n`, `\r\n`, a lone `\r`, `* `, `** h\n`, `\n* `, `:END:\n`, `:PROPERTIES:\n`, `#+begin_src\n`, `#+end_src\n`, `#+TODO: X | Y\n`, `#+`, a `SCHEDULED:` line, `:ID: z\n`, `é`, `#+TITLE: t\n` and `TODO `. The 11 base texts:
     - a LF file and a CRLF file, each with property drawers and planning on both sides of headline edges;
     - `#+TODO` inside and outside a `#+begin_src` block;
     - a BOM file whose first line is `#+TODO`;
     - a BOM file with CRLF;
     - a file-level drawer;
     - deep/mid levels with no final newline;
     - multibyte text next to stars;
     - an unclosed drawer cut by a headline;
     - `"x\n"` and `""`.

     This covers removals and replacements that cross a headline edge, splices at EOF, zero-width inserts, and edits that touch or remove the BOM.
   - **Random multi-splice:** 220,000 lists of 2 to 4 sorted, non-overlapping splices (adjacent and same-point zero-width inserts included) on the same bases. 0 failures.
   - **Random sequences:** 39 seeds × 150 `random_edit`s on every `edge_cases()` text, the bases above, a CRLF `journal(20_000, 5)` and a BOM `journal(20_000, 5)`. All pass.
2. **Region start.** The implementer's deviation is to start one headline earlier when `lo <= line_start + level`. It is **required, and it is sufficient.** A line is a headline because of three things: the `\n` before it (at `line_start - 1`, so `lo` lies in the previous section), its stars, and the space at `line_start + level`. If an edit makes headline *i* stop being a headline, the limit of headline *i-1*'s planning line and property drawer grows. With the plan's literal rule, *i-1* would not be re-scanned. `deleting_heading_stars_merges_open_drawer` shows this case. Edits after `line_start + level + 1` cannot change whether the line is a headline, and nothing else in *i* is visible to *i-1*.
3. **Region end** is the headline after `line_end_of(hi)`. That headline's preceding `\n` sits at or after `hi`, so no splice touches it. `scan_headlines` bounds the last re-scanned headline by that (shifted) start or by EOF, as the full parse does. `parse_planning` and `parse_property_drawer` read nothing past `limit`.
4. **The BOM in the `#+` touched-line check** (the implementer's second deviation) is **required.** `file_settings` strips the BOM, so the first line of `"\u{FEFF}#+TODO: …"` is a keyword line. The plan's literal rule ("starts with `#+` after blanks") would miss it, and the `todo` change would be lost. The exhaustive run covers that base.
5. **Settings.** `file_settings` reads only lines that start with `#+` after blanks. Its block state flips only on `#+begin_`/`#+end_` lines and is not bounded by headlines. So the check on touched lines in the old text and in the new text is complete. A changed `todo` gives `full: true`. Other changes are kept with `full: false`.
6. **BOM and CRLF.** They are re-checked when `lo <= ` the end of the first line, and a change gives a full re-parse. `scan_headlines` starts after the BOM.
7. **`file_properties`** is recomputed exactly when `region_start == 0`. The preamble can change only in that case, because otherwise headline 0 survives and `lo` lies after its stars.
8. **`parse_outline` is unchanged.** The split into `scan_headlines` and `link_outline` is the old loop moved, step for step: the same stack, `last_child`, the sibling rule, and subtree ends, with `limit = next headline or text.len()`. Every plan 1 test in `org-core` passes. `RUSTFLAGS=-D warnings` builds clean.
9. **Bounded work per edit.** The work is:
   - line-local `rfind`/`find`;
   - `touches_keyword_line` over the splice span;
   - a re-scan of one or two sections;
   - one shift pass and one `link_outline` pass over the headlines;
   - one `Vec::splice`.

   The O(headlines) passes are what the plan's step 7 allows. `file_settings` (O(file)) runs only when a touched line is a `#+` line.
10. **Tests run.** `cargo test -p org-core` is green, and so are `oracle_random_edits_long` and the four budgets in release (see minor 1 for the medians).

## Minors (none blocking)

1. **`edit_new_heading_budget` sits on its 4 ms limit and will flake in `gate.sh --full`.** On this machine it ran alone three times at 3.997, 3.866 and 3.871 ms, and at 3.56 ms when run in parallel. The commit message says 2.228. The cost is not in `edit`. It is the benchmark's `base.clone()`, whose `Vec` and `String` have `capacity == len`. When the edit adds a headline, the 17,407 × 272 B = 4.7 MB headline `Vec` is reallocated and copied into fresh pages. A throwaway probe gave a median of 3.661 ms as cloned and **0.467 ms** after `doc.outline.headlines.reserve(64); doc.text.reserve(64)` (outside the timer). Fix before Task 20: reserve in `edit_median` after the clone. That reflects the app, where a live buffer has slack capacity. Optionally, also report the realloc case separately.
2. **The oracle is weaker than the code it guards.** `random_edit` makes only single-splice pure inserts or pure removals. It never makes multi-splice lists or replacements (`from < to` with a non-empty insert), and it never touches the BOM. The only multi-splice coverage is the one unit test `several_splices_one_edit`. Tasks 4a, 4b and 11 reuse `random_edit`, and undo and paste produce multi-splice and replace edits. Suggest a `random_edits` (plural) helper that sometimes yields 2 or 3 sorted splices and a replace. Also suggest a small exhaustive test like the throwaway above: about 1 s in release, a few seconds in debug if trimmed. Nothing fails today. This is about keeping that true.
3. **Partial mutation on a bad splice.** `edit` checks the sort and overlap order before it mutates, as `apply_splices` does. A non-char-boundary `from`/`to` on an inner splice (not `lo`/`hi`) panics inside `replace_range` after the later splices are already applied. `apply_splices` would panic without having changed anything. This only happens on a caller bug, but a cheap `is_char_boundary` assert in the validation loop would make the panic the same and keep `self` intact.
4. **`Reparse.heads` widens for edits at a heading's start.** An edit at `line_start..=line_start+level` (typing at column 0 of a heading, Enter there) reports the previous headline too, so Task 4a re-rows one extra section. This is correct and cheap. Document it on `Reparse` so 4a does not assume `heads.start` is the headline at `lo`.
5. **Nit.** `hi` is computed as `sorted.iter().map(|s| s.to).max().unwrap_or(last.to)`. After the non-overlap assert, this always equals `last.to`.
