# Review 1: #185, plan 7 Task 7b (org-core capture placement)

Commits `3b08e42`, `2c2b3e8`, `8d57c0e` (diff `68b27c2..HEAD`). Reviewer: Opus.
Bar: blocking = breaks behaviour or tests, or the safety boundary (capture is a pure insert, never loses text, CRLF/BOM kept, no `\r\r\n`, no panic on odd input). Everything else is a minor.

## Verdict: CHANGES REQUIRED

One blocking finding (1). The safety boundary holds everywhere I probed it.

## What was checked

- **Goldens are really Emacs's.** I copied every `*.before.org` and `*.spec` into a tempdir and re-ran `tools/org-golden-capture.el` with `/usr/bin/emacs` 30.2 under the `.sh`'s env. All 65 outputs (63 `.after.org`, 2 `.error`) are byte-identical to the committed ones.
- **`KNOWN_DIFFS` is exactly right.** A line-level check finds the goldens where Emacs dropped an existing line: `dt_blank_before_year`, `el0_blank1`, `el0_blank2`, `file_prepend`, `ws_only_eof`, `ws_only_line`, `ws_only_line_el0`. These are the 7 listed. No other golden needed an exception.
- **Throwaway fuzz** (200,000 random cases, deleted afterwards). Documents were built from headings with keywords, priority, cookies and tags, datetree headings, lists, planning and property lines, blank and whitespace-only lines, an ideographic space, multibyte titles, a lone `\r`, `*` and `* ` lines. Line endings were LF, CRLF or mixed, with an optional BOM, and the last line was sometimes unterminated. Every target and kind was used, with prepend, empty-lines 0-3, a leap-day date and odd entry texts (`""`, `"\n\n"`, `"* a\r\nb\rc"`, a headless body).
  - No panic, and no slice off a char boundary.
  - Always exactly one zero-width splice. Removing it gives the original.
  - The splice and the caret are never before the BOM.
  - The insert point is a line start, or the EOF of an unterminated file with the insert starting with a newline.
  - The insert always ends with a newline.
  - In a CRLF doc the insert has no bare `\n` or `\r`; in an LF doc it has no `\r`.
  - No new `\r\r\n`, except in minor 4.
- **The two changed tests are legitimate.**
  - `empty_lines_pad_only` (two blanks, `:empty-lines 1`) now expects the entry between the two blanks. That is golden `el1_blank2`. Both blanks are kept, so it is still a pure insert, and the plan's "kept, nothing removed" holds.
  - `datetree_in_date_order` (a year before a later year) now expects a leading blank line. That is golden `dt_year_before_later`. Org's `org-datetree-insert-line` inserts `"\n" stars` after `delete-region`, and at `point-min` this leaves a blank first line. The Rust `at == floor` rule reproduces exactly that, and it is still a pure insert.
- **`file+olp` with a missing level errors.** Confirmed in Org 9.7.11's source: `org-capture-set-target-location` calls `org-find-olp`, which signals `Heading not found on level %d: %s`. The goldens `olp_missing_level.error` and `olp_all_missing.error` hold that text. The Builder's calls still say "`file+olp` … creating missing levels", and the plan's `olp_creates_levels` test became `olp_missing_level_errors`. Emacs wins under Step 3, so this is right, but see minor 9.
- **Datetree ordering.** A day between days, a month between months, a year before a later year, an existing year with a new month, and an empty file all match Emacs exactly. English names are always used.
- **Headline matching.** Matched: a keyword, a priority cookie, tags, any level, and case-insensitive (`* inbox`, golden `user_inbox_case`). `COMMENT INBOX` matches in both Emacs and ours. Statistics cookies do not match: finding 1.

## Findings

### 1. BLOCKING: a heading with a statistics cookie is not matched, so a duplicate `* INBOX` is created

`* INBOX [1/2]` and `* TODO INBOX [50%] :t:` with `Target::Headline("INBOX")` give:

```
"* TODO INBOX [50%] :t:\n" -> "* TODO INBOX [50%] :t:\n* INBOX\n** new\n"
```

Emacs 30.2 matches both. `file+headline` uses `org-complex-heading-regexp-format`, which skips `[n/m]`/`[n%]` cookies before and after the title. I checked this with `re-search-forward` in `emacs --batch -Q`: it matches `* INBOX [1/2]`, `* [#A] INBOX`, `* COMMENT INBOX` and `* TODO INBOX [50%] :t:`.

Ours compares the raw `title` range, which still holds the cookie. The capture then goes under a new `* INBOX` at the end of the file, and every later capture follows it there. The text is not lost, but it lands under the wrong heading. A cookie on an inbox heading is common (checkbox and TODO statistics).

Fix: in `title_of` (used by headline, olp and datetree matching), strip leading `[digits%/]` cookies (each followed by spaces) and trailing ones (each preceded by spaces) before comparing. Then add a unit test for `* INBOX [1/2]` and `* TODO INBOX [50%] :t:`, and ideally a golden `user_inbox_cookie` made with the driver.

### Minors

2. **The final-newline decision is made before the `:empty-lines` scan moves `at`.** `ins.push('\n')` runs when `at == t.len()` and the text is unterminated. The pad code may then `trim_back` `at` to an earlier line, which leaves an extra blank line there. Example: `"* a\n\n  "` (unterminated whitespace-only last line) with `Target::File` and empty-lines 1/1 gives `"* a\n\n\n* new\n  "`, where `"* a\n\n* new\n\n  "` was intended. It is still a pure insert. Fix: compute the leading newline after `at` is final.
3. **A BOM-only file gets a leading blank line.** `"\u{feff}"` with `File` gives `"\u{feff}\n* new\n"`, and with `Headline` it gives `"\u{feff}\n* INBOX\n** new\n"`. Emacs sees an empty buffer and writes no blank. Fix: treat `t.len() == floor` as empty in the final-newline check.
4. **A CRLF file whose unterminated last line ends in a lone `\r`** (`"* a\r\n* b\r"`) gets `"\r\n"` appended, which makes `"* b\r\r\n"`. The `\r` is the user's own byte, so nothing is lost, but this is the one way the fuzz found to produce a `\r\r\n`. Fix: in a CRLF doc, when the text ends in `\r`, the leading separator should be `"\n"` alone, which completes the CRLF.
5. **`item`/`checkitem` ignore `:empty-lines`.** `pad` is false for them. Org 9.7 applies `:empty-lines` to items: before, only when appending and capped at 1; after, as usual. No golden covers this, and the user's templates use no item kind.
6. **An item is not re-indented to the list's indentation.** Under `"* Target\n  - a\n  - b\n"`, `- milk` lands at column 0 and starts a new list. Org re-indents to the list's item indentation. No golden has an indented list.
7. **Datetree matching is looser or stricter than Org's in rare shapes.**
   - `* 2026 notes` is taken as the year, where Org's regexp needs the title to be the year alone.
   - Only level-1 headings are searched for the year, where Org's `^\*+` regexp takes any level, so `* Other\n** 2026\n` gets a second year tree.
   - An unsorted tree picks the exact match, where Org stops at the first heading with a number `>=` the target.
   - The old `:DATE_TREE:` property placement is ignored.

   None of these loses text.
8. **The `file+olp` walk follows `first_child`/`next_sibling`.**
   - `* A\n*** deep\n** B\n` with olp `A/B` is refused (`NoSuchHeading("B")`), but Org's `org-find-olp` searches by level and would find `** B`.
   - Two `** B` under `A` take the first one. Org signals `Heading not unique on level 2: B` there.

   Either way nothing is written to the wrong file. Only the second case could pick a different heading than Emacs.
9. **Plan drift is not recorded.** The Builder's calls still say `file+olp` creates missing levels, and Task 7b's test list still says `olp_creates_levels`. Step 3 asks the report to say where Emacs won, but the commit has no body. The coordinator should record it in the ledger (it tightens the behaviour, so no architect ruling is needed).
10. **An `entry` template without a heading** (e.g. `text only`) is inserted as plain text. Org refuses with `Template is not a valid Org entry or tree`. The plan is silent on this. The panel or Task 9a could refuse it instead.
11. **Small things.**
    - The section comment `// ---- Task 7b: placement (stubs until implemented) ----` is stale.
    - The module doc mentions only prompts and expansion.
    - `title_of` and `find_heading` use `eq_ignore_ascii_case`, so non-ASCII case differs from Emacs's `case-fold-search`.
    - `blank()` uses `str::trim`, so NBSP and U+3000 lines count as blank, where Org's test is `[ \t]*`. This only affects placement, never deletion.

## Fix check (finding 1): APPROVED

`226db36`, `43c949d`: `title_of` now strips leading and trailing `[n/m]`/`[n%]` cookies, with or without spaces, as Org's `org-complex-heading-regexp-format` does; keyword, priority and tags were already excluded. The slicing is at ASCII `[`/`]` only, and the loop strictly shrinks, so there is no panic. The splice code is unchanged, so the pure insert holds. `cargo test -p org-core --test capture`: 27/27 pass.
