# Plan 5 (outline commands, links, sidebar drag): architect ruling, round 1

Plan: `docs/superpowers/plans/2026-11-19-emacsnext-plan5-outline.md` (as of `77f33d1`).
Read against `CLAUDE.md`, the spec ("Keys", "Decided by the user", "Settled after the builder check": refile across files, concealed text and folds, `id:` links, refile targets), roadmap row 5, plan 4's plan and its ruling, issues #112, #113, #115, #116 and #117, and the plan-4 branch code the plan names (`.worktrees/plan4-editing` at `d049087`): `org-store` (`save`, `verify`, `emacs_lock`, `atomic.rs`), `org-core` ops (`refile.rs`, `move_sibling.rs`, `edit.rs`, `splice.rs`), `org-index` (`set_entry`, `update_file`, `file_entry`), `org-view/src/fold.rs`, `en-editor` (`OrgEditor::apply`, undo, kill ring), `en-ext/src/lib.rs`, `en-app` (`saving.rs`, `workspace.rs`, `dock.rs`, `sidebar_rows.rs`, `sidebar.rs`, `completing.rs`), `tools/gate.sh`, gpui-pre 0.3.11's pending-input code, and Org 9.7.11's `ol.el`.

**Bar.** A finding blocks if the plan would break behaviour or tests, if a fresh agent could not build it as written (a missing or wrong file, type, API or name, a task too big for about 30 turns, or a task that depends on a later one), or if it weakens the safety boundary. That boundary is: every write goes through plan 4's single atomic door, with the hash check never skipped; Emacs locks are honoured on every file written; a two-file refile keeps the spec's order and failure rule (never lost; duplication is the only failure allowed); file moves never overwrite, never cross volumes and stay inside the root; dirty buffers never silently lose edits; tests never touch `~/org` or the Windows Documents\org folder; the gate's fs-write grep stays truthful. Everything else is a numbered minor.

## Verdict: APPROVED WITH FIXES

The design is sound. Its strongest parts:
- The cross-file protocol holds in all four open/closed cases. Before a cross-file move, both sides are preflighted, with a fresh `emacs_lock` and `verify` off the UI thread. Buffer changes are computed from the live text in the same turn they are applied, after a version re-check. The source's buffer is not touched until the target is on disk. Every buffer reaches disk through `save_file`, so `org_store::save`'s own check still runs. I traced each row against `save_file`/`landed`: a `Paused`, `Failed` or conflict on either side leaves the subtree in the target buffer or on disk and in the source. Nothing removes it from the source while the target lacks it on disk.
- `save_pair` re-runs `save`'s full check per side after a joint preflight.
- The `Basis` rule stops stale index offsets from picking the wrong heading.
- The rename door uses the OS's no-replace rename, never check-then-rename, and never copies.

Six blocking findings are below. All are applied to the plan in this round. None changes what the user decided.

## Checks asked for

- **Open vs closed sides of a cross-file move.** Covered by the four-case table, as said above. One side open and one closed is the 12a-2 rows. A target buffer whose save lands `Paused` (an autosave in flight, a lock, a conflict) is not waited on, and the subtree stays in S. A source buffer whose save fails leaves the removal unsaved in the buffer, with the subtree already on T's disk. Both are duplication, never loss.
- **Undo.** The source half was safe and stated. The target half was not stated, and undoing it alone loses the subtree (B4, fixed).
- **Conflict or lock mid-way.** The preflight refuses before the first write. After the target write, the source's `save`/`save_file` re-checks and fails into `Duplicated` with the exact message. "Save anyway" never applies.
- **File move while the file is open.**
  - Gap 1: the retarget list missed `TabPanel.path`, which is what `find_tab` matches (B2).
  - Gap 2: nothing stopped an autosave from running during the rename (B3).
  - With both fixed, a clean or dirty tab follows the move and keeps its undo and expect. The watcher's old-path event finds no `files` entry and does nothing.
- **Keys.** No collision in any preset. I checked every new row against `crates/en-ext/src/lib.rs` on the plan-4 branch, plus #112's change (`alt-enter` = zen in all three presets, Windows properties to `ctrl-i`).
  - **Emacs.** `alt-left`/`alt-right` are free in `OrgEditor` (word motion is `alt-b`/`alt-f`/`ctrl-left`/`ctrl-right`). Moving back/forward to `alt-[`/`alt-]` clears the only `Workspace` shadow. `alt-shift-left/right`, `alt-up/down`, `alt-k`/`alt-j`, `ctrl-enter`, `ctrl-shift-enter` and `alt-shift-enter` have no row. `ctrl-c enter`, `ctrl-c ctrl-w` and `ctrl-c ctrl-o` extend the `ctrl-c` prefix, and the Emacs preset has no single-stroke `ctrl-c`. `meta_command(Emacs, "left")` gives `editor::promote` once back has moved.
  - **Windows.** `alt-shift-*`, `ctrl-enter`, `ctrl-shift-enter`, `ctrl-shift-r` and `f12` are free. Back/forward keep `alt-left/right` with no editor row on them. No `ctrl-x`/`ctrl-c` prefix is added.
  - **macOS.** `ctrl-cmd-arrows`, `cmd-enter` and `cmd-shift-enter` are free (word motion is `alt-left/right`, zen is `ctrl-cmd-f`). macOS has no single-stroke `ctrl-c`.
- **Emacs goldens.** They can run. `/usr/bin/emacs` is GNU Emacs 30.2. The drivers copy plan 4's environment (temp `HOME`/`XDG_CACHE_HOME`, `-Q`, locks/backups off, prompts stubbed, `</dev/null`, `timeout 60`), so they write only the repo's golden folders and the temp home.
  - One contradiction: Org reads a `::12` option as a line number in `org-link-open-as-file` (`ol.el` line 1533), not in `org-link-search`. So the `12` search golden is an error, while Task 10a-1 expects line 12 (B1, fixed).
  - Task 2a's `.cmd` grammar could not express its body-line and preamble cases (minor 7, fixed).
- **Sidebar drag vs #116.** No conflict. #116's bullets are in the editor gutter, and the plan adds no editor drag. In the sidebar, the narrow icon and chevron already stop mouse-down propagation (`sidebar.rs` 184, 215), so a press on them never starts a row drag.
- **Gate grep.** Task 5 allows `rename.rs` and adds `renameat2|MoveFileEx`. `hard_link` and `remove_file` are already in the pattern. One trap: Task 15a's in-memory `corpus.remove_file(old)` matches the grep (minor 4, fixed).
- **Tests and the user's folders.** Every writing test is in a `TempDir`. The guard tests target `~/org/.emacsnext-guard-test/…`, which `check_not_protected` refuses before any directory or temp file exists, as plan 4's store tests do. Task 16's scratch roots are outside both org folders.

## Blocking findings

1. **`::12` cannot both match `org-link-search` and land on line 12 (Tasks 3b and 10a-1).** Task 3b's `search.cmd` holds `12`, and `find_search` must equal Emacs's result for it. Emacs's `org-link-search` treats `12` as fuzzy text and errors. Task 10a-1 sends every `::` option through `JumpTo::Search` → `find_search`, yet its test expects `[[./sub/c.org::12]]` on line 12. In Org, `org-link-open-as-file` turns a digits-only option into a line number before `org-link-search` ever sees it.
   *Fix (applied).*
   - Task 3b says the golden records `org-link-search`'s fuzzy result, and that the line rule is not `find_search`'s.
   - Task 10a-1 says a digits-only `file:` option is `JumpTo::Point` at that line's start, and an internal `[[12]]` stays fuzzy.
2. **The file-move retarget list misses `TabPanel.path` (Task 15a).** `Workspace::find_tab` matches `TabPanel.path` (`workspace.rs:2011`, `dock.rs:71`), not the editor's path. With only `OrgEditor::set_path`, `find_tab(new)` fails. Then `save_file` returns "not open", `check_file` skips the tab, and `open_tab_saves_to_new_path` cannot pass. `idle` (the autosave timer's key) and `no_visit` are also path-keyed, and a file still being opened (`pending`) could be renamed under its read.
   *Fix (applied).* The list now covers:
   - every `TabPanel.path` equal to the old path, show-both included;
   - `idle` and `no_visit`.

   A `pending` file is refused (`<name> is being opened; try again`). The test asserts `tab_paths()`, and a new `idle_timer_saves_new_path` covers the timer.
3. **An autosave can run during the rename (Task 15a).** `moving` stopped `check_file` and the watcher, but not `save_file`. If an autosave verifies the old path just before the rename, `write_atomic`'s rename then recreates `a.org` after the move, leaving two files and a spurious conflict on the next save. If it verifies just after, it finds the file missing and pauses the tab on a deleted-file conflict, which carries over to the new path.
   *Fix (applied).*
   - `save_file` on a `moving` file returns `Paused` and records `again`, as while `saving`. When the move lands, the queued save runs on the path then.
   - A Global Constraints line states it.
   - New test: `autosave_during_move_waits`. Review Focus 4 points to it.
4. **Undoing the target's half of a cross-file move loses the subtree, and the plan did not say so (Builder's calls "Undo", Tasks 12a-2/12a-3).** After a move into an open target, the source's removal is on disk. One `C-/` in the target removes the only copy, and autosave then writes that. The plan stated only the source half's undo.
   *Fix (applied).*
   - The insert into an open target is an `EditKind::Arrival` step, applied through `OrgEditor::apply_arrival(op, note)`.
   - Undoing it works as normal undo, but also puts the removed text on the kill ring and the clipboard, as a kill does (paste reads the clipboard first). It also echoes `Undo removed <title>, which was moved here from <source>; it is on the kill ring (<paste key>)`.
   - Stated in Builder's calls, Global Constraints, Shared interfaces and Messages. Tests: `undo_arrival_keeps_subtree` and `arrival_undo_is_one_step`.

   This is the safe default; refusing such an undo is listed as a question.
5. **Task 12a-2 was too big for one ~30-turn implementer.** It held three of the four protocol rows, the buffer preflight, live splices, the `find_tab` re-check, the "also saved" note, autosave-off and 11 async GPUI tests, all on the high-risk path.
   *Fix (applied).* It is split:
   - **12a-2:** the two one-side-open rows, preflight, live splices, the opened-tab re-check; 7 tests.
   - **12a-3:** both open, the typing race, the note, autosave off and `Arrival`; 7 tests, in the new `tests/refile_both_open.rs`.

   Review Focus 1, Shared interfaces, the File map, and Task 12b's and Task 14's Consumes lines are re-pointed.
6. **`indexed_version` goes stale when the index is read from disk (Task 9).** `index_done` replaces every entry from disk (`workspace.rs:444`), open dirty files included. Startup files can open before the first index lands, and a `todo_keywords` change re-runs it. `indexed_version` would still name the buffer's version, so `Basis::Buffer` would match while the offsets came from the disk text. That breaks the plan's own constraint "the heading is the one the user pointed at". `heading_matching`'s olpath check limits the damage to a same-path heading, but it is the exact repeated-titles case of Review Focus 2.
   *Fix (applied).*
   - `index_done` clears `indexed_version`, then runs `refresh_from_buffer` for every open tab.
   - A path with no entry gives `indexed_heading_ref == None` and the "outline changed" echo.
   - New test: `index_rebuild_resets_indexed_version`.

## Minors

Applied:

1. Task 9: `refresh_from_buffer`, `refresh_after_save` and `entry_landed` are private to `saving.rs`. The plan says to make them `pub(crate)` and pass the version through `entry_landed`.
2. Task 12a-1: on a basis mismatch, a closed file is refreshed by `file_entry` on the load already made (off-thread) plus `set_entry`, not `Index::update_file`. `update_file` reads the disk on the calling thread, which breaks "every disk read runs on `background_spawn`".
3. Task 2b: Task 1's own tests (e.g. `eof_without_newline`, against `swap`'s final-newline behaviour) also yield to Emacs.
4. Task 15a: the in-memory `corpus.remove_file(old)` line needs `// gate: allowed (…)`, as `workspace.rs:563` has, or the fs-write grep fails.
5. Task 15a: the folder minibuffer lists only indexed folders, so a file never moves into a dot folder and out of the index.
6. Task 5:
   - canonicalize `root`, `to_dir` and `from`'s parent, never `from`, so a symlink is moved and not resolved, possibly to outside the root;
   - `ENOSYS` also takes the hard-link fallback;
   - `symlinked_file_moves_the_link` is Linux-only, because macOS `link()` follows symlinks.
7. Task 2a: the `.cmd` grammar gains `line=<L>` for the body-line and preamble cases.
8. Task 6: open drawers are kept by line, so a drawer open inside a moved block closes. This is stated, not carried.
9. Task 11: the headless probe cannot show Windows. GPUI times a pending chord out at 1 s when the stroke carries text, and #114 showed that Windows sends text for ctrl chords. Task 16's checklist asks whether the hint appears there.
10. Task 13: "lost rows" does not exist in this sidebar; the plan now says so.
11. Task 15b: `Corpus` has only `text(rel)`. `en-search/src/text.rs` gains `files()` for `links_to`, and the file is listed.
12. Task 1 Step 0: `gh issue view` takes one number; the step is now a loop.

Ledgered, not applied:

13. Sidebar heading keys are `h:<rel>:<offset>`. After a move, an expanded heading row's key can point at a different heading. Edits already have this problem (plan 2/4). Re-keying by outline path is a later fix.
14. `Basis::Disk` is `(len, mtime)`. An external edit with the same length inside one mtime tick passes it. The write is still hash-checked and `heading_matching` checks the olpath, so the worst case is a same-path heading at the same offset, not lost data.
15. An entry built by `refresh_from_buffer` has mtime `(0, 0)`. If that tab closes without a save, the first drag in the now closed file is refused and the index refreshes. The retry works.
16. Task 12a-1 (a new module, the hooks, 10 tests) and Task 15a (11 tests after B2/B3, many retargets) are now the fullest tasks. If either runs past 30 turns, the coordinator should move its last proofs into a second brief.
17. Task 16 names no harness for timing "a cross-file refile between two closed corpus-sized files" on Windows. A release `#[ignore]` test, or a hand reading of the echo latency, is enough. The coordinator picks one.
18. With autosave on, an autosave of a dirty source that fires inside the move window makes `saving` true at the source re-check, so the move reports `Duplicated` when it could have waited. This is safe, rare (the timer runs 2 s after the last keystroke) and visible in the echo.

## Questions for the user

None of these blocks the loop; the plan is written to each default.

1. **Saving with autosave off.** A cross-file move saves both files at once even with autosave off, and that also saves any other unsaved edits in those buffers (echoed as "also saved other changes in …"). The spec's builder-check entry said "they save normally". The plan is stricter so a crash between two independent autosaves can never lose the subtree.
   - *Default:* as the plan says.
   - *Alternative, equally safe:* save only the target and leave the source's removal unsaved in its buffer.
2. **Undoing the arrival in the target** (finding 4).
   - *Default:* the undo works, the subtree goes to the kill ring, and the echo says the source no longer has it.
   - *Alternative:* refuse that undo and tell the user to refile back.
3. The plan's three open questions keep their defaults: Emacs back/forward on `M-[`/`M-]`, follow without narrowing (`follow_link_narrows` off), and `~` meaning the WSL home under a `\\wsl.localhost` root.

## Final task list

1, 2a, 2b, 3a, 3b, 4, 5, 6, 7, 8, 9, 10a-1, 10a-2, 10b, 11, 12a-1, 12a-2, **12a-3 (new)**, 12b, 13, 14, 15a, 15b, 16. That is 24 tasks; the Opus branch review is still at Task 16.
