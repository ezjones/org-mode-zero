# Review 1: #403 file excerpt in the index

Diff: `cee47fd..a376212` (branch `loop/sidebar-cards`). Requirements: issue #403 and the spec's
"Excerpt (org-index)" bullet (`docs/superpowers/specs/2026-12-01-sidebar-cards-design.md`). Bar: blocking =
breaks behaviour, tests, or the safety boundary (indexing never writes or changes user files).

## Verdict: APPROVED

No blocking findings. Minors below are ledgered, not required.

## What was checked

- **Safety boundary.** `excerpt.rs` is a pure function over `&str` and the `Outline`. No new writer is
  added. `cache.rs` changes only `VERSION`, and the gate's fs-write grep set is unchanged.
- **Panics.** Every `text[pos..]` slice starts at a line start: 0, the BOM length, or the byte after a `\n`.
  `t.get(..8)` and `t.get(..6)` guard the `#+begin_` and `#+end_` prefixes before `t[8..]` and `t[6..]`.
  `r[..c]` uses `find(':')`. `text[h.title]` is the same range `HeadingEntry.title` already slices.
  `line_bounds` matches `scan_headlines` exactly (one `\r` before `\n`), and `parse_outline` scans
  `0..len` with the BOM skipped. Every headline's `line_start` is therefore a line start the loop
  visits, and `next_h`/`limit` stay in step. Drawer and block lookaheads stop before `limit` (the next
  headline), so a jump never skips a headline.
- **Termination.** `next > pos` on every path: `line_bounds` always advances, and a drawer jump lands
  after its close line, which is past `pos`.
- **Edge inputs,** run in a scratch harness outside the repo (now removed), all without panic:
  - Empty text, BOM only, `\r`, `\r\n` and lone-`\r` lines.
  - `*`, `* `, `* TODO`, `* COMMENT x`.
  - Unclosed `#+begin_x` or `:D:` at EOF without a newline.
  - Multibyte text right after `#+` (`#+bé`), `#+begin_é`, `:é:` drawers.
  - A block or drawer crossing a headline (kept as text, per CLAUDE.md).
  - NBSP and U+3000 runs (collapsed).
  - BOM + CRLF heading with TODO, priority, tags and planning (gives `T body`).
- **Time.** The excerpt stops reading once 240 chars are in. Otherwise it is linear, apart from a bounded
  constant factor (finding 1). Each failed drawer lookahead is made once per section. A failed block
  lookahead is cached per name for the section. A closed block is scanned once and walked once.
  `file_entry` on 1M-line hostile files, before vs after (release, best of 3):
  - 4 MB blank lines: 140 → 192 ms.
  - 1M empty headlines: 512 → 527 ms.
  - Closed blank blocks: 82 → 127 ms.
  - Closed drawers: 113 → 166 ms.
  - Unclosed drawer, then 4M blank lines: 108 → 185 ms.
  - Unique unclosed block names, 15 MB: 68 → 473 ms (finding 1).
- **Content vs spec.** Left out: `#+KEY:` lines, drawers closed before the next headline, the planning
  line, `#`/`# ` comments, matched block delimiters and `|-` rules. Headings contribute only `h.title`
  (no stars, keyword, priority, COMMENT or tags). Whitespace runs collapse via `split_whitespace`. The cut
  counts chars, so it always lands on a char boundary; a trailing space is trimmed.
- **Cache rebuild.** `VERSION` 5 → 6. A v5 file is also rejected because `excerpt` has no
  `#[serde(default)]`, so it fails to deserialize. `cache.rs::load` is the only place that deserializes a
  `FileEntry`, so there is no other persisted copy to migrate. The new test `cache_v5_discarded` covers
  it. The other `file_entry` caller (`en-app/src/workspace.rs` `entry_with_source`) runs on the
  background executor.
- **Tests.** Three tests, per the issue:
  - `excerpt_keeps_prose_and_drops_markup` covers keywords, drawers, planning, comments, a block,
    table rules and an unclosed drawer, in LF and in BOM + CRLF.
  - `excerpt_cut_at_240_chars` uses multibyte text, in body lines and in a heading.
  - `cache_v5_discarded`.

## Findings (all minor)

1. **Unique unclosed block names rescan their section.** Each `#+begin_<new name>` with no close scans to
   the next headline. The per-name cache doesn't help when every name differs. The cost is bounded: each
   such line is kept and adds at least 10 chars, so there are at most about 24 rescans before the excerpt
   is full. Measured on a contrived 15 MB file with no headlines: `file_entry` went from 68 to 473 ms.
   Normal files fill the excerpt within a few lines. A single "block lookahead failed in this section"
   flag, or a cap on lookaheads, would remove it.
2. **Block contents are kept verbatim, whatever the block type.**
   - `#+begin_comment` bodies, which are commented-out text, show on the card.
   - `#`-comment and `#+KEY:` lines inside any block are kept.
   - Dynamic blocks (`#+BEGIN: clocktable`) keep their table rows.

   The spec names only comment *lines*, so this matches it. Dropping comment-block bodies is a possible
   follow-up.
3. **Inline markup stays raw.** Links (`[[target][desc]]`), emphasis markers and timestamps in body text
   reach the excerpt as written. The spec doesn't ask for more, but the field doc says "without Org
   markup". Reword the doc, or note it for the cards UI task.
4. **The field doc says "The first 240 chars".** It is "at most 240 chars": the excerpt is shorter when
   the file is, and it drops a trailing space at the cut.
5. **Trivial edges pass through as text:**
   - A stray `#+end_x` with no begin.
   - `#+CAPTION[a b]: c`: the space in the optional value fails the keyword test.
   - Non-ASCII block names, because the case folding is ASCII-only.
   - A mid-file U+FEFF, which `split_whitespace` doesn't treat as whitespace.
   - An unmatched `:END:` line.
6. **Not verified here:** the `gate.sh --full` corpus and index-time budgets. They were out of scope for
   this review and are left to the branch's last task.
