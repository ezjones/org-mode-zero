# Review 1: #183, plan 7 Task 6 (a repeating task marked DONE)

Commits `fbfd551..1be88eb` (diff `5094087..HEAD`). Reviewer: Opus.
Bar: blocking = breaks behaviour or tests, can lose or corrupt user text (including panics on odd input), or breaks the plan's safety boundary. Everything else is a minor.

## What was checked

- `cargo test -p org-core`: all pass. `cargo test -p en-app --test todo`: 15/15 pass, including `repeater_message` and `repeat_is_one_undo_step`. The last gate run (`.superpowers/gate/20261122-063317`) has no failures and an empty fs-write grep.
- **Goldens are really Emacs's.** I copied every `*.before.org` and `*.cmd` into a tempdir and re-ran `tools/org-golden-repeat.el` with `/usr/bin/emacs` 30.2, using the same env as `org-golden-repeat.sh`. All 105 output files (`.after.org`, `.message`, `.error`, 51 cases) are byte-identical to the committed ones, with nothing missing and nothing extra.
- **Date math.** It is i64 throughout. The parser caps intervals at 9 digits (≤ 999,999,999) and years at 4. The worst case, `+999999999y`, gives year ≈ 1.0e9, which fits in i32. The `as i32` casts cannot truncate. No case found that overflows or panics in the date math.
- **Edge cases probed** from a scratch crate outside the repo, each splice also re-applied through `Document::edit`:
  - CRLF, BOM, no newline at EOF;
  - a non-ASCII weekday (`土`, `Sam.`) and a non-ASCII title;
  - an indented planning line, a drawer, a logbook;
  - a removed SCHEDULED line, and CLOSED with a removed SCHEDULED;
  - stamps on the heading line and inside a property;
  - adjacent stamps, a leap day with `+1y`, `++1h` from year 0000, huge intervals.

  Only finding 1 panics. `++1m` from Jan 31, where the day overflow compounds, gives `<2026-12-03 Thu ++1m>`, the same as Emacs (verified).
- **Every TODO change goes through `set_todo`.** `EditorEvent::Todo` → `todo_ui::run`, and fast selection → `todo_ui::apply`, both end in `finish`. No caller of `cycle_todo` is left in en-app or en-editor. Every `set_todo`/`next_todo` error in `todo_ui.rs` uses `.text()`.
- **Plan 4 test changes are deliberate and justified.** `repeater_message` (en-app) and `repeater_done_counts_as_done` → `repeater_done_child_goes_back_to_todo` (todo_cookie.rs) carry comments saying so. The `todo_done_repeating_child` list golden now matches Emacs, so its `KNOWN_DIFFS` entry was rightly removed. `no_repeater_unchanged` keeps plan 4's byte-for-byte behaviour.

## Findings

### 1. BLOCKING: an active repeating stamp on the `:LAST_REPEAT:` line panics (`overlapping splices`)

Input:
```
* TODO x
SCHEDULED: <2026-11-14 Sat +1w>
:PROPERTIES:
:LAST_REPEAT: <2026-11-14 Sat +1w>
:END:
```
`set_todo(.., "DONE", ..)` returns two kinds of splices for that line:
- `entry_stamps` includes the stamp in the drawer, so `moves` emits date and weekday splices inside the line;
- `repeat_with` also replaces the whole `:LAST_REPEAT:` line (`e.line`).

The two overlap. `apply_splices` (and `Document::edit`) panic at `ops/splice.rs:111`. In the app that is a crash during `C-c C-t`, and the agenda's `t` will hit it too.

Emacs handles this input. It writes `LAST_REPEAT` before its shift loop, so that stamp is already inactive, is never shifted and is not in the echo. Verified with the driver:
```
* TODO x
SCHEDULED: <2026-11-21 Sat +1w>
:PROPERTIES:
:LAST_REPEAT: [2026-11-21 Sat 14:03]
:END:
- State "DONE"       from "TODO"       [2026-11-21 Sat 14:03]
```
Echo: `Entry repeats: SCHEDULED: <2026-11-21 Sat +1w> `.

**Fix:** leave stamps that lie in the existing `:LAST_REPEAT:` entry's line out of `moves`, for both the op and `repeat_message`. Better still, never emit a stamp edit inside a range that another splice of the same op replaces. Add this input as a golden.

### 2. Minor: a date range whose second half repeats

For `SCHEDULED: <2026-11-14 Sat +1w>--<2026-11-16 Mon +1w>`, Emacs shifts both halves (`--<2026-11-23 Mon +1w>`) and lists both in the echo (verified). We shift only the first half, because `timestamps_in` returns the pair as one `Timestamp`. No text is lost, but the result differs from Org's.

### 3. Minor: a `+0d` stamp next to a repeating one

For `SCHEDULED: <… +1w> DEADLINE: <2026-11-14 Sun +0d>`, Emacs rewrites the `+0d` stamp (the weekday becomes `Sat`) and puts it in the echo (verified). We skip it. `entry_repeats` treating a first `+0d` as no repeat does match Org.

### 4. Minor: `org-log-repeat` is always `time`

`#+STARTUP: nologrepeat`, a `:LOGGING:` property and `org-log-repeat nil` are ignored. With `nologrepeat`, Emacs writes neither the `:PROPERTIES:`/`:LAST_REPEAT:` drawer nor the State line (verified). We add both. This is inside plan scope (the plan fixes `time`), and the user's `~/org` has no `nologrepeat`. Worth a `KNOWN_DIFFS`-style note or a later issue.

### 5. Minor: years past 9999

`<9999-12-31 Fri +1d>` becomes `<10000-01-01 Sat +1d>`, and `+999999999y` gives `<1000002025-…>`. Neither panics. For the first, Emacs writes the same bytes (verified with the driver); the second was not run in Emacs. But our 4-digit-year parser no longer reads the result as a timestamp, so the next DONE leaves it alone.

### 6. Minor: `++` catch-up is a linear loop

Shifts are counted one at a time. `<0000-01-01 Sat 00:00 ++1h>` takes 386 ms in release, and several times that in debug, on the UI thread. Emacs asks `y-or-n-p` after 10 shifts. The loop is bounded (every shift moves forward). For the units that do not overflow (h/d/w), it could compute the count arithmetically.

### 7. Minor: odd time range with `.+Nh`

For `<… 22:00-01:00 .+2h>`, Emacs writes `<2026-11-21 Sat 16:03 .+2h>` and drops the end time. We write `16:03-19:03`, keeping a 3-hour length taken mod 1440. This is odd input and nothing is lost.

### 8. Minor: motion events say DONE for a repeated task

`todo_ui::finish` still passes `to = DONE` to `en_editor::todo_events`. That reports `TodoChanged { from: TODO, to: DONE }`, and the parent-completion computation treats the child as done, while the text says `TODO`. This has no effect on text, but a plan 8 consumer could see a parent marked "all done" that is not. Org runs its hook for DONE too, so the first event is defensible. The parent part is not.

### 9. Minor: where the undo test lives

The plan puts `repeat_is_one_op`'s undo half in en-editor's harness. It lives in en-app's `repeat_is_one_undo_step`. Equivalent coverage.

### 10. Minor: the echo is computed twice

The echo comes from a second `repeat_message` call rather than from `Repeated.message` of the same computation. The inputs are the same, so the two agree; it is just double work. `repeat_message` also swallows `RepeatNeedsHour` (`.ok()`). That is harmless, because `set_todo` already returned that error before.

### 11. Note: no final newline after the log line

When the log entry lands at EOF after a closing `:END:\n` (`existing_last_repeat`, `closed_present`), the inserted line has no final newline. This is exactly Emacs's output (goldens), and no byte is removed. No action.

## Verdict

**CHANGES REQUIRED.** One blocking finding (1): a panic on an active repeating stamp in `:LAST_REPEAT:`. The fix is narrow, with a golden. Findings 2 to 11 are minors for the ledger.
