# Review 84-1: Task 6b-2, state-change log entries, LOGBOOK, notes

Commits: 8e1f927 (goldens + tests), 253a642 (impl). Files: `crates/org-core/src/ops/todo_log.rs`,
`ops/todo.rs`, `tests/todo.rs`, `tests/golden/todo/*`.
Bar: blocking = breaks behaviour or tests, loses/corrupts user text (offsets, CRLF, BOM, EOF
newline), or breaks the plan's safety boundary. Everything else is a minor.

## Verdict: CHANGES REQUIRED

One blocking finding (1): a new LOGBOOK drawer at the end of a file drops the file's final newline,
where Emacs keeps it. Common setup (`logdrawer`, the last heading in a file, a `!` keyword or
`lognotedone`). It is a one-line fix. Everything else matches Emacs or is a minor.

## What I checked

- `cargo test -p org-core --test todo` (own target dir): 14 passed. 25 goldens, all match.
- Plan rules: entry text and 12-char padding (`format!("{:<12}")` pads by chars; Emacs too, checked
  with a multibyte keyword `ÉTÉ`); ` \\` only with a non-empty trimmed note; aborted note
  (`note: None` with a `Note` entry) logs nothing and CLOSED still follows the plan; entry and CLOSED
  in one `OpResult`; NextSet-from-none change backed by the new goldens `nextset_from_none` and
  `prevset_from_none`.
- Byte safety: every slice in `todo_log.rs` is at a line start, a line end or a parser range end, so
  no slice lands inside a UTF-8 char. `line_end_of` strips `\r` before `\n`. `text.len()` limits all
  searches. The LOGBOOK search stops at the next headline of any level (`headlines[idx+1].line_start`).
  The CLOSED-removal splice ends where the entry insert starts, so they touch and never overlap.
  Zero-width inserts at the same offset (CLOSED, then entry at EOF) keep their order, because
  `apply_splices` and `Document::edit` both use a stable sort.
- 29 extra inputs I wrote myself, run through the repo's own `tools/org-golden.el` (Emacs 30.2,
  in /tmp) and through `set_todo` (a scratch crate in /tmp). Same bytes as Emacs for: CRLF with
  planning + properties + new drawer; CRLF note with multibyte text; a note with a blank line;
  a note with leading spaces; an indented `:LOGBOOK:`; appending inside an existing drawer
  (`nologstatesreversed`); a `:LOGBOOK:` only in a child heading (a new drawer is made); a drawer in
  the previous heading (not used); a level-3 heading followed by a level-1 one; a heading followed
  directly by the next heading; properties ending at EOF without a newline; CLOSED removed at EOF
  without a newline (with and without a drawer); CLOSED + entry at EOF without a newline; a heading at
  EOF without a newline + new drawer; a BOM file; a multibyte heading title in CRLF.

## Findings

1. **BLOCKING: a new drawer at EOF drops the final newline.** `todo_log.rs:133`,
   `let suffix = if at >= text.len() { "" } else { nl };` also applies when a new LOGBOOK drawer is
   created. For `"…* TODO a\n"` with `logdrawer` and `DONE(d!)`, ours ends `…:END:` and Emacs ends
   `…:END:\n`. In `org-log-beginning`, the `at-blank-line?` branch (org.el ~10763-10780) adds `"\n"`
   after `:END:` when the point is at a line start at EOF. Reproduced in LF and CRLF, and with
   `lognotedone` + a planning line (`…:END:` vs `…:END:\r\n`). The plan's "no newline after it at
   EOF" rule only holds for a bare entry; `state_padding` and `from_none` cover it, and those stay
   right. With no final newline (`"* TODO a"`), ours and Emacs both give `"\n:LOGBOOK:…:END:"`,
   which is right. Fix: for `new_drawer`, use `suffix = if prefix.is_empty() { nl } else { "" }`,
   and add a golden (e.g. `logdrawer_creates_at_eof`, before `"…logdrawer\n* TODO a\n"`) generated with
   `tools/org-golden.sh`.
2. Minor: an unclosed `:LOGBOOK:` line (no `:END:`) counts as a drawer. Emacs checks
   `org-element-at-point` is a real drawer and otherwise creates a new one; for
   `"* TODO a\n:LOGBOOK:\nbody\n* b\n"` it writes `:LOGBOOK:\n:LOGBOOK:\n<entry>\n:END:\nbody`, while
   ours writes the entry after the stray line. When the order is not reversed and there is no `:END:`,
   ours inserts before the next headline. Nothing is lost. A `:LOGBOOK:` line inside a block also
   counts.
3. Minor (`nologstatesreversed` only): Emacs puts the entry on a blank line after the
   meta-data/items, so that line is gone. For `"* TODO a\n\nbody\n"` Emacs gives
   `"* DONE a\n<entry>\nbody\n"`, and ours keeps the blank line (`"* DONE a\n\n<entry>\nbody\n"`).
   The same happens with `- State …\n\nbody`. Ours keeps the user's blank line. Follow Emacs or
   ledger it.
4. Minor (`nologstatesreversed` only): when the run of existing items starts with `- Note taken` or
   `- CLOSING NOTE`, Emacs 30.2 puts the new entry *first*, and ours appends after the whole run.
   Seen for `- Note taken on [..] \\` + body + `- CLOSING NOTE [..]`. `org-skip-over-state-notes`
   does not skip that run. Not investigated further.
5. Minor: a note line with only whitespace (`"   "`) is written empty by ours. Emacs writes it
   indented: `indent-line-to` + the blanks, so `"     "`. It only differs in trailing blanks.
   Leading newlines in a note are dropped by ours (`str::trim`), while Emacs keeps an empty first
   note line. Notes come from a one-line prompt, so this hardly arises.
6. Minor: the commit says non-reversed appends take the last log item's indentation. Org uses the
   list's top-level item indentation (`org-list-get-top-point`). They differ only for a mixed-indent
   run, and no golden covers it.
7. Minor: `:LOGBOOK:` matching uses `str::trim` (Unicode whitespace). Org uses `[ \t]*`. Harmless.
