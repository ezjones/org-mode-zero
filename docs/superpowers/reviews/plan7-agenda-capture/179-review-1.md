# Plan 7 Task 2 review 1 (issue 179)

Range: `622c4a7..82fabb8` (commits `1dc70fe`, `82fabb8`). Reviewer: Opus.

**Verdict: APPROVED** (no blocking findings; minors below are ledgered).

## What was checked

- Plan Task 2, Shared interfaces (org-index), Global Constraints; architect-1 finding 6 (and Q14: per-file
  snapshot built on the background executor).
- `cargo test -p org-index`: all pass (the `index_time_budget` test is `#[ignore]`, picked up by `gate.sh --full`'s
  `--ignored` stage). Latest quick gate log (`.superpowers/gate/20261122-053117`): 161 test results ok, no failures,
  fs-write grep clean.
- Scratch fuzz (outside the repo, deleted afterwards): 200,000 random documents built from multibyte text (`é`, `日本`),
  CRLF, BOM, malformed and impossible stamps (`<2026-02-30 ...>`, `<2026-1é`, `<2026-11-22 Sun 1é`), ranges, sexp
  stamps, planning lines, blocks and drawers, through `file_entry(.., true/false)` and `SourceFile::from_entry`. No panic;
  every plain stamp offset points at a `<` in the document.
- CRLF: planning, title and body stamps and `#+CATEGORY:` are all found in a CRLF file.

## Safety boundary

- No new writer: the only write-side change is the `"plain_stamps"` field in `cache.rs`'s header (app data).
- Cache never trusted across a mismatch: `load` rejects a different `version`, a missing or different `plain_stamps`
  and a different root; `VERSION` is 3. `old_cache_rebuilt` and `plain_stamps_toggle_rebuilds` (both directions)
  cover it. `refresh_stale`/`update_file` pass `self.plain_stamps`.
- Off the UI thread: `start_index` builds `AgendaSource` in the same background task as the index; the buffer refresh,
  the closed-file refresh (`saving.rs`) and the outline-move refresh (`outline_move.rs`) build the `SourceFile` with
  `file_entry` in `entry_with_source` on `background_spawn`; the main thread swaps it in.
- Snapshot follows the index: every `set_entry` site (`saving.rs` `entry_landed`, `outline_move.rs`
  `closed_entry_landed`, `file_move.rs` `retarget_index`) updates `self.agenda` next to it, after the ticket/version
  early returns; a root change resets it; a setting or TODO-defaults change re-indexes and replaces it. The watcher does
  not touch the index for closed files (pre-existing), so the agenda matches the index there too.
- Section scan: slices start at headline/planning boundaries and at a `<` byte, so they are char boundaries; the
  byte-scan path and the `timestamps_in` path agree except for closed src/example blocks (only reachable with a `#+`
  line, which forces `timestamps_in`).
- Inherited tags: `#+FILETAGS`, then ancestors outermost first, then own, first occurrence kept; the stack pops on
  `level >= h.level`, so the plan-1 non-sibling case (`* A / *** deep / ** mid`) gives `mid` only `A`'s tags.

## Minor findings (ledger, not blocking)

1. **BOM hides `#+CATEGORY:` on line 1.** `category_of` (`entry.rs`) uses `trim_start()`, which does not drop U+FEFF,
   so `"\u{feff}#+CATEGORY: home\n* a\n"` gives category `n` (the file stem). org-core reads `#+FILETAGS` and
   `#+TODO` past the BOM in the same file, and CLAUDE.md says the first line starts after the BOM. A one-line fix
   (strip a leading `\u{feff}` from `pre`) plus a test; recommended before Task 3 shows categories.
2. **Category rules are narrower than Org's.** Only preamble `#+CATEGORY:` lines are read; Org applies a later
   `#+CATEGORY:` to the entries after it, and a heading's (inherited) `:CATEGORY:` property overrides per entry.
   `SourceHeading` has no per-heading category. Task 4's goldens should decide; note it in the Task 3 brief.
3. **`retarget_index` builds a `SourceFile` on the UI thread** (`with_file`, O(headings) of the moved file) and clones
   the file map twice (`without` then `with_file`). One-off per rename, so acceptable; reusing the old `Arc`'s
   headings with a new `rel` would make it O(files) only.
4. **Every swap clones the whole `BTreeMap`** (`with_source_file`/`without`: O(files) `PathBuf` clones on the UI thread
   per 2 s refresh). Small next to `set_entry`'s existing `rebuild_ids` (O(all headings)); `Arc::make_mut` would skip
   the clone when no agenda task holds the snapshot.
5. **Doc comment moved.** In `workspace.rs` the `defaults()` comment ("The `Defaults` of the TODO settings...") now sits
   above `plain_stamps()`, so `plain_stamps` carries both comments and `defaults` has none.
6. **Budget margin.** `docs/perf.md` shows a median ratio of 1.05, but runs 1 and 4 are 1.10 and 1.11. The default
   stays `true` on the median, as the report says; Task 4/`gate.sh --full` on the real corpus should re-check.
7. **`IxStamp::to_timestamp` is lossy by design** (empty ranges at `offset`, no `/upto`, no `fields`); documented. Task 3
   must not use its ranges for edits (a state change re-reads the file anyway, per plan).
