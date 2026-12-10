# Review 1: #178 (plan 7 Task 1, timestamps and planning)

Commits: `d9fd9b3` (tests), `2163fe1` (impl). Files: `crates/org-core/src/timestamp.rs`, `crates/org-core/tests/timestamp7.rs`.
Bar: blocking = breaks behaviour, tests or the plan's safety boundary; everything else is a minor.

**Verdict: APPROVED** (no blocking findings; 9 minors below).

## What was checked

- **Panics on external bytes.** I ran a scratch crate outside the repo (now deleted) through 300,000 random strings. Their pieces were brackets, `--`, `+`, `++`, `.+`, `/`, digits, units, `Sáb`, `é`, `日`, CRLF, a BOM, `%%(`, src and example begin/end lines, headlines and planning keywords. It called `parse_timestamp` at every char boundary, `timestamps_in` with `from = 7`, and `planning_of` on every heading. Result: 0 panics. Every range fell on char boundaries and started at a bracket. Unclosed stamps, `--` at EOF, `--<` and `--<bad>` all give the single first stamp.
- **Org semantics.**
  - Repeater kinds map correctly: `+` is Cumulate, `++` (`'c'`) is CatchUp, `.+` (`'r'`) is Restart.
  - `--3d` sets `first_only`.
  - The `/3d` limit is parsed for `+`, `++` and `.+`. `+1d/3` is rejected.
  - Months clamp to the month's last day: Jan 31 + 1m = Feb 28, Jan 31 + 13m = 2027-02-28, 2024-02-29 + 1y = 2025-02-28. `+25h` adds one day.
  - Weekday is 0 = Monday, matching `weekday()`.
  - `Date`'s derived `Ord` puts year, then month, then day, which is the right order.
- **planning_of.** It works in any keyword order and with any keyword missing. `SCHEDULED:<…>` with no space is accepted. A malformed first `DEADLINE:` stamp falls through to a later valid one. Offsets are exact after a BOM and with CRLF line ends. An out-of-range `idx` returns `Planning::default()`.
- **Plan 6 regression from accepting `/3d` in `parse_at`.**
  - Before this change, habit stamps were not stamps at all.
  - `change_field` splices only fields: `+1d/3d` keeps `/3d` on a date, day or repeater-value change (checked by running it).
  - `insert_timestamp` keeps the old repeater and warning as raw text from their ranges, which now include `/3d`.
  - `ask_date` passes a default stamp only for `Insert`.
  - No plan 6 writer re-emits a stamp with `format()`.
- **Tests.** `cargo test -p org-core` passes in full.

## Findings (all minor)

1. **`timestamps_in`: an unclosed block swallows text across headlines.**
   - `open` stays set until a matching `#+end_<kind>`. That breaks CLAUDE.md's rule: "Blocks … match only when closed before the next headline or EOF".
   - Example: `* A\n#+begin_src\n<2026-01-01 Thu>\n* B\n#+begin_src\nx\n#+end_src\n<2026-01-02 Fri>\n` returns only Jan 2. Jan 1 is lost.
   - This is latent today: Task 2 calls it per section ("section bytes").
   - Fix: clear `open` on a headline line, or document "one section at a time" on the function.
   - `list.rs::mark_opaque` already does this the plan 6 way.
2. **`#+begin_src<TAB>lang` is not recognised as a block.** Only `" "` is accepted after the keyword; Org's regexp allows `[ \t]`. Stamps inside such a block are collected.
3. **Stamps on comment lines (`# <…>`) are collected.**
   - Org's `org-agenda-skip` skips comment lines.
   - It skips `src` blocks only, not `example`. Skipping `example` is the plan's choice, so it stays.
   - Leave both to Task 4's goldens.
4. **A date range drops the end stamp's time.**
   - `<… 10:00>--<… Mon 12:00>` gives `end_date` but no end time.
   - The Shared interfaces have no field for it either, and Task 3 may want it for the last day's row.
   - An invalid end stamp (`--<2026-02-30 Mon>`) silently gives a single stamp, which is acceptable.
5. **Names differ from the Shared interfaces (allowed by ruling 12).**
   - The plan has `date: Date`, `repeater: Option<Repeater>` and `warning: Option<Warning>`.
   - The code keeps plan 6's tuple fields under those names and adds `ymd()`, `repeat` and `warn`.
   - The test file is `tests/timestamp7.rs`, not `tests/timestamp.rs` (plan 6 owns that one).
   - Task 1 asks for "maps the names in its report", but the commits do not do it. Record the mapping in the ledger so Tasks 2, 3 and 6 (`IxStamp::from`, `repeat_done`) use `repeat`, `warn` and `ymd()`.
6. **The typed fields and the tuple fields can disagree.**
   - `Timestamp::format()` drops the `/3d` limit and writes `-` for `--`.
   - `date.rs::repeater_text` drops `/3d` too; it is used only when no old stamp is kept.
   - The typed `repeat`/`warn` are computed once at parse and go stale if the tuple fields are changed.
   - No current writer is affected. Task 6 (`repeat_done`) must shift stamps by field splices, not by `format()`, or it loses a habit's limit and a `--`.
7. **Plan 6 behaviour change at the `/3d` part (an improvement on the whole).**
   - Habit stamps are now found by S-arrows and `C-c .`. Before, `C-c .` would insert a new stamp inside them.
   - With the caret on the `3d` limit, a change gives `NotOnTimestamp`.
   - With the caret on `/`, the repeater unit steps: `+1d/3d` becomes `+1w/3d`. That is an odd habit; Org's handling here is unchecked.
8. **`timestamps_in` cost.**
   - Each byte does a linear search through all skip ranges, so the cost is O(bytes × blocks).
   - Each line allocates 1 to 3 strings (`to_ascii_lowercase`, `format!`).
   - This is fine per section. It gets close to quadratic if Task 2 or a later caller ever passes a whole large file (journal size). Keep a cursor into the sorted `skips`, and compare without allocating (`eq_ignore_ascii_case`).
9. **`Date::add_days(i64)` can overflow.** It is public, and an extreme `n` overflows the `i64` add (a panic in debug builds). External bytes cannot reach it: digits are capped at 9 and the year at 4 digits. Note only.
