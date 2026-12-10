# Review: #161 Plan 6 Task 5b (timestamps), review 1

Scope: `git diff 49b5608 HEAD` (d0bd2b6, 5ff03fb): `crates/org-core/src/timestamp.rs`, `tests/timestamp.rs`, `tests/date_golden.rs`, `lib.rs`.

Bar: blocking = breaks behaviour, tests, or the safety boundary (text never lost or damaged, splices stay in the line range, line endings and BOM kept, no panic on odd input). Everything else is minor.

Verdict: CHANGES REQUIRED

## What I checked

- `cargo test -p org-core --test timestamp --test date_golden` passes. All 76 `shift:*` goldens are enabled and compared (bytes and point), and `KNOWN_DIFFS` is empty.
- No day clamping is backed by goldens: `shift-month-up-clamp-day` (01-31 +1 month gives 03-03), `shift-month-down-clamp-day` (03-31 -1 month gives 03-03) and `shift-feb29-year-up` (2028-02-29 +1 year gives 2029-03-01). The test name `change_month_clamps_day` is misleading, but the test asserts what Emacs does.
- Leaving `++` and `.+` repeaters and the `h` unit alone matches Org's `org-modify-ts-extra` regex (`reference/org-mode/lisp/org.el:15641`), which accepts only ` +\+N[dmwy]` and ` +-N[dmwy]`.
- Probes from a scratch crate outside the repo:
  - Year, month, day and hour with `delta` of `i32::MAX` or `i32::MIN` give `Err(BadDate)` and do not panic.
  - Years 0000 and 9999 at the edges give `BadDate`.
  - The repeater value clamps at 999,999,999, and a 10-digit value is rejected by the parser.
  - Empty text, a caret at or past EOF, an unterminated stamp and a CRLF line end are all handled.
  - The BOM is untouched.
  - A line of 100k `[` returns quickly.
- Splices stay inside the stamp and never insert a newline (property test `splices_stay_inside_the_stamp`).

## Findings

1. **BLOCKING: `shift_day` panics (usize underflow) when a splice before the caret shrinks.** The cause is `timestamp.rs:465`: `s.insert.len() - (s.to - s.from)`. A weekday name longer than 3 bytes is replaced by a 3-byte English name. Such names are real: a long name (`Saturday`), or a name Org writes under a non-English locale (`sam.`, `Сб`). In debug builds and tests this panics ("attempt to subtract with overflow"). In release it wraps and gives the right result only by accident.
   - Repro: `shift_day("<2026-11-21 Saturday 10:00>", 23, 1)`. The same panic occurs for `"<2026-11-21 Сб 10:00>"` at offset 20 and `"<2026-11-21 sam. 10:00>"` at offset 18.
   - Fix: use `crate::ops::map_offset(&splices, offset)` (or `isize` arithmetic).
   - Test: add a long or multibyte weekday name to the `random_stamp` generator.
2. **BLOCKING: `timestamp_at` panics when the offset is not on a char boundary.** The cause is `timestamp.rs:263-264`, which slices `text[..offset]` and `text[offset..]`. This includes an offset inside the BOM (1 or 2).
   - Repro: `change_field("é <2026-11-21 Sat>", 1, 1)` panics with "byte index 1 is not a char boundary". `change_field` and `shift_day` both go through this.
   - Fix: floor the offset to a char boundary and clamp it to at least `bom_len`, as `context_at` does.
   - Test: the property test currently skips such offsets with `if !text.is_char_boundary(at) { continue; }`. Make it assert a clean result, either `Err` or a mapped caret.
3. Minor: changing the start minute when the end minute is not a multiple of 5 differs from Org. `org-timestamp-change` calls `org-modify-ts-extra extra 5 n dm` (org.el:15533-15546), which rounds the end minute by `dm` too. Ours shifts the end by the start's actual delta.
   - `<.. 10:03-11:32>` S-up: Org gives `10:05-11:35`, ours gives `10:05-11:34`.
   - S-down: Org gives `10:00-11:30`, ours gives `10:00-11:29`.
   - No golden covers this. Add a golden case and match Org, or record it in `KNOWN_DIFFS`.
4. Minor: some repeater and warning cases are changed here where Org changes nothing (by the regex at org.el:15641). No golden covers them; add goldens or match Org.
   - A repeater after a warning: `<.. -3w +1y>` with the caret on `+1y`.
   - A `--N` warning: `<.. --3w>`.
5. Minor: the start-minute step loop (`timestamp.rs:354`) is O(|delta|). `change_field(.., i32::MAX)` on a minute spins about 2^31 times. The UI passes ±1, but a closed form is cheap.
6. Minor: two forms Org handles are refused with "Not on a timestamp" (a safe refusal, but a functionality gap):
   - Habit repeaters `.+2d/4d`, which Org's `extra` regex keeps.
   - Two spaces inside a stamp (`<2026-11-21  Sat>`): the caret on the extra space is on no field.
7. Minor: `date_golden.rs` treats any `Err` as matching any `Err`, so message text is not compared. That is fine for `shift`; tighten it before 5c-1's `DateError` messages.
8. Minor, docs:
   - The doc comment above `UNITS` ("Field order is text order...") belongs to `locate` or `fields`.
   - The `compute` doc says "`None` when the change has no effect", but it returns `Result`.
   - Consider renaming `change_month_clamps_day` to say it overflows.
9. Minor, for Task 10a: Org echoes "Timestamp is now (in)active" on the bracket toggle. `change_field` returns no message for the editor to show.

## Fix check (8c194a0, e41d4a2)

Verdict: CHANGES REQUIRED

1. **Finding 1 is partly fixed.** The `isize` sum removes the underflow panic. The caret is still wrong when it sits *inside* a weekday name longer than `Sun`: only splices with `s.to <= offset` are counted, so the caret keeps its old offset in shorter text.
   - `shift_day("<2026-11-21 Saturday>", 19, 1)` gives text of 16 bytes with the caret at 19, past EOF.
   - `"<2026-11-21 Суббота>"` at 24 gives a caret past EOF.
   - `"<2026-11-21 Суббота>日日日日"` at 24 gives caret 24, inside `日`, not a char boundary.
   - Fix: `crate::ops::map_offset(&splices, offset)`, which puts the caret at the field start when a splice covers it; or clamp it into the new field as `change_field` does.
   - Test: `long_day_name_does_not_underflow` uses offset 23, which is past the name, so it misses this case. Add a caret inside a long and a multibyte name, and assert `caret <= len && is_char_boundary`.
2. **Finding 2 is fixed.** `norm_offset` clamps the offset into the text, past the BOM and down to a char boundary in `timestamp_at`, `change_field` and `shift_day`. The property test no longer skips offsets that are not on a char boundary, and the new test covers offsets inside `é` and inside the BOM.
- **Second fix check (21779e5, 3d8470f): finding 1 is fixed.** A caret inside a replaced range is clamped to the end of its replacement and onto a char boundary. The new tests cover the `Saturday` and `Суббота>日日日日` cases, including a sweep over every offset, and they pass. Verdict: APPROVED.
