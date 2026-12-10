# Review: #164, Plan 6 Task 5d (heading priorities), review 1

Diff: `git diff dcd2581..HEAD` (commits 7864d5e test, bb5f1d4 feat). New: `crates/org-core/src/priority.rs`,
`crates/org-core/tests/priority.rs`. Changed: `settings.rs` (priority range in `Defaults` and `FileSettings`,
`#+PRIORITIES:` parse), `ops/splice.rs` (`OpError::NoPriority`), `planning.rs` (`tight` made `pub(crate)`),
`lib.rs`, `tests/date_golden.rs` (enables `priority*`, adds `no_date_case_skipped`, 3 `KNOWN_DIFFS`),
`en-app/src/settings.rs` (`..Defaults::default()`).

Bar: blocking = breaks behaviour or tests, loses or damages user text (char-boundary panics, splices outside the
heading line, CRLF/BOM damage), or breaks the plan's safety boundary. Everything else is a minor.

## How I checked

- I read `priority.rs` against Org 9.7's `org-priority` and `org--align-tags-here`, and against the plan 1
  heading scanner (`scan.rs` `parse_headline`, `is_priority`).
- `cargo test -p org-core`: all pass (`-D warnings`). The plan's test names are all there; the test commit comes
  before the feature commit.
- I checked the 23 `prio-*` goldens by hand.
- **Emacs probes.** I ran 13 extra cases through Emacs 30.2 `--batch -Q` from a scratch script in `/tmp/rv164`,
  with `last-command` bound to something other than `org-priority` (a real first press). I also ran our ops on the
  same inputs from a scratch test file, which I then deleted. Nothing was added to the repo.
- Safety: every splice comes from `tight(ls, line, new_line)` over `[line_start, line_end minus \r)`. The splices
  stay on the heading line, the CR and the newline are never touched, the BOM sits before `line_start`, and the
  edits are whole-`char` string ops. The fuzz test covers BOM, CRLF, multibyte text, tabs and bad cookies, and
  asserts char boundaries and that the bytes outside the line are unchanged. No `usize` underflow: `col >= w + 1`
  and `t.start >= at + del`.

## Findings

### Blocking

1. **A heading with `COMMENT` and no keyword piles up cookies.** `apply` inserts a new cookie at `h.title.start`.
   The scanner's title starts after `COMMENT`, so the cookie lands after it: `* COMMENT x` becomes
   `* COMMENT [#B] x`. The scanner reads a priority only *before* `COMMENT` (`parse_headline` order: keyword,
   priority, COMMENT), so the next press sees no cookie and inserts another one. Measured over three `S-up`
   presses: `* COMMENT [#B] x`, then `* COMMENT [#B] [#B] x`, then `* COMMENT [#B] [#B] [#B] x`. That is junk
   added to user text on every press, and the cycle never works on such a heading (`C-c , SPC` then says
   `No priority cookie found in line`). Emacs 30.2 gives `* [#B] COMMENT x` (probe). With a keyword it is
   right (`* TODO [#B] COMMENT x`).
   - Fix: with no keyword, insert at the first word after the stars and their blanks (where `COMMENT` starts when
     `h.commented`), not at `title.start`. Add a test (`comment_heading_cookie_before_comment`), and run the three
     presses.
   - Same root cause, an exotic case to close at the same time: `parse_priorities` accepts any one-char words, but
     `is_priority` reads only `[A-Z0-9]`. With `#+PRIORITIES: A é C` the range is `A`..`é`, so `S-↓` from `[#Z]`
     writes `[#[]`, which the scanner cannot read back, and the next press inserts a second cookie. Fix:
     `parse_priorities` rejects any character `is_priority` would not accept (ASCII uppercase or digit).
     Lowercase ranges are already refused by `in_range`, so they do no damage.
   - Make it provable: in `fuzz_only_heading_line_is_touched_and_never_panics`, after each `Ok` from a set or step
     that is not a removal, re-parse the output and assert that the heading's `priority` is `Some` with the
     letter written. That would have caught both cases; the fuzz has `COMMENT` among its pieces but checks only
     splice bounds.

### Minor (ledger; none blocks)

2. **The caret is the heading's line start, and the goldens never test it.** `run_prio` ignores `r.caret` and maps
   the case's caret through the splices itself. Every golden but `prio-from-body` has the caret at col 0, so the
   check is weak.
   - Org keeps point (`save-excursion`). A probe of `* Task :a:` with the caret at col 3 under `S-up` gives Emacs
     point 8 (still in `Task`). Mapping our splices gives 2: `tight` merges the cookie insert and the new tag gap
     into one splice, `2..6 -> "[#B] Task<spaces>"`, which spans the title.
   - `caret = line start` is a valid offset, so this is not blocking. The plan's signature has no offset, so the
     op cannot know the caret.
   - Carry-forward to Task 10a: the editor keeps its own caret mapped through the splices, never `r.caret`.
     Better still, `apply` emits two splices (the cookie, then the tag gap) so the title bytes are not part of a
     splice and the mapping lands where Org's does. Add a golden with a mid-title caret.
3. **The three `KNOWN_DIFFS` are a golden-driver artifact, not a product call.** In batch, `last-command` and
   `this-command` are both nil, so `org-priority` takes its "repeated command" branch. With `last-command` bound
   to another command, Emacs gives `* TODO [#B] Task` for a first press from none (probe), the same as ours.
   - Recommend binding `last-command` in `tools/org-golden-date.el` and regenerating, which drops all three
     entries.
   - Then add explicit repeat cases. The repeat branch itself is a real gap. In Org, repeated `S-↑` cycles
     B, A, none, C; ours cycles B, A, none, B. The pure interface cannot express it, and the plan's "wrapping as
     Org does" is only half met.
   - The fourth assertion of `up_at_highest_wraps_like_org` (none after a wrap gives `B`) is not Org's cycle,
     although the test name says it is.
   - Ledger for Task 10a (a `repeat: bool` the editor can supply from its last command id) or for the user.
4. **Error text is never compared.** `(Err(_), Err(_)) => true` is inherited from 5a. Org's text uses backquote
   and apostrophe, ``Priority must be between `A' and `C'``, not the plan's `'A'`. Carry-forward to 10b, which
   formats `NoSuchPriority`: copy the golden's form.
5. **Tag alignment is approximate.** `width` counts a tab as 8 columns, not to the next tab stop: `* Ta\tsk\t:a:`
   gets 55 spaces where Emacs gives 56. The wide-character ranges are a partial copy of what Task 6b-1 will
   hand-write. Re-alignment to column 77 itself is right: Org's `org-priority` ends with `org-align-tags`, and the
   `prio-keyword-tags`, `prio-set-keyword-tags` and `prio-space-remove` goldens agree byte for byte. Use 6b-1's
   display-width table (one table) when it lands.
6. **`#+PRIORITIES:` is stricter than Org's.** Org takes the first character of each of the first three words and
   ignores the rest, with no order check: `A E C D` gives Org `A E C` but ours the defaults, and `AB C B` gives Org
   `A C B`. Refusing a disordered range (`C A B`) is a fair safety call. Ignoring extra words would match Org at
   no cost. The test `priorities_line_parse_errors_use_defaults` pins the stricter rule.
7. **Cookies Org finds and we do not.** Org's priority regexp matches a `[#X]` anywhere on the heading line:
   `* x [#A]` and `* COMMENT [#A] x` under `S-up` lose their cookie in Org, while ours inserts a second one. This
   is consistent with the plan 1 scanner and adds no repeat pile-up once finding 1 is fixed. Edge case; ledger.
8. **Two-digit cookies** (`[#10]`, which the scanner accepts) are refused with `NoSuchPriority`; Org would step or
   remove them. Refusing rather than guessing is within the plan's rules.
9. **`OpError::NoPriority`** is an addition to the plan's variant list. Its text matches the `prio-space-none`
   golden exactly and `OpError` stays `Copy`. It only tightens the interface; record it in the ledger.

## Verdict

CHANGES REQUIRED: finding 1 (the cookie goes after `COMMENT`, so presses pile up junk cookies; also make
`parse_priorities` accept only `[A-Z0-9]`, and add the round-trip check to the fuzz). Findings 2-9 are minors for
the ledger.

## Fix check (commits f5a99d5, 09850c1; `git diff dd1f126..HEAD`)

- **The COMMENT pile-up is fixed.** With no keyword, the cookie now goes right after the stars and their blanks
  (`h.level`, then ASCII blanks, so it is always on a char boundary). `* COMMENT x` gives `* [#B] COMMENT x`, and
  three presses go B, A, none (`comment_heading_cookie_before_comment`). The keyword path is unchanged.
- **The fuzz test now checks the round trip.** A heading that had no cookie reads one back after any `Ok` op.
  `priority` and `date_golden` pass.
- **`parse_priorities` now takes only `[A-Z0-9]`,** as finding 1 asked. But my prescription was incomplete: a
  *mixed* range is still accepted, and the step walks into the ASCII characters between `9` and `A`. With
  `#+PRIORITIES: 1 Z 5` (`'1' <= '5' <= 'Z'`), `S-↓` from `[#9]` writes `[#:]`, which the scanner cannot read. The
  next press then adds a second cookie: `* [#5] [#:] x`, then `* [#6] [#:] x` (scratch test, deleted). That is
  the same damage as finding 1, though only in a file with an odd range line.
  - Fix, one line either way:
    - `parse_priorities` requires highest and lowest to be both uppercase letters or both digits;
    - or `in_range` (and so `priority_step`) also requires the character to be ASCII uppercase or a digit, so a
      step past `9` or before `A` removes the cookie.
  - Add a `1 Z 5` case to a test (or the fuzz's `#+PRIORITIES:` choices).

Fix check verdict: CHANGES REQUIRED (only the mixed-range case above; the COMMENT fix is approved).

## Fix check 2 (commits 4d6cd80, f4d6a27; `git diff 186d0f3..HEAD`)

- **Fixed.** `parse_priorities` now requires highest, lowest and default to be all digits or all uppercase
  letters. With the `[A-Z0-9]` filter from the first fix, every step stays inside `0-9` or `A-Z`, and a step past
  either end leaves that range and removes the cookie. `#+PRIORITIES: 1 Z 5` falls back to the defaults, and
  `mixed_priority_range_uses_defaults` asserts it. `priority` and `date_golden` pass. App-level `Defaults` come
  from `Defaults::default()`, so no mixed range reaches the op any other way.
- **Minor, ledger:** the loop in that test does not step. `step_at` passes a byte offset (`t.find("* ")`, which is
  20) as the `heading` index, so `priority_step` returns `NotOnHeading` every time and the text never changes.
  The settings assert carries the check. Passing `0` would make the loop real.

Fix check 2 verdict: APPROVED
