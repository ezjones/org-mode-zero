# Review: #163, Plan 6 Task 5c-2 (schedule, deadline, remove), review 1

Diff: `git diff 01542b5..HEAD` (`crates/org-core/src/planning.rs` new, `lib.rs`, `date.rs` visibility of
`stamp_text` only, `tests/planning.rs`, `tests/date_golden.rs` enabling `schedule`, `deadline`, `unschedule`).

Bar: blocking = breaks behaviour or tests, or the safety boundary (splices outside the heading line and its
planning line, text loss, CRLF/BOM/EOF mishandling, non-char-boundary panics, an invalid caret). Everything
else is a minor.

## How I checked

- I read `planning.rs` against Org 9.7's `org-add-planning-info`, `org--deadline-or-schedule` (repeater
  kept) and `org-remove-timestamp-with-keyword`, and against `drawer::parse_planning`.
- **Emacs probes.** I ran 42 extra cases through Emacs 30.2 with a copy of `tools/org-golden-date.el` that adds
  `undeadline` (`org-deadline '(4)`). Cases and outputs are in `/tmp/rv163/cases`, nothing went into the repo. A
  temporary copy of the golden harness compared our results with Emacs. 37 match on bytes and point. They cover:
  - an indented planning line (set, set-only, remove);
  - multibyte text between entries (set, deadline, both removes);
  - `<…]…>` and `[…>` mixes;
  - `<>`, and a keyword with no stamp;
  - trailing blanks and a tab, trailing junk text;
  - `CLOSED:` before and after the entry, and `CLOSED: [..] text`;
  - entries with no space between them, an inactive old `SCHEDULED: [..]`;
  - repeater plus warning, and a habit repeater `.+1d/3d`;
  - EOF with no newline, LF and CRLF (set, deadline, both removes);
  - a CRLF heading at EOF, a BOM;
  - the caret at the heading's end, mid-heading, and inside the DEADLINE stamp;
  - removing a deadline that is not there.

  The five that differ are findings 1-4.
- **Fuzz (temporary test, removed).** 80,000 calls on random planning lines built from keywords, `<>[]`, blanks,
  tabs, `é`, `€`, `😀`, `_` and stamp pieces, with CRLF and LF, a BOM, EOF and a following heading, and random
  carets. Results:
  - no panic;
  - every splice lies between `line_start` and the end of the planning line (newline included), on char
    boundaries;
  - the caret stays on a char boundary, never before the BOM and never between CR and LF;
  - CRLF files get no lone LF, and the text after the planning line is unchanged.

Points the brief asked me to judge:

- **The `caret` parameter on `set_planning`** is needed to map the caret. It matches Org in every golden and in
  the heading-line and body probes. Finding 1 is the one exception.
- **Setting drops `CLOSED:`.** This is Org's behaviour (`org-add-planning-info … 'closed`). It is confirmed by
  `schedule-closed` and `deadline-closed`, and by my probes `closed-text` and `closed-after`.
- **Remove touches only the planning line.** This is the right call for safety but differs from Org (finding 2).
- **Removing an entry that is not there returns no splices and the same caret.** Emacs agrees on the text
  (`unschedule-none`, probe `undl-none`).

## Blocking

None.

## Minor

1. **The caret differs from Org's when it sits inside the entry being replaced.** Probe `caret-in-plan`: the
   caret is at line 2, col 15 of `SCHEDULED: <2026-11-22 Sun> DEADLINE: <…>`, and the op is `schedule:+3d`. The
   text is identical, but Emacs leaves the point at 9 (the planning line's start) and we leave it at 24 (col 15,
   inside the new stamp). `crlf-caret` shows the same: Emacs 5, ours 20. The cause is that `tight` keeps the
   common prefix `SCHEDULED: <2026-11-2`, and `caret_after` maps through that minimal splice. Org deletes the
   entry, which collapses the point to the line start, and then inserts in front of it. Our position is valid, so
   this is not damage. No golden covers it. Either map a caret inside a deleted entry to the planning line's
   start, or add the golden with a `KNOWN_DIFFS` comment and ask the user.
2. **Remove is limited to the planning line, which is a product-call difference that is not recorded.** Org's
   `org-remove-timestamp-with-keyword` removes every `KW <…>` in the whole entry. Probe `body-dup-rm`: the body
   line `note SCHEDULED: <2026-11-23 Mon> here` becomes `notehere` in Emacs. We leave the body alone. That is
   safer and fits the plan's rule that splices stay in the line range. The Global Constraints still want such a
   difference taken to the user and kept in `KNOWN_DIFFS` with a comment. Add the golden, list it, and tell the
   user.
3. **Two entries of the same kind on the planning line.** Probe `two-sched-rm`: from
   `SCHEDULED: <a> SCHEDULED: <b>`, Org removes both and drops the line. We remove the first and keep
   `SCHEDULED: <b>`. A second `C-u C-c C-s` removes the other one. The fix is cheap: `remove_entry` loops over
   all matches on the line.
4. **Word boundary.** `is_word` treats `_` and every byte from `0x80` up as word characters. Emacs's `\<`
   treats `_` as a symbol character, and non-letters such as `→` as punctuation. Probe `under-kw`: on
   `DEADLINE: <…> _SCHEDULED: <…>`, Emacs deletes the `_SCHEDULED:` entry (leaving `_`) and we keep it. Ours
   keeps more text, so this is harmless. Ledger only.
5. **Plan 4's scanner is not reused.** Step 3 says to reuse plan 4's planning-line scanner and its `CLOSED`
   handling. `planning.rs` has its own keyword and stamp scanner, which is more faithful to Org's regexps
   because it requires a stamp and a word start. That leaves two `CLOSED:` removers that disagree:
   `ops/todo.rs::without_closed` uses a plain `find`, with no stamp or boundary check. Ledger it, or move
   `todo.rs` onto `planning.rs`'s scanner later.
6. **No golden for removing a deadline.** The driver has no `C-u org-deadline` op, so the Deadline removal path
   has unit tests only. My probes `undl-none`, `mb-undl` and `crlf-dl-eof` match Emacs. Consider adding an
   `undeadline` op to `tools/org-golden-date.el` and a few cases.

## Verdict

APPROVED
