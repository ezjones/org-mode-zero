# Task 4 review 1 (issue #159): a TODO change updates the parent heading's cookie

Scope: `git diff 0140d82..HEAD` (e9fef77 tests, 70c4231 code): `crates/org-core/src/cookies.rs`
(`todo_children_with`, `parent_cookie_splices`), `src/ops/todo.rs` (`cycle_todo`, `set_todo`),
`tests/list_golden.rs` (four `KNOWN_DIFFS` removed, `skipped == 0` asserted), `tests/todo_cookie.rs` (new).
Plan "Task 4", Builder's calls ("Checkboxes and cookies"), Global Constraints, Review Focus 2.

Bar: blocking = breaks behaviour or tests, or the plan's safety boundary (never lose text, splices outside the
named lines, overlapping splices). Everything else is a minor.

**Verdict: APPROVED** after the fix check (finding 1 resolved in e6f3603 + 408d07b: both ops map the caret
with `map_caret`; growing, shrinking, CRLF and `cycle_todo` caret tests pass). Findings 2-7 stay as ledgered
minors. The Task 9 caveat in finding 1 (re-map the caret when the outer cookie splice is dropped) still applies.
Was: CHANGES REQUIRED (finding 1).

## How it was checked

- `cargo test -p org-core` (target `~/.cache/emacsnext/target`): all pass. `list_goldens_match_emacs` runs
  every case (`skipped == 0`) and has no stale entry, so the four removed `KNOWN_DIFFS`
  (`cookie_heading_both_todo`, `cookie_heading_todo_children`, `todo_done_cookie_parent`,
  `todo_nested_cookie_levels`) really match Emacs 30.2 now. `todo_done_repeating_child` stays, with
  plan 4's repeater default as the reason (Org resets the child to TODO and keeps `[0/1]`; we keep DONE and write
  `[1/1]`), as the plan says.
- Read against Org 9.7's `org-update-parent-todo-statistics` (`/usr/share/emacs/30.2/lisp/org/org.el.gz`).
- Scratch crate in `/tmp/rv159` (outside the repo) on `set_todo`: growing, shrinking, CRLF, BOM, level 40/41,
  two cookies and tags on the parent line, `logdone` and `lognotedone` (keyword, cookie and `CLOSED:` splices
  together), a child at EOF without newline, clearing the keyword, nil to TODO. Emacs 30.2 batch probes
  (`tools/org-golden-list.el`, scratch HOME) on three edge inputs.
- Overlap and range: the cookie splice is on the parent's heading line (from after its stars to `line_bounds`'
  end, so before a `\r`), strictly before the child's line, where the keyword, `CLOSED:` and log splices
  all are. No overlap in any probe. No text outside the two headings' lines and the child's planning or log
  area is touched. BOM: offsets start after it (`\u{feff}* P [0/1]` cookie at 7..12). Depth: `usize`, level 40
  works. Counts follow the post-change text (the child's keyword is overridden in the count). Clearing the
  keyword drops the child from the count. Plan 4 behaviour without a cookie is byte-identical (one splice).

## Findings

1. **Blocking: the caret is not mapped through the cookie splice.** `set_todo` and `cycle_todo` still return
   `caret: h.line_start` in the old text, but `OrgEditor::apply` places the point at `caret` in the *new*
   text. When the parent cookie changes length, the point lands on the wrong line:
   - `* P [0%]\n** TODO a\n** TODO b\n` to DONE (`[50%]`, +1): caret 9, child now starts at 10, so the point
     sits at the end of the parent's heading line (any growing cookie: `[50%]` to `[100%]`, `[9/10]` to `[10/10]`).
   - CRLF, `* P [0%]\r\n** TODO a\r\n** TODO b\r\n` to DONE: caret 10, child starts at 11; 10 is between `\r`
     and `\n`, and the editor's `clamp` pulls it back onto the parent line.
   - `* P [100%]\n** DONE a\n** DONE b\n` to TODO (`[50%]`, -1): caret 11, child starts at 10, so the point is
     inside the child's stars. Same on CRLF (`[9/10]` to `[1/1]`: caret 12, child at 11).
   The user-facing path is `set_todo` (`en-app/src/todo_ui.rs::finish`; `cycle_todo` has no non-test caller).
   The editor's `C-c C-t` takes the heading from `heading_index_at(point)`, so a second `C-c C-t` after a
   growing cookie changes the **parent's** keyword, and the repeated-cycle test (`self.point == start`) stops
   matching. No golden caught it because `todo_arm` drops the caret (`None`). Emacs keeps the point on the
   child's line start (probe: `point=78` after the `:tag:` case below).
   Fix: map the caret through the splices (e.g. `crate::list_ops::map_caret(h.line_start, &splices)`, the
   convention `cookies.rs::run` already follows) in both functions, and add tests asserting `r.caret` equals
   the child's line start in the new text for a growing and a shrinking cookie, one on CRLF. The plan 4 caret
   tests stay valid (no cookie, no shift).
   Caveat for Task 9: once the caret is mapped, dropping the outer cookie splice under narrowing would leave
   the caret off by the cookie's length change the other way. Record in the ledger that the editor's drop step
   re-maps the caret against the splices it keeps, or that `narrowed_todo_change_keeps_outer_cookie` asserts
   the caret.

2. Minor: Org counts children at the toggled heading's own level (`(= l1 ltoggle)`), not at parent level + 1.
   Emacs 30.2: `* P [0/1]\n*** TODO x\n` to DONE gives `* P [1/1]`; ours gives `* P [0/0]`. Suggest a golden
   and either follow Org (compare with the toggled heading's level, cheap in the open fix round) or a
   `KNOWN_DIFFS` entry with the reason.

3. Minor: with no keyword children after the change, ours falls back to the entry's checkboxes; Org's
   `org-update-parent-todo-statistics` never does and writes `[0/0]`. Emacs 30.2:
   `* P [1/2]\n- [X] a\n- [ ] b\n** TODO c\n`, clear c's keyword, gives `* P [0/0]`; ours leaves `[1/2]`. Ours is
   arguably the nicer result, but it is a product call: golden it, then follow Org or list it in `KNOWN_DIFFS`
   for the user.

4. Minor: Org realigns the parent's tags when the cookie changes (`org-auto-align-tags`,
   `org-fix-tags-on-the-fly`). Emacs 30.2: `* P [0%]          :tag:` becomes `* P [50%]` + tags at column 77; ours
   only rewrites the cookie. Whitespace only, likely shared with Task 3's tick path; a note for later.

5. Minor: `COOKIE_DATA` containing `checkbox` makes Org skip the TODO update; ours updates. Org also counts
   only cookies that `org-element-context` calls a `statistics-cookie` (not inside verbatim or a link). Both
   fall under the plan's "COOKIE_DATA ... otherwise a note for later".

6. Minor: `cycle_todo`'s doc comment still says "Writes nothing but the keyword"; `todo_children_with` matches
   the overridden heading with `std::ptr::eq(h, &hs[o])` where comparing the index (enumerate) is plainer.

7. Minor: Task 3's property test (`cookies.rs::splices_stay_within_the_sections_lines`) covers the tick ops and
   `update_cookies`, but nothing random exercises `set_todo` / `parent_cookie_splices`; `todo_cookie.rs` has
   hand cases only. Worth a small property test over random outlines (parent heading line + child's entry,
   caret on the child's new line start) while the fix round is open.
