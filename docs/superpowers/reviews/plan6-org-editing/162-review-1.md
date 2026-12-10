# Review: #162, Plan 6 Task 5c-1 (typed dates, inserting a timestamp), review 1

Diff: `git diff 1eaf017..HEAD` (`crates/org-core/src/date.rs`, `lib.rs`, `timestamp.rs` visibility only,
`tests/date.rs`, `tests/date_golden.rs`). `cargo test -p org-core --test date --test date_golden` passes (9 + 1).
I probed with a scratch crate outside the repo (`/tmp/probe162`) and compared against Emacs 30.2 batch
(`org-read-date-analyze` with the goldens' fixed now, `LC_ALL=C TZ=UTC`).

Bar: blocking = breaks behaviour or tests, or the safety boundary (splices outside the insert/replaced range,
text loss, panics on odd input, char boundaries, BOM, CRLF, caret before the BOM or between CR and LF, or
the no-dependency rule).

## Blocking

1. **`parse_date` panics on a non-ASCII character right after a short-ISO or American date.**
   `short_iso` (date.rs:434-441) and `american` (date.rs:554-558) accept any byte that is not `-`, `/` or a digit
   as Org's group 5 and take it as one byte (`de2 + 1` / `end + 1`). When that byte starts a multi-byte char,
   `ans[g5s..g5e]` (773) / `ans[end..g5e]` (791) and `splice_str` (774, 792) slice inside the char and panic.
   Repro: `"12-1é"`, `"2026-12-01é"`, `"12/1é"`, `"12/1/26é"`, and `"12-1\u{3000}"` (the full-width space a
   Japanese IME types). Emacs 30.2 returns 2026-12-01 for all five. This input comes straight from the
   date prompt (Task 11), so a typo crashes the app. Fix: make group 5 one whole char (`de2 + len_utf8`), or
   leave the char where it is and end the replaced range at `de2`. Add these inputs to
   `bad_input_is_a_message_not_a_panic`.
2. **Integer overflow in the weekday-relative branch** (date.rs:893-904). For the one count
   `n = 1317624576693539402` (that is `i64::MAX / 7 + 1`), `(n - 1) * 7` is exactly `i64::MAX` and the
   `checked_mul` passes. Then `d += ...` overflows (`"+1317624576693539402fri"`: "attempt to add with
   overflow"), and for `-` the result reaches `i64::MIN`, so `n.abs()` panics
   (`"-1317624576693539402fri"`: "attempt to negate with overflow"). Debug builds and tests panic. Release
   builds wrap and give a garbage date. The input is contrived, but it is a panic on user input. Fix: use
   `checked_add` for the `d +=` and `unsigned_abs()` (or the checked sum) for the guard.

## Minor (ledger)

3. **Caret between the `--` of a date range.** `insert_timestamp` at byte 19 of
   `x <2026-11-21 Sat>--<2026-11-23 Mon> y` inserts a new stamp between the dashes, giving
   `<a>-<new>-<b>`, so the range syntax is broken (no bytes lost). Org's `org-time-stamp` does
   `skip-chars-forward "-"` and replaces the second stamp: `x <2026-11-21 Sat>--<2026-11-22 Sun> y`,
   point 36 (checked in Emacs 30.2). Worth matching, or at least a golden case.
4. **Upper-case relative units.** Org's match is case-folded but its unit `cond` is not: `+1W`, `+1M`,
   `+1Y`, `+2H` and `+1D` all come out as +n days in Emacs 30.2 (2026-11-22). Ours drops the shift and
   returns today (`what` keeps the capital and hits `_ => {}`). This is rare and Org's own result is odd,
   so either match it or list it as a known difference.
5. **Huge day offsets wrap the i32 year silently.** The `n.abs() > 1e12` guard lets through day counts
   whose year does not fit in an `i32`. `civil_from_days` then casts with `as i32`, so `+999999999999d`
   inserts `<-1557058263-11-16 Sat>` and `-999999999999d` gives a positive year. `+5000000000d` gives an
   8-digit year, which `timestamp_at` then probably does not parse. No panic and no text loss. Suggest
   refusing with `Invalid date:` when the final year is outside about 1..=9999.
6. **Panic coverage.** `bad_input_is_a_message_not_a_panic` tries 3 inputs. A property test over random
   strings built from the patterns' alphabet plus non-ASCII chars and huge digit runs would have caught
   1 and 2.
7. date.rs:550, the "unreachable duplicate guard" push repeats `(de + 2, ..)`, which the loop above
   already produced (`ye >= de + 2` whenever `dig(b, de + 1)` holds). It does no harm but is dead code;
   drop it or explain it.
8. (Known, accepted) End times are canonicalised to `HH:MM`, where Org inserts the raw text. This is a
   product call.

## Checked and fine

- Splices: one splice, either zero-width at the caret or exactly `t.range` of the single stamp under the
  caret. A range replaces only one side. Bytes outside the range are untouched (property test
  `insert_changes_only_the_insert_or_replaced_range`).
- BOM: `norm_offset` puts the caret after the BOM, and the insert lands at 3. CRLF: a caret between CR and
  LF moves to before the CR, so the insert and the caret sit before `\r`. No newline is added. Empty doc
  and offset past EOF are clamped.
- Stamp edges: a caret on `<`, inside, on `>` and just after `>` edits the stamp, as Org's inclusive
  `org-at-timestamp-p 'lax` does. Repeater and warning are kept as their raw text, and the caret ends
  before the closing bracket (as Org's `(goto-char (1- (point)))`). Without them the caret goes after
  the stamp.
- Active/inactive: the bracket follows the command, not the old stamp (`ins-inactive-on-active-stamp`,
  `ins-on-inactive-stamp` goldens).
- The `parse_date` logic follows `org-read-date-analyze` (relative incl. `++` from the default stamp,
  ISO week, short ISO with kill-year, dotted, American, am/pm, `14h30`, durations, time range, future
  preference for day and month, weekday fix-up, `<100` year, 1970..2037 clamp). Spot checks against
  Emacs agree: `25:00`, `2026-12-01T10:00 ` (trailing blank gives today), `w1-7`,
  `1/1/99999999999999999999`, `10:00-11:00é`.
- org-core still has no dependencies. Every number goes through the saturating `num`, and
  `encode_days` and the hour total use checked arithmetic.

**Verdict: CHANGES REQUIRED** (findings 1 and 2. Both fixes are local, and 1 is the one that matters in
practice.)

## Fix check (commits 5eb17b4 tests, 47ec0d0 fix)

1. **Fixed.** `short_iso` and `american` now take group 5 as one whole char: `de2 + char_len(b[de2])` and
   `end + char_len(b[end])`. Both positions follow ASCII digits, so they are always the start of a char.
   The re-appended `\5` text is the whole char, as in Org's replacement. `non_ascii_after_a_short_date_is_not_a_panic`
   asserts 2026-12-01 for all five repros, the date Emacs 30.2 gives.
2. **Fixed.** The weekday shift is now `checked_mul` followed by `checked_add`, and the guard uses
   `unsigned_abs()`. Both repros return `Invalid date:` (`weekday_relative_overflow_is_an_error`).
   No other unchecked step is reachable with an `n` of that size.
- No regressions: `date` (12 tests) and `date_golden` pass. The new `odd_inputs_never_panic` runs
  20,000 random strings mixing non-ASCII and huge digit runs through `parse_date` without a panic.

**Verdict: APPROVED**
