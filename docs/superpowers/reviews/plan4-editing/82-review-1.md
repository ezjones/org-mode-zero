# Review 82-1: Task 6a, choosing the next TODO state; keyword and CLOSED rewrite

Commits: 54294c0 (tests), 56f7719 (impl). Diff: `git diff 4fbc913 HEAD`.
Scope: plan 4 Task 6a, Shared interfaces "org-core TODO", architect-1 minor 6, CLAUDE.md rules.

## Verdict: APPROVED

Nothing blocking. The code follows the plan's `next_todo` table, `log_plan` steps 1-6 and the
CLOSED rules. Every planned test is present and passes (`cargo test -p org-core`: all green, 10 in
`tests/todo.rs`). The byte-fidelity boundary holds. Only the keyword bytes and the CLOSED span
change; everything else in a rewritten planning line is copied unchanged from the source, and no
splice overlaps. One rule in the plan's table disagrees with Emacs 30.2 (minor 1). The plan says
Emacs wins, so the coordinator should amend that row.

## What I checked

- Interfaces: `TodoHow`, `Stamp` (+ `inactive`), `Closed`, `LogEntry`, `LogPlan`, `next_todo`,
  `log_plan`, `has_repeater`, `set_todo` match the shared block; derives follow CLAUDE.md.
  `cycle_todo` is now `next_todo(Cycle{repeated:false})` + `keyword_splice`; plan 1 tests pass.
- `next_todo` against `org-todo`'s `org-state` cond (org.el 9484-9529): Right, Left, PrevSet,
  To, and the three Cycle rows are right. The final-done-word rule comes before the
  last-of-`flat` rule and before the TYP_TODO rules (architect-1 minor 6), and
  `#+TYP_TODO: P | Q` + `#+TODO: R | S` on `Q` gives None. `To` returns `InvalidTarget` for a
  word that is not a keyword.
- `log_plan` against org.el 9593-9617: `logging`, the NextSet/PrevSet exit, `dolog` (enter, else
  this's exit), Remove (to None, or active-from-not-active), Add (`now-done-p && org-log-done`),
  `(Done, Note)` only when there is no dolog, `(State, dolog)` when `to` is Some.
- CLOSED bytes. I ran a scratch crate (in /tmp, outside the repo) on 16 inputs and compared the
  results with `emacs -Q --batch` (30.2, `org-log-done 'time`, fixed time) on the same inputs.
  Everything below matched Emacs byte for byte, apart from the trailing blanks in minor 2:
  - an indented planning line (the indent is kept);
  - `SCHEDULED … CLOSED …` and `SCHEDULED … CLOSED … DEADLINE …` (the CLOSED is removed from the
    middle of the line);
  - a stale CLOSED replaced on Add;
  - a CLOSED-only line with trailing spaces or tabs (deleted, together with the newline before it);
  - a CLOSED-only line at EOF with no final newline, LF and CRLF (gives `"* TODO x"`);
  - CRLF planning lines (the `\r\n` stays outside the planning range, and CLOSED goes in before
    the `\r`);
  - the keyword removed together with the CLOSED line;
  - tags and a property drawer after the planning line (untouched).
- Splice validity: the keyword splice always ends at or before `line_end`; the CLOSED splice
  starts at `line_end` or later (`line_end..r.end` for line removal, `r` otherwise). Adjacent
  (touching) splices are legal. See minor 5 for the one same-offset case.

## Minors (none blocking)

1. **NextSet from a heading with no keyword: the plan and the code disagree with Emacs.** The table
   says "the head of the 2nd sequence", and `next_todo_table` asserts `D`. In org.el 9504-9506,
   `head` is nil, so `(member nil org-todo-heads)` is nil and the result is `(car org-todo-heads)`,
   the 1st head. I confirmed this with Emacs 30.2 in batch: `#+TODO: A B | C` / `#+TODO: D | E F`,
   `* x`, `(org-todo 'nextset)` gives `* A x`. PrevSet from no keyword (`D`) agrees with Emacs.
   Fix: amend the row, change `None => head(if sets.len() > 1 { 1 } else { 0 })` to `head(0)`,
   change the test to `s("A")`, and add the case to the 6b-1 goldens. Emacs also keeps the last set
   in an `org-todo-head` text property after a keyword is cleared. This plan has no such memory,
   which is fine.
2. **Trailing blanks on a planning line that is edited but has no CLOSED.** When `org-add-planning-info`
   touches a planning line, it always trims the line's trailing spaces and tabs. The code trims
   only when there was a `CLOSED:` to remove. So `SCHEDULED: <…>   ` → DONE keeps the 3 spaces
   (Emacs drops them), and DONE → TODO leaves the line alone (Emacs trims it). No text is lost.
   This only matters if a 6b-1 golden has trailing blanks.
3. **`has_repeater` differs from `org-get-repeat`.** It looks only at the planning line and also
   counts inactive `[… +1w]` stamps. Org (`org-repeat-re`, org.el 502, 10180) counts only active
   `<…>` stamps, and looks anywhere in the entry. The only user is Task 18a's repeater message.
   Worth aligning there or noting in the plan.
4. **`without_closed` matches a bare `CLOSED:` with no timestamp.** Org's `org-closed-time-regexp`
   needs `CLOSED: *[...]`. This is an edge case and harmless.
5. **Two zero-width inserts at one offset.** The heading is `* ` (empty title), with no planning
   line, going to DONE under logdone. The keyword insert and the CLOSED insert both sit at
   `line_end`. The result is correct (`"* DONE \nCLOSED: …"`, the same as Emacs) only because
   `sort_by_key` is stable and the push order is keyword-then-CLOSED, in both `apply_splices` and
   `Document::edit` (which applies them in reverse). Suggest a one-line comment or a test.
6. **Out-of-range `idx`.** `next_todo`, `log_plan` and `has_repeater` index `headlines[idx]`
   directly and panic, while `set_todo` returns `NotOnHeading`. Callers pass a valid index today.
7. **A rewritten planning line is one wide splice.** The whole line `r` is replaced. The bytes are
   identical outside the CLOSED span, but a narrower splice would keep the re-scan and undo span
   minimal. This is not a fidelity issue.
