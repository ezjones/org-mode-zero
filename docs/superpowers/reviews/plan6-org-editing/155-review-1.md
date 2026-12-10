# Review 1: Task 2a (issue #155), list goldens: golden quality

Commits: 4ce6bbd (goldens, driver), e68a563 (dispatcher, todo arm). Files: `tools/org-golden-list.{sh,el}`,
`crates/org-core/tests/golden/list/*` (66 cases), `crates/org-core/tests/list_golden.rs`.

Bar: blocking means a golden is wrong or unfaithful to Emacs, the driver misreports point, or the test passes
vacuously. Everything else is a minor for the ledger.

**Verdict: CHANGES REQUIRED** (finding 1 only; the fix is small).

## What I checked

- I regenerated every case in a tempdir with the committed driver (`/usr/bin/emacs --batch -Q`, `LC_ALL=C TZ=UTC`,
  temp `HOME`). All 124 output files are byte-identical to the committed goldens. No lock, backup or auto-save
  file appeared.
- Driver against the spec: fixed now `2026-11-21 10:00 UTC` (stub on `current-time`); `y-or-n-p`/`yes-or-no-p`
  record the prompt and return nil; lock, backup and auto-save files are off; `org-M-RET-may-split-line` is bound
  to nil (a special variable, so the `let` is dynamic even under lexical-binding); `org-insert-heading-respect-content`
  is never called; the ops map to the functions the spec names.
- Point: `ogl--byte-point` adds 3 for a BOM and one byte per newline before point in a CRLF file, and it encodes
  the text before point as UTF-8. I checked it by hand with `od -c` on `insert_bom` (13), `insert_crlf` (12),
  `tick_crlf` (15) and on an extra BOM line-1 case (5). All are right.
- I checked about 25 `.after.org`/`.after.point` pairs by hand against Org's semantics: renumbering (dot, paren,
  counter `[@3]`, `8./9./10.` renumbered from 1), insert before the item at the bullet, insert after continuation
  lines and nested children, blank-separated lists, description lists (`- ‸ :: `), lists inside closed and unclosed
  blocks, the cycle order, indent and outdent with children and their error texts, moves with children and
  renumbering, `[-]` propagation, `[n/m]` and `[n%]`, the stale unrelated cookie being rewritten, nested cookies,
  CRLF, BOM, and EOF without a newline. All are faithful.
- Test: 6 cases ran and 60 were skipped. The five `KNOWN_DIFFS` entries really differ, `todo_done_plain` must
  match, `ran >= 1` is asserted, and the stale-entry and unknown-name checks work. The test is not vacuous.
  The `KNOWN_DIFFS` comments are accurate: `set_todo` has no repeater step, and en-app only shows `REPEATER_MESSAGE`.
- No text from `reference/` is copied. The inputs are fresh and minimal.

## Findings

1. **Blocking: `todo_done_repeating_child.after.org` is missing Org's state-change log line.** Org's default
   `org-log-repeat` is `time`, so `org-todo` on a repeater sets up a note. Org writes that note from
   `post-command-hook` (`org-add-log-note`), and that hook never runs in batch. Plan 4's `tools/org-golden.el`
   handles this: it flushes the note (`(when org-log-setup (org-add-log-note))` with `this-command` bound to
   `'org-todo`). The list driver does not. I tested a copy of the driver with the flush added. Only this case
   changes; the other five `todo:` goldens stay byte-identical. The real Emacs output then ends with
   `   - State "DONE"       from "TODO"       [2026-11-21 Sat 10:00]` after the `:END:` line. The case is in
   `KNOWN_DIFFS`, so no test fails today, but it is the target Task 4 or a later task will build against. Fix:
   add the flush to the `todo:` arm as plan 4's driver does, regenerate, keep the `KNOWN_DIFFS` entry, and add
   "and the state log line" to its comment.
2. Minor: `(Err(_), Err(_)) => true` ignores the message. The 8 `.error` goldens carry Org's text (for example
   `Cannot move this item further up`, `At first item: use S-M-<left/right> ...`), and Tasks 2c and 3 are meant to
   reproduce those texts. Compare an `OpError`-to-message mapping once one exists, or say in the comment that the
   texts are checked elsewhere (en-editor). Also, `tick_in_src_block.error` is a babel prompt
   (`prompt: Evaluate this org code block ...`), not a refusal, because the block is `#+begin_src org`. It matches
   any refusal of ours, which is acceptable, but a comment should say so.
3. Minor (latent): `parse_cmd` counts a leading U+FEFF as a character on line 1, but Emacs's column starts after
   the BOM. No current case is affected (`insert_bom` uses line 2). I checked by hand: Emacs puts `line=1 col=2` at
   byte 5, and `parse_cmd` gives 4. Strip the BOM before counting columns on line 1.
4. Minor: the driver detects CRLF as any `\r\n` in the file and the BOM from the raw bytes. Emacs decides from
   the decoded coding system, so `(coding-system-eol-type buffer-file-coding-system)` = 1 and
   `utf-8-with-signature` would be exact. The two differ only for mixed line endings, and no case has them.
5. Minor: the driver catches every `error`, while the outline driver catches only `user-error`. A Lisp crash would
   become a `.error` golden that any refusal of ours matches (see 2). All 8 current `.error` texts are real Org
   messages or prompts.
6. Minor, coverage against the spec list: there is no `[n%]` cookie on a heading (by hand, `* H [0%]` with 1 of 3
   ticked gives `[33%]`). There is no indented `+` cycle: Org goes `+` to `*` in an indented list (verified),
   while the spec's order is `-`, `+`, `1.`, `1)`. Without such a case, Task 2b could ship a 4-step cycle and still
   pass every golden. Suggested additions: `cycle_plus_indented` and `cookie_percent_heading`. There is also no
   CRLF case for move, indent or cycle, and no `COOKIE_DATA` case, so by the spec's own rule `COOKIE_DATA` becomes
   a later note.
7. Minor: the op `toggle-checkbox-add` (`(org-toggle-checkbox '(4))`, case `toggle_checkbox_add`) is not in the
   spec's op list. Task 3's brief must enable it, or Task 4's "no case skipped" assertion fails. Record it in the
   ledger.
8. Minor, spec reconciliation for Tasks 2b and 3 (the goldens are right; the spec text differs):
   (a) In `cookie_heading_both`, a tick rewrites the heading cookie with checkbox counts (`[1/1]`) although the
   heading has TODO children, while a TODO change (`cookie_heading_both_todo`) rewrites it with TODO counts
   (`[1/2]`). The spec's "counts child TODO headings when it has any" rule holds only for the TODO path.
   (b) In `insert_on_checkbox_item`, `org-insert-item`, and also `org-meta-return` (verified), adds no box on a
   `[X]` item. This contradicts the Lists bullet "`C-RET` on a checkbox item adds `[ ]`" but agrees with question
   1's default (only `C-S-RET` adds it).
   (c) In `insert_no_newline_eof`, Org adds no newline at EOF (`- b\n- ‸`). Task 2b's test name
   `eof_without_newline_gets_one` can only mean the separator newline.
   (d) In `indent_numbered`, the caret ends after the new bullet (`   1. ‸b`), while unnumbered indents keep
   column 0.
   (e) `insert_in_block`, `toggle_plain_item` and `tick_partial_parent` are `Ok` with no change in Emacs, not
   errors. An op of ours that returns `NotInList` there mismatches, so Tasks 2b and 3 must either return a no-op or
   list these cases in `KNOWN_DIFFS`.
9. Minor, note for Task 5a: the fixed now stubs only the Lisp `current-time`. C callers (`format-time-string`,
   `decode-time` or `float-time` with a nil time) still see the real clock. That is fine for lists (`LAST_REPEAT`
   shows 10:00), but the date driver should check its outputs for it.
