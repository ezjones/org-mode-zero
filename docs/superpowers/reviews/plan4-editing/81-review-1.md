# Review 81-1: Task 5, TODO keyword specs, logging options, the `#+TODO` line op

Commits: 892d202 (tests), 28f0e07 (impl). Diff: `git diff 9845e09..HEAD`.
Scope: plan 4 Task 5, Shared interfaces "org-core TODO", Global Constraints, CLAUDE.md rules.

## Verdict: APPROVED

Nothing blocking. Behaviour matches the plan, every planned test is present and checks what the
plan asks for, and the byte-fidelity boundary holds: each op is one splice, untouched bytes stay
as they were, the key's spelling and the line ending are kept, and the BOM is never moved.

## What I checked

- Interfaces: `LogWhat`, `SeqKind`, `TodoKeyword`, `TodoSeq { kind, keywords }`, `TodoSeq::new`,
  `LogDone`, `LogSettings` (Default None/false/true), `Defaults.log`, `FileSettings.log`, the four
  helpers, `parse_todo_spec`, `set_todo_line`, `OpError::InvalidTodoSpec` ("Invalid TODO keywords").
  The derives follow CLAUDE.md. The only `TodoSeq` literal (in `Defaults`) now uses `TodoSeq::new`.
- Parens forms: `T(t)`, `T(t!)`, `T(t@/!)`, `T(@/!)`, `T(/!)`, `T(!)` and a multibyte key all
  parse right. Malformed forms (`T(xy)`, `T(t!!)`, `(t)`) give `bad keyword ...`.
- The five error texts match the plan exactly. `"` is refused too. A name can never contain
  whitespace, because the value is split on whitespace first.
- Plan 1's lenient reading is unchanged: a malformed word falls back to `strip_fast_key`, which
  gives the same names as before.
- STARTUP log words: all seven are handled, matched case-insensitively, and the last one wins.
  They start from `defaults.log`.
- `set_todo_line` uses the same block scan as `file_settings`, so the line the op edits is the line
  the reader takes as first.
- I probed these cases with a scratch crate, now deleted: an empty file, a BOM-only file, no
  trailing newline (LF and CRLF), an indented lowercase key, a multibyte value after a BOM, a
  `#+TODO:` after a headline, and a `#+TODO:` with an empty value. None panicked. All slicing
  lands on char boundaries. `Document::edit` on the result equals `Document::parse` every time.

## Findings (all minor)

1. **A value containing a newline passes validation and is written raw** (`todo_line.rs`).
   Validation splits on whitespace, so `"A\nB | C"` passes as a valid spec. The op then writes the
   value verbatim: a bare `\n` goes into a CRLF file, and the file then reads as
   `#+TODO: A` / `B | C`, a different spec. No caller exists yet, and the Task 19b minibuffer is a
   single line. Before 19b, refuse `\r`/`\n` (`InvalidTodoSpec`) or collapse runs of whitespace.
2. **An empty existing value gets no space.** `#+TODO:\n` becomes `#+TODO:A | B\n`, and
   `#+TODO:   \t` keeps its trailing blanks before the value. Org and `file_settings` read both
   correctly. This is cosmetic: insert `" "` when the colon is followed directly by the line end.
3. **The caret is the written line's start (a reported deviation).** The plan text says "the caret
   stays where it was, shifted by the insert", but the frozen signature takes no caret. The line
   start matches `cycle_todo`'s convention. Task 19b's caller must shift its own point when the
   splice comes before it.
4. **The insert path counts any line starting with `#+` as a keyword line**, including `#+` alone
   and `#+TITLE` with no colon. Lines indented with spaces don't count, although the replace path
   accepts them. This is harmless and only decides where the new line lands.
5. **An unclosed `#+begin_` hides the rest of the file** from both the replace scan and
   `file_settings`, so a later `#+TODO:` gets a new line inserted above it. Also, any `#+end_`
   closes a block whatever its name. This is inherited from plan 1 and consistent between the op
   and the reader. Plan 2's "an unclosed block is plain text" rule is not applied here. Worth one
   shared scanner later.
6. **The strict parse accepts `T(t` (no closing paren) as the keyword name `T(t`.** Org reads it
   the same way, so this is fine. `A |` (empty done list) and `| A` (empty active list) are also
   accepted, as in Org.
7. **`starts_with_ci` is defined twice**, in `settings.rs` and in `todo_line.rs`. This is trivial.
8. **`spec_errors` has no case for a `"` in a name.** The implementation handles it, so this is
   only a test gap.
9. **`file_settings` is lenient while `parse_todo_spec` is strict (a reported deviation).** This is
   correct: a file is read leniently, and only what the user types is refused.
