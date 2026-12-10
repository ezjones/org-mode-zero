# emacsnext Plan 5 — Outline commands, links, sidebar drag — Implementation Plan

Loop label / slug: `plan5-outline`. High-risk (cross-file refile writes two user files, file moves rename user files): one Opus review of the branch before it lands (Task 16).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Org's structure editing in the editor (move, promote and demote a heading or subtree, a new heading on C-RET, refile with `C-c C-w`), the same moves by dragging headings in the sidebar (within a file, under another heading, onto another file or a heading in it), moving a file into another folder by dragging it, following links (`C-c C-o`, Ctrl+click: `file:` with `::` search, `id:` through the index, `http(s):` in the browser), and which-key hints after a prefix key. Every write keeps plan 4's safety: one door, a hash check before every write, Emacs locks honoured, and a subtree moved between files is never lost.

**Architecture:**
- **org-core** gets one new pure op, `move_to`, for Before/After/Into/FileTop moves. It reports which heading ranges moved, so the editor can carry their fold state. The other ops already exist from plan 1 (`promote`, `demote_subtree`, `move_up`, `extract_subtree`, `insert_heading`, …) and are reused. A link parser and an in-file search are added too. Emacs 30.2 makes goldens for both, and where it disagrees, Emacs wins.
- **org-store** gets two more door functions:
  - `save_pair`: two files, both checked before the first write, the target written first.
  - `move_file`: a rename that never overwrites and never crosses volumes.
- **org-view** gets a fold-state carry for moved headings.
- **en-editor** runs the outline commands as one undo step each.
- **en-app** does the rest:
  - `outline_move.rs`: one engine for every heading move between or inside files, open or closed. It follows the target-first order.
  - `sidebar_drag.rs`: the drop resolver, a pure port of ezwrite's.
  - `file_move.rs`: file moves and retargeting every path-keyed piece of state.
  - `links.rs`: following links.
  - `which_key.rs`: the hint panel.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0` (GPUI from `gpui-pre =0.3.11`), plan 1–4 crates. New dependencies, all already in `Cargo.lock`:
- `libc` in `org-store` (Linux, for `renameat2`);
- `windows-sys` in `org-store` under `[target.'cfg(windows)'.dependencies]` (`MoveFileExW`; use a version already in `Cargo.lock`, features `Win32_Storage_FileSystem` and `Win32_Foundation`).

Emacs 30.2 (`/usr/bin/emacs`, Org 9.7.11) runs only in `tools/` scripts to make goldens. Tests and the gate never need it.

**Spec:** `docs/superpowers/specs/2026-11-17-emacsnext-design.md`. The plan argues from these parts of it:
- "org-core" (ops);
- "en-editor" (outline ops are one undo step; links can be followed);
- "en-app" (sidebar: drag to refile/move);
- "Keys" (with the changes below);
- "Settled after the builder check": refile across files, concealed text and folds, `id:` links, refile targets include each file's top;
- "Decided by the user", and roadmap row 5 (user, 2026-11-19).

**Base:** written against plan 4's branch `loop/plan4-editing` at `d33f2b3`. Plan 4 and the UI fixes #112, #113, #115, #116 and #117 are merged to main before Task 1 starts. Those fixes change some functions this plan names:
- #112: Alt+Enter is zen in every preset; Windows properties move to `Ctrl+I`.
- #116: the narrow bar is gone; heading bullets sit in the editor gutter.
- #117: Tab toggles one level; `tab_fold` setting.
- #115: right-click Reveal on sidebar files; a per-platform argv builder.

Where one of them renamed something, follow the code on main and the plan's intent, and say so in the task report.

## Open questions for the user

Each question has a default. The plan is written to its default, so work does not wait on an answer.

1. **Back/forward keys in the Emacs preset.** The spec gives `M-←/→` to promote/demote (Org's keys). Plans 2–3 bound `M-←/→` (`alt-left/right`) to back/forward, and an `OrgEditor` row cannot share a key with a `Workspace` row (`no_shadowing`).
   - *Default:* in the Emacs preset, back moves to `M-[` and forward to `M-]` (`alt-[`, `alt-]`, which mirror macOS `Cmd+[`/`]`). The Go menu shows the new keys. Windows keeps Alt+←/→ for back and forward, and promotes with Alt+Shift+←/→.
   - Your Emacs has `C-c b` for back (a custom command), but `C-c b` is the sidebar toggle here, so it stays that.
2. **Narrowing after following a link.** Your Emacs advises `org-open-at-point`: a link that lands on a heading opens it in an indirect buffer narrowed to the subtree.
   - Here, narrowing narrows the tab itself, so the rest of that file is hidden there.
   - *Default:* follow, unfold and show the heading, without narrowing. Back returns. The setting `follow_link_narrows` (off by default) narrows instead.
3. **`~` in `file:` links on Windows.** 142 of the corpus's 202 `file:` links start `~/org/…`. On Windows with the root `\\wsl.localhost\<distro>\home\<user>\org`, Windows' own `~` is `C:\Users\<user>`, so those links would all fail.
   - *Default:* when the root is under `\\wsl.localhost\<distro>\home\<user>` (or `\\wsl$\…`), `~` means that WSL home. Otherwise it means the OS home folder.

## Builder's calls (decided here; the user can override)

- **Reuse plan 1's ops.** These are pure splice ops: `promote`, `demote`, `promote_subtree`, `demote_subtree`, `extract_subtree`, `insert_subtree`, `refile`, `insert_heading` (it inserts after the subtree at the same level: Org's `org-insert-heading-respect-content`, which the user sets) and `delete_subtree`.
  - The one new move op is `move_to(doc, idx, Dest)`. It handles Before/After/Into/FileTop, re-levels the subtree (no depth cap), and returns the moved heading ranges.
  - `M-↑/↓` run `move_to(Before(prev_sibling))` and `move_to(After(next_sibling))`, so the Org sibling rule holds: same parent AND same level, and `NoSibling` otherwise. The plan-1 `move_up`/`move_down` stay, and must equal it (oracle test).
- **Org-exact, checked by Emacs.** Like plan 4's TODO goldens, our own elisp drivers (`tools/org-golden-outline.el`, `tools/org-golden-link.el`) run Emacs 30.2 `--batch -Q` over inputs we write. Their output is committed as test expectations:
  - outline ops: `org-do-promote`, `org-promote-subtree`, `org-move-subtree-up`, `org-insert-heading-respect-content`, `org-refile`, …;
  - link parsing: `org-element-link-parser`;
  - link search: `org-link-search`.
  Where Emacs disagrees with a rule here, Emacs wins and the task report says so. Example: Org's `org-blank-before-new-entry` default, `auto`, may add a blank line before a new heading.
- **Which line a command acts on** (Org's behaviour):
  - Promote/demote and move apply only when the point is on a headline line.
  - In the Emacs preset, `M-←/→` on a body line do Org's fallback, backward-word and forward-word.
  - The subtree and move commands on a body line say `Not on a heading`.
  - New heading and refile act on the heading that owns the line. In the preamble, new heading inserts a level-1 heading at the preamble's end, and refile says `Not on a heading`.
- **Where the point lands.** The point keeps its place in the text it was in. Moved text carries the point with it; a promote or demote shifts it by the stars added or removed.
- **Narrowed views.** An op whose splices reach outside the narrowed byte range is refused with `Cannot move past superior level or boundary` (Org's text). That covers moving the narrow root, and a new heading on the root that would land outside it. Ops inside the narrowed subtree keep the narrowing.
- **Fold state follows headings.** A moved subtree keeps every heading's fold state, and so does the sibling block it jumped over. Promote and demote keep fold state. A subtree that arrives in an open buffer from another file arrives folded (Org shows a refiled entry folded). Undo does not restore fold state (plan 4's rule). It shows the edited place.
- **Refile picker.** `C-c C-w` opens the minibuffer (plan 3's completing-read), not the Telescope overlay.
  - Candidates are `<file>/<outline path>`, plus `<file>` for the file's top (the subtree becomes a level-1 heading at the end). The moved subtree's own headings are left out.
  - Scope setting `refile_scope`: `file` (default, as the spec says: current file, all levels) or `folder` (every indexed file).
  - History `org-refile`.
- **The cross-file protocol (spec: "Refile across files"), made exact for every case.** The rule: *the subtree is on disk in the target before its removal can reach disk in the source.*
  - Before the first write, both files are checked: not lossy, not read-only, no pause, no Emacs lock, not saving, disk equal to what the op was computed from, and the write guard.
  - The four cases are in the table in "Shared interfaces".
  - An open file is always changed in its buffer and then saved through plan 4's `save_file`. A file that is open in a tab is never written through the door directly.
  - **Cross-file moves save both files at once, even with `autosave` off.** The move is the user's command to put the subtree in the other file. Saving an open file also saves the other unsaved edits in that buffer, and the echo says so: `(also saved other changes in <name>)`.
  - This is stricter than the spec's "they save normally". Two independent autosaves could write the source's removal before the target's insert, and a crash between them would lose the subtree.
- **Undo.**
  - An outline op in a buffer is one undo step.
  - A cross-file move has no single undo. Each open buffer's half is one undo step in that buffer, and a file written through the door has no undo. The way back is to refile back, which goes through the same checks.
  - Undoing the source half alone duplicates the subtree but never loses it.
  - Undoing the target half alone (in an open target) would leave the subtree in neither file on disk. So the target's insert is an `EditKind::Arrival` step: undoing it puts the removed subtree on that editor's kill ring and the clipboard, as a kill does, and echoes Messages' "undo arrival" text. Redo or paste brings it back (Task 12a-3).
  - A file move has no undo; drag it back.
- **Stale offsets never pick the heading.** A sidebar row's offset comes from the index, which follows a dirty buffer up to 2 s late. Repeated titles are common in journals, so a write never finds its heading by "first equal outline path". Every heading reference carries its `Basis`:
  - for an open file, the editor version the offsets were taken from;
  - for a closed file, the index entry's `(len, mtime)`.

  A move whose basis no longer matches is refused (`The outline changed; nothing was moved` or `<name> changed on disk; nothing was moved`), and the index refreshes. Starting a sidebar drag refreshes a dirty file's index entry from its buffer, so the basis is current by the time of the drop.
- **Sidebar drag** (ezwrite's resolver, ported as a pure function).
  - **Heading rows.** The top quarter of a heading row means Before, the bottom quarter After (below that heading's subtree), and the middle Into (last child).
  - **Other drops of a heading.** A heading dropped on a file row goes to that file's top. A drop on itself, inside its own subtree or on a folder row is no target: no mark is drawn and nothing happens.
  - **Files.** A file dropped on a folder row moves into that folder. A file dropped on the empty area below the last row moves to the root.
  - **Not dragged in plan 5.** Folders are not dragged. No drag starts while the filter hides rows.
  - **Editor gutter.** There is no drag handle in the editor in plan 5. #116's gutter bullets stay click-to-narrow.
- **File moves.**
  - Only within the root, and only into an existing folder.
  - The rename never replaces: `renameat2(RENAME_NOREPLACE)` on Linux, with `hard_link` and `remove_file` when the filesystem lacks it; `MoveFileExW` with no flags on Windows; `hard_link` and `remove_file` on other Unix.
  - A move across volumes is refused, from the OS error. It is never done as copy and delete.
  - A file with an Emacs lock, a conflict pause or a save in flight is refused.
  - The bytes do not change, so the open tab, its `FileState`, fold memory, navigation history, sidebar state, index and search corpus all follow the new path.
  - **Note:** the user's Emacs runs with lock files turned off. An Emacs buffer visiting a moved file is not detected, and saving it in Emacs writes the old path again. The index then shows both files.
- **Links.**
  - **Org files.** `file:` and `pdf:` paths are relative to the linking file's folder, and `~` follows open question 3. A `.org` file opens in a tab, and `::search` runs there.
  - **Other files.** A non-Org file opens with the system's default app only when its extension is on an allow-list of documents and media (Task 10b). Any other file is revealed in the file manager (#115), never run.
  - **Web links.** `http(s):` opens the browser through an argv with no shell (`explorer.exe <url>`, `open <url>`, `xdg-open <url>`), never `cmd /c start`.
  - **`id:` links.** The open tabs' live documents are searched first, then the index. An ID listed in `duplicate_ids` says so.
  - **Internal links.** `[[*Heading]]`, `[[#custom-id]]` and `[[target]]` use the same search as `::`.
  - **Never run.** `elisp:`, `shell:`, `video:`, `message:`, `denote:` and every other type say `Links of type <kind>: are not followed yet`. Nothing is ever executed.
  - **Search rules** mirror Org with `org-link-search-must-match-exact-headline` set to `t`. Following a link never creates a heading (Org's default, `query-to-create`, would offer to), and a fuzzy search that matches no target, `#+NAME` or headline is an error, not a word search. The goldens are made with that value.
  - A literal path that does not exist and contains `%XX` is tried once percent-decoded. Some corpus links come from a Notion export.
- **Which-key.** After a prefix key, a panel lists the possible next keys: three columns, `<key>  <command name>`, and `... +prefix` for a key that leads further. The values follow the user's `which-key` config: delay 1.5 s, three columns, a two-space separator, the `... ` prefix marker, descriptions cut at 40 characters.
  - GPUI drops a pending chord after 1 s when the prefix is also a binding or a text key (`PENDING_INPUT_TIMEOUT`). Task 11 probes this; if a prefix does not survive 1.5 s, the default delay becomes 800 ms.
  - Settings `which_key` (default `true`) and `which_key_delay_ms`.
- **Keys** follow the table below.
  - Windows takes Word/OneNote's outline keys: Alt+Shift+←/→ promote/demote the subtree, Alt+Shift+↑/↓ move it. Follow link is `F12` (no `Ctrl+C`/`Ctrl+X` prefix is allowed there).
  - macOS uses Ctrl+Cmd+arrows, because Alt+(Shift)+←/→ are word motion and selection there. It keeps `C-c C-w` and `C-c C-o`, as it keeps `C-c C-t`.
  - Heading-only promote and demote have Emacs keys only; other presets reach them through M-x.
- **Menus.** Edit gains `New Heading`, `Move Subtree Up`, `Move Subtree Down`, `Promote Subtree`, `Demote Subtree` and `Refile…`. Go gains `Follow Link`. File gains `Move File…`. Labels come from `key_label`.
- **`file:` links after a file move** (the roadmap leaves this to the builder). Links in other files are not rewritten, so nothing is written beyond the rename. Most of the corpus's `file:` links are absolute `~/org/downloads/…` paths to non-Org files, and `id:` links do not depend on paths. After a move, the echo counts the `file:` links that still point to the old place, and `M-x list-links-to-moved-file` lists them.
- **Not in plan 5** (see "Notes for later plans"): cut/copy/paste subtree (`C-c C-x C-w/M-w/C-y`), refile-copy, `C-u C-c C-w` jump, refiling a region of several headings, dragging folders, dragging in the editor, rewriting links.

## Global Constraints

Plans 1–4's constraints stay binding: CLAUDE.md "Rules", "Plan 2 rules", "Plan 3 rules" and "Plan 4 (editing) rules". Restated and added:

- **One door for user files.**
  - **Writes.** A user file's bytes reach disk only through `org_store::save` and `org_store::save_pair`, both of which write in `crates/org-store/src/atomic.rs`.
  - **Renames.** A rename happens only in `org_store::move_file`, in the new `crates/org-store/src/rename.rs`.
  - **The gate grep.** `tools/gate.sh`'s fs-write grep allows exactly `crates/org-index/src/cache.rs`, `crates/en-app/src/app_data.rs`, `crates/org-store/src/atomic.rs` and `crates/org-store/src/rename.rs`. Its pattern also catches `renameat2` and `MoveFileEx`. Task 5 changes the grep and CLAUDE.md's writer list together.
- **The hash check is never skipped.**
  - **Closed files.** An op on a file that is not open loads it once (`org_store::load`), computes the new text from that load, and saves with `Expect::File(that load's disk)`. A change on disk in between is a conflict, and nothing is written.
  - **Open files.** An op on an open file changes the buffer (`OrgEditor::apply_moved`/`apply`), and the buffer reaches disk only through plan 4's `save_file`. A file open in a tab is never written by `org_store::save` from outside `save_file`.
- **Emacs locks and pauses.** A move or refile that would write a file with an Emacs lock, a conflict or lock pause, a pending deletion or a save in flight is refused before the first write of the operation. "Save anyway" never applies to moves.
- **Never lost.** In a cross-file move the subtree reaches disk in the target before its removal can reach disk in the source, in all four open/closed cases. A failure after the target write leaves the subtree in both files, and the echo says so (`<title> is now in both …`). No path deletes the subtree from the source while the target lacks it on disk. A buffer change is computed from the live text in the same main-thread turn it is applied, after re-checking the basis; a stale splice is never applied.
- **The heading is the one the user pointed at.** Every heading reference carries a `Basis`, and a move whose basis no longer matches the text is refused. Offsets are never re-found by outline path for a write.
- **File moves.**
  - Inside the root only, into a folder that exists.
  - No overwrite, enforced by the OS rename, never by checking and then renaming.
  - No crossing volumes and no copy fallback.
  - The guard check applies to both paths.
  - The index, corpus, open tab, file state, fold memory, navigation history and sidebar state follow the new path.
  - The watcher's event for the old path never raises the deleted bar on the moved tab.
  - No save of the moved file starts while its rename runs: `save_file` queues it and it runs after, on the file's path then.
- **Undo.** Each outline op in a buffer is one undo step. Undo restores bytes, not fold or narrow state, and shows the edited place. Undoing a cross-file arrival puts the subtree on the kill ring and says so.
- **Org's rules.**
  - The sibling rule: same parent AND same level, so moving `deep` down in `* A\n*** deep\n** mid\n` gives `NoSibling`.
  - No depth cap.
  - Line endings and the BOM are kept, and a subtree moved into a CRLF file takes CRLF.
  - The point never sits before the BOM.
- **Fold state.** A move keeps each moved heading's fold state, a subtree arriving from another file arrives folded, and a narrowed view refuses ops that reach outside it.
- **Links never execute anything.**
  - `http(s)` goes to the browser as one argv element, with no shell.
  - Non-Org files open only from the extension allow-list; everything else is revealed.
  - `elisp:`, `shell:` and unknown types are never run.
  - Tests use the injectable opener and never spawn a process.
- **Keys.**
  - Every new command is in `en-ext`'s tables for all three presets ("—" allowed).
  - `no_conflicts`, `no_shadowing` and `no_prefix_clash` pass in every preset.
  - No Windows row begins with `ctrl-x` or `ctrl-c`.
  - `alt-enter` stays zen (#112).
  - Emacs preset: Org's new-heading (`org-meta-return`) must not take `M-RET`; use `C-RET` / `C-c RET` (#112).
- **Tests never write outside a tempdir.** Every writing line, every `create_dir_all` and every `set_permissions` line ends `// gate: allowed`. `EMACSNEXT_WRITE_GUARD=1` is read at run time. Tests never touch `~/org` or the Windows Documents\org folder.
- **Per-keystroke work is unchanged.** An outline command may do the one O(lines) row rebuild that a fold change does. Building refile candidates for more than `SYNC_MAX` (2,000) items, and every disk read, runs on `background_spawn`.
- **Headless tests** use `#[gpui_kit::test]` and assert on text, offsets, rows, file bytes and echo text, never font metrics. Sidebar drag tests call the drag entry points (`sidebar_hover`, `sidebar_drop`) directly; they never simulate pixel drags.
- **Every task:** test first (Expected: FAIL), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. Task 16 runs `tools/gate.sh --full`.

## Review Focus

For the one Opus review of the branch (Task 16). Most likely to bite first.

1. **A subtree moved between files is never lost.** This covers every open/closed combination, a locked or conflicted file on either side, and a failure between the two writes (an unwritable source folder). It also covers the source's autosave racing the target's save while both are open.
   → Task 4 `pair_second_fails_after_first_written`, `pair_preflight_refuses_locked_second`; Task 12a-1 `closed_source_unwritable_dir_duplicates`; Task 12a-2 `open_target_save_fails_source_untouched`, `open_source_locked_refuses`; Task 12a-3 `both_open_source_removal_waits_for_target_save`, `typing_in_source_during_target_save_duplicates`, `undo_arrival_keeps_subtree`.
2. **The heading moved is the one the user pointed at.** This covers a sidebar drag in a dirty buffer with repeated titles, a file changed in Emacs after it was indexed, and a refile candidate from a buffer that changed while the minibuffer was open.
   → Task 9 `index_rebuild_resets_indexed_version`; Task 12a-1 `stale_buffer_basis_refused`, `disk_changed_since_index_refused`; Task 14 `drag_in_dirty_buffer_with_repeated_titles`.
3. **No write without the check, and no door write to an open file.** → Task 12a-1 `same_file_closed_door_write_checks_hash`; Task 12a-2 `open_file_never_door_written`; the gate grep.
4. **A file move never overwrites and never crosses volumes,** even when the name appears between the check and the rename. The open tab follows: it saves to the new path and gets no deleted bar.
   → Task 5 `rename_noreplace_refuses_existing`, `move_across_devices_refused`; Task 15a `move_open_file_no_deleted_bar`, `open_tab_saves_to_new_path`, `autosave_during_move_waits`.
5. **Org's structure rules.** Sibling rule, re-leveling with no cap, blank lines and final newlines, CRLF/BOM, `C-RET` placement. All are as Emacs 30.2 does them.
   → Task 2a/2b `outline_goldens_match_emacs`; Task 1 `move_to_into_equals_refile`, `move_down_deep_is_no_sibling`.
6. **Fold state and undo.** M-↓ on a folded subtree keeps it folded and keeps the jumped-over sibling's state. Undo is one step and shows the place. A narrowed view refuses outside moves.
   → Task 6 `swap_carries_folds`; Task 8 `move_keeps_folds`, `undo_move_is_one_step`, `narrowed_root_move_refused`.
7. **Links never execute.** `elisp:`, `shell:` and an `.exe` `file:` link never reach the opener as an open. A URL with `&` stays one argv element.
   → Task 10b `elisp_link_never_runs`, `exe_link_reveals_not_opens`, `url_with_ampersand_one_arg`.
8. **Keys per preset.** Emacs back/forward moved, no shadowing, `alt-enter` still zen, C-RET makes a heading, Windows keeps no `ctrl-c`/`ctrl-x` prefix. → Task 7 `outline_keys_per_preset`, `emacs_back_forward_moved`, `windows_has_no_ctrl_x_or_ctrl_c_prefix`.
9. **Which-key never eats a chord.** A prefix still dispatches after the hint shows, and `C-g` dismisses the hint. → Task 11 `prefix_survives_hint`, `hint_lists_next_keys`.

---

## Shared interfaces

### org-core (Tasks 1, 3a, 3b; no GPUI, no dependencies)

```rust
// crates/org-core/src/ops/move_to.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dest { Before(usize), After(usize), Into(usize), FileTop }  // heading indices of the same document; FileTop = level 1 at the end (as RefileTarget::FileTop)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved { pub from: std::ops::Range<usize>, pub to: usize } // old heading indices `from` now start at new index `to`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveOp { pub op: OpResult, pub moved: Vec<Moved> }
pub fn move_to(doc: &Document, idx: usize, dest: Dest) -> Result<MoveOp, OpError>;
pub fn insert_at(doc: &Document, dest: Dest, subtree: &str, level: usize) -> Result<OpResult, OpError>; // another document's subtree; converts line endings
// crates/org-core/src/ops/edit.rs
pub fn insert_todo_heading(doc: &Document, caret: usize) -> Result<OpResult, OpError>;
// crates/org-core/src/ops/splice.rs
pub fn map_offset(splices: &[Splice], p: usize) -> usize;  // where offset p lands after the splices
// crates/org-core/src/outline.rs
pub fn headline_on_line(o: &Outline, offset: usize) -> Option<usize>;  // Some(i) when offset is on headline i's own line
pub fn heading_matching(o: &Outline, text: &str, offset: usize, olpath: &[String]) -> Option<usize>; // the headline starting exactly at offset, if its outline path equals olpath
// OpError gains IntoOwnSubtree: message "Cannot refile to position inside the tree or region" (Org's text)
```

`move_to` rules:
- Let `i..e` be `idx`'s subtree, as heading indices (`e = subtree_end_idx`). The landing index is `k`:
  - `Before(t)`: `t`;
  - `After(t)` and `Into(t)`: `subtree_end_idx(t)`;
  - `FileTop`: `headlines.len()`.
- The new root level is `t.level` for Before/After, `t.level + 1` for Into, and 1 for FileTop.
- `k` strictly inside `i..e`, or `Into(idx)`, is `Err(IntoOwnSubtree)`.
- `k == i` or `k == e` re-levels in place, with `moved` empty. If the level is unchanged too, it is a no-op: `splices` and `moved` are empty and `caret` is the root's `line_start`.
- `k < i`: `moved = [{from: i..e, to: k}, {from: k..i, to: k + (e - i)}]`.
- `k > e`: `moved = [{from: i..e, to: k - (e - i)}, {from: e..k, to: i}]`.
- The caret keeps its place relative to the root's line start.
- Bytes come from the existing `place`/`prepare` helpers in `refile.rs`, made `pub(crate)`. No line-ending conversion happens inside one document.

```rust
// crates/org-core/src/link.rs (Tasks 3a, 3b)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkTarget {
    File { path: String, search: Option<String> },   // file:, pdf:, and paths starting / ./ ../ ~/ or a drive letter
    Id { id: String, search: Option<String> },
    Web(String),                                      // http:// and https:// only
    Internal(String),                                 // *Heading, #custom-id, target text
    Other { kind: String, rest: String },
}
pub fn parse_link(raw: &str) -> LinkTarget;          // raw = the link's path bytes as written; Org's backslash escapes undone
pub fn org_triple(t: &LinkTarget) -> (String, String, Option<String>); // (type, path, search-option) as org-element names them; for the goldens
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchHit { Heading(usize), Offset(usize) }
pub fn find_search(doc: &Document, search: &str) -> Result<SearchHit, String>; // Err is the echo text (Org's wording from the goldens)
```

### org-store (Tasks 4, 5; no GPUI)

```rust
// crates/org-store/src/lib.rs (Task 4)
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Side { First, Second }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairResult { Both(Disk, Disk), FirstOnly { first: Disk, error: SaveError }, Neither { side: Side, error: SaveError } }
pub fn save_pair(first: &SaveRequest, second: &SaveRequest) -> PairResult;
// crates/org-store/src/rename.rs (Task 5) — the only file that renames a user file
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError { Exists(PathBuf), OtherVolume, Locked(EmacsLock), Protected(String), OutsideRoot, NotFound, Io(String) }
pub fn move_file(from: &Path, to_dir: &Path, root: &Path) -> Result<PathBuf, MoveError>; // returns to_dir/<file name>
pub(crate) fn rename_noreplace(from: &Path, to: &Path) -> std::io::Result<()>;
```

`save_pair` does these steps in order, all in one synchronous call:

1. Preflight both requests with `save`'s own checks: lossy, then the guard, then the lock, then `verify == Same`. The first failure returns `Neither { side, error }`, and nothing is written.
2. Call `save(first)`. An error returns `Neither { side: First, error }`.
3. Call `save(second)`. An error returns `FirstOnly { first: disk, error }`.
4. Otherwise return `Both`.

The first request is always the target.

`move_file` does these steps in order:

1. If `EMACSNEXT_WRITE_GUARD` is `"1"` and either path fails `check_not_protected`, return `Protected`.
2. `from` must exist (else `NotFound`).
3. `from` and `to_dir` must be inside the canonical `root`, and `to_dir` must be a directory (else `OutsideRoot`).
4. If `emacs_lock(from)` finds a lock, return `Locked`.
5. If `to` exists (checked with `symlink_metadata`), return `Exists(to)`. This early check only gives a friendlier message.
6. Call `rename_noreplace`:
   - `AlreadyExists` gives `Exists`;
   - `EXDEV`, or Windows error 17 (`ERROR_NOT_SAME_DEVICE`), gives `OtherVolume`;
   - anything else gives `Io`.

### org-view (Tasks 6, 10a-1)

```rust
// crates/org-view/src/fold.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadFold { pub local: Local /* plus any per-heading state #117 added to View, moved in here */ }
impl View {
    pub fn head_folds(&self, heads: std::ops::Range<usize>) -> Vec<HeadFold>;
    pub fn set_head_folds(&mut self, doc: &Document, lines: &Lines, sets: &[(usize, Vec<HeadFold>)]) -> RowsChange; // one row rebuild
}
// crates/org-view/src/display.rs (Task 10a-1)
impl Styler { pub fn link_at(&mut self, doc: &Document, lines: &Lines, offset: usize) -> Option<InlineObject>; } // the Link object with raw.start <= offset < raw.end
```

### en-editor (Tasks 8, 9, 10a-1)

```rust
impl OrgEditor {
    pub fn apply_moved(&mut self, m: org_core::MoveOp, cx: &mut Context<Self>) -> bool; // EditKind::Op; carries each Moved block's HeadFold; refuses outside a narrowing
    pub fn fold_heads(&mut self, heads: std::ops::Range<usize>, cx: &mut Context<Self>); // Task 12a-2: an arriving subtree is folded
    pub fn apply_arrival(&mut self, op: org_core::OpResult, note: String, cx: &mut Context<Self>) -> bool; // Task 12a-3: EditKind::Arrival; `note` is echoed when this step is undone
}
pub enum EditKind { /* plan 4's variants */ Arrival } // Task 12a-3: never merges; undoing it puts the removed text on the kill ring and echoes its note
pub enum EditorEvent { /* plan 4's variants */ OutlineChanged, Refile { heading: usize }, FollowLink { target: String } }
```

### en-app (Tasks 9–15b)

```rust
// crates/en-app/src/outline_move.rs (Tasks 12a-1, 12a-2, 12a-3)
#[derive(Debug, Clone, PartialEq, Eq)] pub enum Basis { Buffer(u64), Disk { len: u64, mtime: (u64, u32) } }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct HeadingRef { pub path: PathBuf, pub offset: usize, pub olpath: Vec<String>, pub basis: Basis } // path absolute
#[derive(Debug, Clone, PartialEq, Eq)] pub enum DestRef { Before(HeadingRef), After(HeadingRef), Into(HeadingRef), FileTop { path: PathBuf, basis: Basis } }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum MoveOutcome { Moved, Unchanged, Refused(String), Duplicated(String) }
impl Workspace {
    pub fn move_heading(&mut self, from: HeadingRef, to: DestRef, cx: &mut Context<Self>) -> Task<MoveOutcome>;
    pub fn buffer_heading_ref(&self, path: &Path, idx: usize, cx: &App) -> Option<HeadingRef>;     // from the open editor, Basis::Buffer(version)
    pub fn indexed_heading_ref(&self, rel: &Path, offset: usize, cx: &App) -> Option<HeadingRef>;  // from the index entry (Task 9's indexed_version decides the basis)
}
// crates/en-app/src/saving.rs: Why gains Refile (like Command, but silent; never paused for composing)
// crates/en-app/src/workspace.rs (Task 9): indexed_version: BTreeMap<PathBuf, u64> — the editor version an index entry was built from
// crates/en-app/src/sidebar_drag.rs (Task 13) — pure
pub enum Pointer { Nothing, Row { index: usize, frac: f32 }, Below }
pub enum HeadingDrop { Before { rel: PathBuf, offset: usize }, After { rel: PathBuf, offset: usize }, Into { rel: PathBuf, offset: usize }, FileTop { rel: PathBuf } }
pub enum DropAction { MoveHeading { rel: PathBuf, offset: usize, to: HeadingDrop }, MoveFile { rel: PathBuf, to_dir: PathBuf } }
pub enum Mark { None, Line { boundary: usize, depth: usize }, Into { row: usize } }
pub struct DropPlan { pub action: DropAction, pub mark: Mark }    // Pointer derives Debug, Clone, Copy, PartialEq (it holds an f32); the others also derive Eq
pub fn can_drag(rows: &[Row], key: &str, filter: &Filter) -> bool;
pub fn resolve(rows: &[Row], from_key: &str, pointer: Pointer) -> Option<DropPlan>;
impl Workspace { pub fn sidebar_hover(&mut self, key: &str, over: Option<usize>, p: Pointer, cx: &mut Context<Self>); pub fn sidebar_drop(&mut self, over: Option<usize>, cx: &mut Context<Self>) -> Task<MoveOutcome>; } // Task 14
// crates/en-app/src/file_move.rs (Tasks 15a, 15b)
impl Workspace { pub fn move_file_to(&mut self, rel: &Path, to_dir: &Path, cx: &mut Context<Self>) -> Task<Result<PathBuf, String>>; } // rel paths; Ok = new rel
pub fn links_to(files: &[(PathBuf, Arc<str>)], root: &Path, home: &Path, target: &Path) -> Vec<(PathBuf, usize)>; // (rel, offset) of file: links resolving to target
// crates/en-app/src/links.rs (Tasks 10a-1, 10a-2, 10b)
impl Workspace {
    pub fn follow_link(&mut self, from: &Path, target: &str, window: &mut Window, cx: &mut Context<Self>);
    pub fn set_opener(&mut self, f: Rc<dyn Fn(Vec<String>) -> Result<(), String>>); // tests; reuse #115's hook if it added one
}
pub fn link_home(root: &str) -> Option<String>;         // `\\wsl.localhost\<d>\home\<u>` or `\\wsl$\…` prefix of root
pub fn opens_externally(path: &Path) -> bool;           // the extension allow-list
// JumpTo gains Search(String): find_search on the opened document, then jump
// crates/en-ext/src/lib.rs (Task 11)
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Hint { pub key: String, pub label: String, pub prefix: bool }
pub fn hints(p: Preset, pending: usize, candidates: &[(&str, &str)]) -> Vec<Hint>; // (full keys, command id) → next stroke, M-x name or "... +prefix"; sorted by key
```

**The four cross-file cases** (`T` = target, `S` = source; *buffer* = open in a tab, *disk* = not open). Every case first runs the preflight on both sides, off the UI thread for disk reads. A *buffer* side must have:
- no pause and no deletion pending;
- not lossy, not read-only, not saving;
- `verify(path, expect) == Same` and a fresh `org_store::emacs_lock(path) == None`, both read off the UI thread (never the cached `FileState.lock`, which only refreshes on focus, at open and while polling);
- a basis that matches.

A *disk* side is loaded once; then its basis is checked, then `emacs_lock`, then lossy, then the guard.

| T | S | steps after the preflight |
|---|---|---|
| disk | disk | `save_pair(T, S)` on the background executor. `FirstOnly` → `Duplicated`. |
| disk | buffer | `save(T)` through the door. On `Ok`, apply the removal to S's buffer (one undo step) and `save_file(S, Why::Refile)`. If S's save does not return `Saved`, the result is `Duplicated` (T has the subtree on disk, and S's disk still has it). |
| buffer | disk | Apply the insert to T's buffer (it arrives folded) and `save_file(T, Why::Refile)`. Only on `Saved`, `save(S)` through the door with the expect from S's preflight load. If T's save is not `Saved`, S is untouched and the result is `Duplicated` (unsaved in T's buffer, still in S). If S's write fails, the result is `Duplicated`. |
| buffer | buffer | Apply the insert to T and `save_file(T, Why::Refile)`. Only on `Saved`, apply the removal to S and `save_file(S, Why::Refile)`. S's buffer is not touched before T's save lands, so S's autosave cannot write the removal early. |

**Buffer changes are computed live.** Each change to a buffer is computed from that buffer's live document and applied in the same main-thread turn, right after re-checking `version() == ` the version captured at preflight, not `saving`, and no pause. A mismatch before the target is on disk gives `Refused`; a mismatch after it gives `Duplicated`, and the source is left as it is. A splice computed against older text is never applied.

**Waiting.** A `save_file(T, Why::Refile)` that returns anything but `Saved` is not waited on. That includes `Paused` because an autosave started after the preflight. The outcome is then the "is now in T (not saved: …) and still in S" message.

**A file opened during a move.** Just before dispatching each door write, the engine re-checks `find_tab` on the main thread. A file opened since the preflight makes that step `Refused` (before the target write) or `Duplicated` (after it). A tab that opens while a door write is already running read the disk either before or after the write; its next save is hash-checked, so nothing is overwritten.

A same-file move: an open file is `apply_moved` in its buffer, then saved normally (autosave). A closed file is load, then `move_to`, then `save` with the load's expect.

### Messages (exact text)

| When | Echo text |
|---|---|
| moved within a file (refile, drag) | `Moved <title>` |
| moved to another file | `Moved <title> to <file name>` (+ ` (also saved other changes in <name>)` when a saved buffer had other edits) |
| failure after the target write | `<title> is now in both <target name> and <source name>: <source name> was not saved (<reason>)` |
| target buffer save not landed | `<title> is now in <target name> (not saved: <reason>) and still in <source name>` |
| undo arrival (the target's half undone) | `Undo removed <title>, which was moved here from <source name>; it is on the kill ring (<paste key>)` (`<paste key>` = `key_label(editor::paste)`) |
| lock / pause / lossy / saving | `<name> is being edited in Emacs; nothing was moved` · `<name> has unresolved changes on disk; nothing was moved` · `<name> is not UTF-8 and is read-only; nothing was moved` · `<name> is being saved; try again` |
| basis mismatch | `The outline changed; nothing was moved` (buffer) · `<name> changed on disk; nothing was moved` (disk) |
| into own subtree | `Cannot refile to position inside the tree or region` |
| narrowed boundary, no sibling | `Cannot move past superior level or boundary` |
| file moved | `Moved <name> to <folder>/` (root: `Moved <name> to the top folder`) |
| file move refused | `<folder>/<name> already exists; nothing was moved` · `<name> is on another drive than <folder>; nothing was moved` · `<name> is being edited in Emacs; nothing was moved` · `<name> is being saved; try again` · `<name> is being opened; try again` |
| links after a move | `<n> file: links still point to the old place of <name> (M-x list-links-to-moved-file)` |
| no link | `No link found` |
| link type | `Links of type <kind>: are not followed yet` |
| id | `Cannot find entry with ID "<id>"` · `ID "<id>" is in <n> places; went to the first` |
| missing file | `<path> does not exist` |
| revealed, not opened | `<name> is shown in the file manager, not opened (only documents and media open from links)` |
| bad URL | `Not opening <url>: it has characters a link may not have` |
| opener failed | `Could not open <target>: <error>` |
| search miss | the goldens' text (Org's `No match for fuzzy expression: <s>` and its siblings) |

### The key tables (Task 7; "—" = no row in that preset; several keys = several rows, the first is the label)

**New editor commands (context `OrgEditor`, `in_mx: true`; menu ones `enabled: HasTab`, else `Always`):**

| id | name | Emacs | Windows | macOS | menu |
|---|---|---|---|---|---|
| `editor::promote` | `org-do-promote` | `alt-left` | — | — | — |
| `editor::demote` | `org-do-demote` | `alt-right` | — | — | — |
| `editor::promote_subtree` | `org-promote-subtree` | `alt-shift-left` | `alt-shift-left` | `ctrl-cmd-left` | Edit/76 `Promote Subtree` |
| `editor::demote_subtree` | `org-demote-subtree` | `alt-shift-right` | `alt-shift-right` | `ctrl-cmd-right` | Edit/78 `Demote Subtree` |
| `editor::move_subtree_up` | `org-move-subtree-up` | `alt-up`, `alt-k` | `alt-shift-up` | `ctrl-cmd-up` | Edit/72 `Move Subtree Up` |
| `editor::move_subtree_down` | `org-move-subtree-down` | `alt-down`, `alt-j` | `alt-shift-down` | `ctrl-cmd-down` | Edit/74 `Move Subtree Down` |
| `editor::insert_heading` | `org-insert-heading-respect-content` | `ctrl-enter`, `ctrl-c enter` | `ctrl-enter` | `cmd-enter` | Edit/70 `New Heading` +sep |
| `editor::insert_todo_heading` | `org-insert-todo-heading-respect-content` | `ctrl-shift-enter`, `alt-shift-enter` | `ctrl-shift-enter` | `cmd-shift-enter` | — |
| `editor::refile` | `org-refile` | `ctrl-c ctrl-w` | `ctrl-shift-r` | `ctrl-c ctrl-w` | Edit/80 `Refile…` |
| `editor::follow_link` | `org-open-at-point` | `ctrl-c ctrl-o` | `f12` | `ctrl-c ctrl-o` | Go/25 `Follow Link` |

**Changed rows:** `app::back` Emacs `alt-[` (was `alt-left`), and `app::forward` Emacs `alt-]` (was `alt-right`). Windows and macOS keep theirs.

**New Workspace commands (context `Workspace`, `in_mx: true`):**
- `app::move_file`, `move-file`: no keys; File/35 `Move File…`; `HasTab`.
- `app::links_to_moved`, `list-links-to-moved-file`: no keys; `Always`.

Menus after Task 7:
- **File:** `Open File…` · `Open Folder…` · ─ `Save` · `Close Tab` · `Move File…` · ─ `Settings` · ─ `Quit`.
- **Edit:** `Undo` · `Redo` · ─ `Cut` · `Copy` · `Paste` · `Select All` · ─ `Find` · `Find in Files` · ─ `New Heading` · `Move Subtree Up` · `Move Subtree Down` · `Promote Subtree` · `Demote Subtree` · `Refile…`.
- **Go:** `Back` · `Forward` · `Follow Link` · ─ `Go to Heading` · ….

---

## File map

| File | Role | Task |
|---|---|---|
| `crates/org-core/src/{ops/move_to.rs, ops/edit.rs, ops/splice.rs, ops/refile.rs, outline.rs}`, `tests/move_to.rs` | `move_to`, `insert_at`, TODO heading, helpers | 1, 2b |
| `tools/org-golden-outline.{sh,el}`, `crates/org-core/tests/golden/outline/*`, `tests/outline_golden.rs` | Emacs goldens for outline ops | 2a, 2b |
| `crates/org-core/src/link.rs`, `tests/link.rs`, `tools/org-golden-link.{sh,el}`, `tests/golden/link/*` | link parse and search | 3a, 3b |
| `crates/org-store/src/{lib.rs, rename.rs}`, `Cargo.toml`, `tests/pair.rs`, `tests/rename.rs`; `tools/gate.sh`; `CLAUDE.md` | two-file save, the rename door | 4, 5 |
| `crates/org-view/src/{fold.rs, display.rs}`, `tests/carry_ops.rs` | fold carry, `link_at` | 6, 10a-1 |
| `crates/en-ext/src/lib.rs`, `tests/keys.rs`; `crates/en-editor/src/actions.rs`; `crates/en-app/src/commands.rs` | keys, actions, menus, hints | 7, 11 |
| `crates/en-editor/src/{outline.rs (new), editor.rs}`, `tests/outline.rs` | outline commands | 8 |
| `crates/en-app/src/{refile_ui.rs (new), outline_move.rs (new), saving.rs, workspace.rs, settings.rs, settings_page.rs}`; `crates/en-editor/src/{edit.rs, undo.rs}` (`Arrival`) | refile, the move engine | 9, 12a-1, 12a-2, 12a-3, 12b |
| `crates/en-app/src/{links.rs (new), workspace.rs}` | following links | 10a-1, 10a-2, 10b |
| `crates/en-app/src/which_key.rs (new)` | hint panel | 11 |
| `crates/en-app/src/{sidebar_drag.rs (new), sidebar.rs, workspace.rs}` | drag resolver and UI | 13, 14, 15b |
| `crates/en-app/src/{file_move.rs (new), embark.rs, nav.rs, view_memory.rs, saving.rs}`, `crates/en-editor/src/editor.rs` (`set_path`), `crates/en-search/src/text.rs` (`Corpus::files`) | file moves | 15a, 15b |
| `crates/en-app/tests/{outline_cmds.rs, refile.rs, refile_across.rs, refile_open.rs, refile_both_open.rs, refile_folder.rs, links.rs, links_id.rs, links_external.rs, which_key.rs, sidebar_drag.rs, drag_ui.rs, file_move.rs, file_move_ui.rs}` | app tests | 9–15b |
| `docs/perf.md`, `CLAUDE.md` | timings, plan 5 rules | 1, 16 |

---

## Part A — core and the doors (no GPUI)

### Task 1: org-core — `move_to`, `insert_at`, TODO heading, helpers

**Files:**
- Create: `crates/org-core/src/ops/move_to.rs`, `crates/org-core/tests/move_to.rs`
- Modify:
  - `crates/org-core/src/ops/{mod.rs, edit.rs, splice.rs, refile.rs}` (make `place`/`prepare` `pub(crate)`), `crates/org-core/src/outline.rs`, `crates/org-core/tests/ops.rs` (`error_messages_exist`);
  - `CLAUDE.md`: add a "Plan 5 (outline) rules" section, one line per Global Constraint.

**Interfaces:**
- Consumes: plan 1's ops and `Document`.
- Produces: everything in the org-core block except `link.rs`.
  - `insert_todo_heading` inserts as `insert_heading` does, with `<stars> <KW> `. `KW` is the first active keyword of the sequence the current heading's keyword belongs to, else the first sequence's first active keyword. With no TODO keywords it returns `NoTodoKeywords`.
  - `map_offset`: an offset inside a removed range maps to that splice's start plus its insert length when the offset is at the removed range's end, else to the splice's start. An insert at `p` pushes `p` after it.

- [ ] **Step 0:** Check the base. `git log --oneline main` must show plan 4's merge, and `for n in 112 113 115 116 117; do gh issue view $n --json state -q .state; done` must print `CLOSED` five times (`gh issue view` takes one number). If not, stop and tell the coordinator.
- [ ] **Step 1: Write the failing tests** (`tests/move_to.rs`):
  - `move_to_before_relevels`: `"* A\n** a1\n* B\n"`, `move_to(1, Before(0))` gives `"* a1\n* A\n* B\n"` and `moved == [{from: 1..2, to: 0}, {from: 0..1, to: 1}]`.
  - `move_to_after_subtree`: `"* A\n** a\n* B\n** b\n* C\n"`, `move_to(0, After(2))` gives `"* B\n** b\n* A\n** a\n* C\n"` and `moved == [{from: 0..2, to: 2}, {from: 2..4, to: 0}]`.
  - `move_to_into_equals_refile`: on the journal fixture `org_fixtures::journal(200_000, 3)`, for 50 (heading, target) pairs, the text of `move_to(i, Into(t))` equals that of `refile(doc, line_start(i), RefileTarget::Heading(t))`. `FileTop` equals `RefileTarget::FileTop`.
  - `move_up_down_equal_plan1`: on the same fixture, `move_to(i, Before(prev_sibling))` equals `move_up` and `After(next_sibling)` equals `move_down` for every heading that has the sibling.
  - `move_down_deep_is_no_sibling`: `"* A\n*** deep\n** mid\n"`. Heading 1 has `next_sibling == None`, so the editor's down command (Task 8) is `NoSibling`. Here, assert `next_sibling` is None.
  - `into_own_subtree_refused`: `move_to(0, Into(1))` on `"* A\n** a\n"` is `Err(IntoOwnSubtree)`, and so is `Into(0)`.
  - `noop_is_empty`: `move_to(1, After(0))` where 1 is already right after 0's subtree at the same level gives empty splices and empty `moved`.
  - `in_place_relevel`: `"* A\n* B\n"`, `move_to(1, Into(0))` gives `"* A\n** B\n"` with `moved` empty.
  - `no_depth_cap`: Into a level-40 heading gives level 41.
  - `crlf_and_bom_kept`: a BOM + CRLF file. Moves keep `\r\n` and the BOM stays at byte 0.
  - `eof_without_newline`: moving the last subtree (no final newline) before the first gives text in which every line ends `\n`, except that the file's own final-newline state is kept.
  - `insert_at_before_converts_newlines`: a CRLF subtree goes into an LF document `Before(0)` and comes out as LF.
  - `insert_todo_heading_first_keyword`: with `#+TODO: NEXT WAIT | DONE` the insert is `* NEXT `; on a `WAIT` heading in a file with two sequences, the keyword is that sequence's first.
  - `map_offset_cases`: an insert before, a removal spanning, an offset at a removal end.
  - `headline_on_line_and_matching`: a body line gives None. `heading_matching` with the wrong path gives None, even at the right offset.
  - In `tests/ops.rs`, `error_messages_exist` covers `IntoOwnSubtree`.
- [ ] **Step 2:** Run `cargo test -p org-core --test move_to`. Expected: FAIL.
- [ ] **Step 3:** Implement in the files above. `move_to` builds one removal and one insert in the same document, as `refile` does, and computes `moved` from the rules.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): move_to with moved ranges, insert_at, TODO heading, helpers`.

### Task 2a: Emacs goldens for outline ops (driver, cases, comparison)

**Files:**
- Create: `tools/org-golden-outline.sh`, `tools/org-golden-outline.el`, `crates/org-core/tests/golden/outline/<case>.{before.org,cmd,after.org}`, `crates/org-core/tests/outline_golden.rs`
- Modify: `.gitattributes` (`crates/org-core/tests/golden/outline/* -text`)

**Interfaces:**
- Consumes: Task 1, and plan 4's `tools/org-golden.{sh,el}` as the model.
  - The shell script is a copy, with the same environment: temp `HOME` and `XDG_CACHE_HOME`, `LC_ALL=C TZ=UTC`, `timeout 60 /usr/bin/emacs --batch -Q -l org`, `</dev/null`. In the driver, lock, backup and auto-save files are off, and `y-or-n-p` and `yes-or-no-p` are stubbed to return nil and record the prompt. A case that prompts writes `<case>.error` with `prompt: <text>`, so nothing can wait on stdin.
- Produces:
  - `.cmd` lines: `heading=<N> op=<op>`, or `line=<L> op=<op>` (1-based line, the point at its start) for the body-line and preamble cases. `op` is one of `promote`, `demote`, `promote-subtree`, `demote-subtree`, `up`, `down`, `insert-heading`, `insert-todo-heading`, `refile:<M>` (under heading M) or `refile-top`.
  - **The driver.** It goes to heading N, as plan 4's does, and calls `org-do-promote`, `org-do-demote`, `org-promote-subtree`, `org-demote-subtree`, `org-move-subtree-up`, `org-move-subtree-down`, `org-insert-heading-respect-content` or `org-insert-todo-heading-respect-content`. For a refile it calls `(org-refile nil nil (list "t" (buffer-file-name) nil <pos of heading M>))`, or `(list "f" (buffer-file-name) nil nil)` for the top.
  - **Driver bindings.** It binds `org-bookmark-names-plist nil`, so no bookmark is saved, and `org-refile-keep nil`. It then writes the buffer to `.after.org`.
  - **Errors.** A `user-error` writes `<case>.error` with the message instead.
  - **Our side.** `run_outline_golden(before, cmd) -> Result<String, String>` maps each op to what Task 8's command will call: `promote`, `demote`, `promote_subtree`, `demote_subtree`, `move_to(Before(prev_sibling))`/`After(next_sibling)` or `NoSibling`, `insert_heading`, `insert_todo_heading`, `move_to(Into(M))`/`FileTop`. Errors compare as "both error", not by text.

- [ ] **Step 1:** Write about 24 cases. Every input is written fresh for this repo. They cover:
  - promote a child; promote a top-level heading (error);
  - demote a heading with children (only the heading moves); demote a subtree; promote a deep subtree;
  - up/down simple; up/down with blank lines between subtrees; down on the last subtree with no final newline;
  - down on `*** deep` before `** mid` (error, sibling rule); up in a CRLF file; down in a BOM file;
  - insert heading on a heading with children, on a body line, in the preamble, at EOF without a final newline, and between headings separated by blank lines (Org's `auto` blank line);
  - insert TODO heading with `#+TODO: NEXT | DONE`;
  - refile under a heading (it becomes the last child, re-leveled), refile when the target is before the source, refile with children, refile to the top, refile with blank lines around.
- [ ] **Step 2:** Run `tools/org-golden-outline.sh`. Every case gets an `.after.org` or an `.error`. Check CRLF with `xxd`, and that no lock or backup file appeared. Commit the goldens.
- [ ] **Step 3: Write the comparison test** `outline_goldens_match_emacs`. Every case must match, except the cases listed in a `KNOWN_DIFFS: &[&str]` constant. Each listed case has a one-line comment saying what Emacs does differently. A case listed but matching fails the test too, so the list cannot go stale.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. The task report lists each `KNOWN_DIFFS` entry.
- [ ] **Step 5:** Commit `test(core): Emacs 30.2 goldens for outline ops`.

### Task 2b: org-core — outline ops match Emacs

**Files:**
- Modify: `crates/org-core/src/ops/{move_to.rs, edit.rs, relevel.rs, refile.rs}` as the diffs require, `crates/org-core/tests/outline_golden.rs` (`KNOWN_DIFFS` emptied), plus `tests/ops.rs` and `tests/refile.rs` where a plan-1 expectation was not Org's

**Interfaces:**
- Consumes: Task 2a's `KNOWN_DIFFS`.
- Produces: `KNOWN_DIFFS` holds only cases waiting on the user (below). Example: if Emacs adds a blank line before a new heading under `org-blank-before-new-entry` `auto`, `insert_heading` does so too (the rule: when the heading it follows has a blank line before it).
  - A plan-1 test that disagrees with Emacs is changed to Emacs's bytes, and the commit message names it. So is a Task 1 test (for example `eof_without_newline`, if Emacs gives the moved file a final newline).
  - A difference that is a product call goes to the user instead: keep the case in `KNOWN_DIFFS` with a comment naming the question, and ask with `tools/board.sh wait` after the commit. The gate stays green, and Task 8's tests assert the op's bytes as they are now. Example: Org moving a subtree's trailing blank lines differently from plan 1's swap.

- [ ] **Step 1:** For each `KNOWN_DIFFS` case, write a focused unit test in `tests/move_to.rs` or `tests/ops.rs` with Emacs's bytes. Expected: FAIL.
- [ ] **Step 2:** Fix the op. Task 1's oracle tests (`move_to_into_equals_refile`, `move_up_down_equal_plan1`) must still pass; if Emacs changes `refile`, both sides change together.
- [ ] **Step 3:** Run `tools/gate.sh`. Expected: `gate: passed`, with `KNOWN_DIFFS` empty or holding only the cases asked of the user.
- [ ] **Step 4:** Commit `fix(core): outline ops write what Emacs 30.2 writes`.

### Task 3a: org-core — link parsing, with Emacs goldens

**Files:**
- Create: `crates/org-core/src/link.rs`, `crates/org-core/tests/link.rs`, `tools/org-golden-link.{sh,el}`, `crates/org-core/tests/golden/link/parse.{org,txt}`
- Modify: `crates/org-core/src/lib.rs`, `.gitattributes`

**Interfaces:**
- Consumes: nothing new.
- Produces:
  - `LinkTarget`, `parse_link` and `org_triple`.
  - **The driver's `parse` mode.** It visits each `[[` in `parse.org` and runs `org-element-link-parser`. It writes `type<TAB>path<TAB>search-option` per link (`-` for none) to `parse.txt`.
  - **`parse.org`.** About 40 links written fresh. It covers:
    - plain types: `id:`, `id:x::*h`, `https:…&q=1%20x`, `http:`;
    - file links: `file:a.org`, `file:a.org::*Head`, `file:a.org::#cid`, `file:a.org::12`, `file:a.org::some text`, `file:~/org/x.pdf`, `file:a%20b.org`, `./rel.org`, `../up.org`, `/abs.org`, `~/home.org`, `C:/win.org`, `pdf:x.pdf::3`;
    - internal links: `*Heading`, `#custom`, `target`, `[[Two words]]`;
    - other types: `elisp:(x)`, `shell:ls`, `video:…`, `message:…`, `denote:…`, `mailto:a@b`;
    - escapes: `\]` and `\\` inside a link.

- [ ] **Step 1: Write the failing tests:**
  - `parse_matches_emacs`: for each line of `parse.txt`, `org_triple(&parse_link(raw))` equals Emacs's triple. Emacs's type names are mapped once in `org_triple`: `fuzzy`, `custom-id`, `file`, `id`, `https`, ….
  - `web_is_only_http_https`: `mailto:` and `ftp:` are `Other`.
  - `percent_kept_literal`: `file:a%20b.org` has path `a%20b.org`, whatever Emacs says about it (the decoding fallback is the app's, Task 10a-1).
- [ ] **Step 2:** Run `tools/org-golden-link.sh parse` and commit `parse.txt`. Run `cargo test -p org-core --test link`. Expected: FAIL.
- [ ] **Step 3:** Implement `parse_link`. Where Emacs disagrees with the variant list in Shared interfaces (for example how `pdf:` is typed), Emacs's triple wins in `org_triple`, and the variant stays as close as possible to what Task 10 needs.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): Org link parsing, checked against org-element`.

### Task 3b: org-core — in-file search for `::search` and internal links

**Files:**
- Modify: `crates/org-core/src/link.rs`, `crates/org-core/tests/link.rs`, `tools/org-golden-link.el` (`search` mode)
- Create: `crates/org-core/tests/golden/link/search.{org,cmd,txt}`

**Interfaces:**
- Consumes: Task 3a.
- Produces:
  - `SearchHit` and `find_search`.
  - **The driver's `search` mode.** It binds `org-link-search-must-match-exact-headline` to `t` and stubs `y-or-n-p`/`yes-or-no-p` to nil, as Task 2a's driver does. For each line `s` of `search.cmd` it goes to `point-min` and runs `(org-link-search s)`. It writes the 1-based line number of the point and whether it is at a heading (`<line> heading`/`<line> text`), or `error: <message>`.
  - **`search.org`.** It has headings with TODO keywords, priorities, tags and statistics cookies (`[1/3]`), two equal titles, a `:CUSTOM_ID:`, a `<<target>>`, a `#+NAME:` line and plain text.
  - **`search.cmd`.** It holds `*Title` for each kind, `*title` (case), `#cid`, `12`, `target`, `name`, `plain words`, `*Missing`, and `/regex/`.
  - `find_search` gives `Heading(i)` or `Offset(o)` at the same line Emacs reached. An Emacs error gives `Err(<message>)`.
  - **Line numbers are not a search.** `org-link-search` treats `12` as fuzzy text; the golden records what it does. A `file:` option of digits only is a line number, which Org handles before `org-link-search` (`org-link-open-as-file`). That rule lives in Task 10a-1, not in `find_search`.

- [ ] **Step 1:** Write `search_matches_emacs`: for each case, the line of `find_search`'s hit and its kind equal Emacs's, and an Emacs error is an `Err` with Emacs's message text. Run `tools/org-golden-link.sh search`, then commit the goldens. Expected: FAIL.
- [ ] **Step 2:** Implement. If Emacs does a plain-text search for some form, so does `find_search`, starting from the file's start as the driver does. `/regex/` returns `Err("Regex searches are not supported yet")` if Emacs succeeds with it, and the report says so.
- [ ] **Step 3:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 4:** Commit `feat(core): link search as org-link-search does it`.

### Task 4: org-store — `save_pair`, the two-file write

**Files:**
- Create: `crates/org-store/tests/pair.rs`
- Modify: `crates/org-store/src/lib.rs`

**Interfaces:**
- Consumes: plan 4's `save`, `verify`, `emacs_lock`, guard.
- Produces: `Side`, `PairResult` and `save_pair`, as in Shared interfaces. The preflight reuses `save`'s own check steps, factored into a private `check(req) -> Result<(), SaveError>` that `save` calls too.

- [ ] **Step 1: Write the failing tests.** Everything is in a `TempDir`, the first and second files are in different subfolders, and every writing line ends `// gate: allowed`.
  - `pair_writes_both`: two loaded files, new texts. The result is `Both`, and the bytes on disk are the new texts.
  - `pair_preflight_refuses_locked_second`: a dangling `.#second.org` symlink. The result is `Neither { side: Second, error: Locked(_) }`, and the first file's bytes and mtime are unchanged.
  - `pair_preflight_refuses_conflicted_second`: the second file is changed behind its back. The result is `Neither { side: Second, .. }`, and the first is unchanged.
  - `pair_first_conflict_writes_nothing`.
  - `pair_second_fails_after_first_written`: after loading, set the second file's folder to 0555 (`set_permissions … // gate: allowed`, restored at the end). `verify` still reads, but the temp file cannot be created. The result is `FirstOnly { error: Io(_) }`, the first holds its new text, and the second its old one.
  - `pair_refuses_lossy_and_protected`: `lossy: true` on either side, and the guard on the second (`~/org/.emacsnext-guard-test/x.org`, `Expect::Absent`), give `Neither`, with nothing written and no directory created.
- [ ] **Step 2:** Run `cargo test -p org-store --test pair`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(store): save_pair — two files, both checked first, target written first`.

### Task 5: org-store — `move_file`, the no-clobber rename door

**Files:**
- Create: `crates/org-store/src/rename.rs`, `crates/org-store/tests/rename.rs`
- Modify:
  - `crates/org-store/{Cargo.toml, src/lib.rs}`. Add `libc` under `[target.'cfg(target_os = "linux")'.dependencies]` and `windows-sys` under `[target.'cfg(windows)'.dependencies]`, both at versions already in `Cargo.lock`.
  - `tools/gate.sh`: allow `crates/org-store/src/rename.rs`, and add `renameat2|MoveFileEx` to the pattern.
  - `CLAUDE.md`: the writer list names `crates/org-store/src/rename.rs` (renames only, through `org_store::move_file`).

**Interfaces:**
- Consumes: `emacs_lock`, `check_not_protected`.
- Produces: `MoveError`, `move_file` and `rename_noreplace`, as in Shared interfaces.
  - **Paths.** Canonicalize `root`, `to_dir` and `from`'s parent, then join `from`'s file name. Never canonicalize `from` itself, so a symlink is moved and not resolved.
  - **Linux:** `libc::renameat2(AT_FDCWD, from, AT_FDCWD, to, RENAME_NOREPLACE)`. On `EINVAL` or `ENOSYS` (the filesystem or kernel lacks it), `std::fs::hard_link(from, to)` and then `remove_file(from)`.
  - **Other Unix:** the `hard_link` pair.
  - **Windows:** `MoveFileExW(from, to, 0)`.
  - Never `std::fs::rename`, and never copy and delete.

- [ ] **Step 1: Write the failing tests.** Every file is in a `TempDir` used as the root, and writing lines end `// gate: allowed`.
  - `moves_into_subfolder`: `root/a.org` to `root/sub/` gives `Ok(root/sub/a.org)`. The bytes are identical and `root/a.org` is gone.
  - `refuses_existing`: `root/sub/a.org` already exists. The result is `Err(Exists(_))`, and both files keep their bytes.
  - `rename_noreplace_refuses_existing` (crate-internal, in `rename.rs`): call `rename_noreplace` straight onto an existing file. It gives `AlreadyExists`, and both files are intact. This is the race: no early check runs here.
  - `refuses_locked`: a dangling `.#a.org` gives `Err(Locked(_))`. Nothing moved, and the lock link is untouched.
  - `refuses_outside_root`: `to_dir` outside `root`, and `from` outside `root`, give `OutsideRoot`.
  - `refuses_missing_and_not_a_dir`: these give `NotFound` and `OutsideRoot`.
  - `guard_refuses_protected`: with the guard set, moving from a tempdir into `~/org/.emacsnext-guard-test/` gives `Protected` (the folder does not exist and is not created).
  - `move_across_devices_refused` (Linux): one tempdir under `/dev/shm` and one under `std::env::temp_dir()`, with root `/`. When their `st_dev` differ, the result is `Err(OtherVolume)` and the file stays. When they are equal, the test prints `skipped: same device` and returns.
  - `symlinked_file_moves_the_link` (Linux): moving a symlink moves the link, not its target.
- [ ] **Step 2:** Run `cargo test -p org-store --test rename`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Also run `tools/run-windows.sh --build`, which compiles the `MoveFileExW` path. Expected: it builds.
- [ ] **Step 5:** Commit `feat(store): move_file — rename that never overwrites or crosses volumes`.

### Task 6: org-view — fold state carried across moves

**Files:**
- Create: `crates/org-view/tests/carry_ops.rs`
- Modify: `crates/org-view/src/fold.rs`, `crates/org-view/src/lib.rs`

**Interfaces:**
- Consumes: Task 1's `Moved`.
- Produces: `HeadFold`, `View::head_folds` and `View::set_head_folds`.
  - `HeadFold` holds every per-heading fold field `View` has on main. After #117 that may be more than `Local`; read `View`'s fields and move each per-heading one in.
  - `set_head_folds` writes the states and rebuilds the rows once, as a fold change does.
  - Open drawers are kept by line (`View.open`), not by heading. A drawer open inside a moved block closes, as after any edit there. That is the stated behaviour; no drawer state is carried.

- [ ] **Step 1: Write the failing tests:**
  - `swap_carries_folds`: in `"* A\nx\n* B\ny\n"`, A is folded and B open.
    - Read `head_folds(0..1)` and `head_folds(1..2)`, then apply `move_to(0, After(1))` through `Document::edit`, `Lines::apply` and `View::apply_edit`, then `set_head_folds` with the `moved` targets.
    - Now B (index 0) is open, showing `y`, and A (index 1) is folded, hiding `x`.
  - `set_head_folds_rebuilds_rows`: folding a heading through `set_head_folds` hides its body rows.
  - `narrow_survives_child_swap`: narrowed to `* R`, swap its two children. The view is still narrowed to R, and its rows show both children.
- [ ] **Step 2:** Run `cargo test -p org-view --test carry_ops`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(view): carry fold state across subtree moves`.

## Part B — editor commands, links, hints

### Task 7: en-ext — outline, refile, link and move keys in all three presets; menus

**Files:**
- Modify: `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/keys.rs`, `crates/en-editor/src/actions.rs`, `crates/en-app/src/commands.rs`, and the tests that press `alt-left`/`alt-right` for back/forward in the Emacs preset (`crates/en-app/tests/{mb_commands.rs, search_overlay.rs, tabs.rs}` and `en-ext/tests/keys.rs:215`; grep again on main)

**Interfaces:**
- Consumes: the key tables above, and the post-#112 table on main.
- Produces:
  - the commands, rows and menu places in the tables;
  - GPUI actions for each `editor::` id (handlers come in Tasks 8–10a-1);
  - `app::move_file` and `app::links_to_moved` actions (handlers in Task 15a/15b; until then they echo `Not available yet`).

- [ ] **Step 1: Write the failing tests** (`tests/keys.rs`):
  - `outline_keys_per_preset`: every row of the table, in every preset.
  - `emacs_back_forward_moved`: Emacs `app::back` is `alt-[` and `app::forward` is `alt-]`. No Emacs `Workspace` row is `alt-left` or `alt-right`, and Windows still has them.
  - `alt_enter_still_zen`: `app::toggle_zen` keeps `alt-enter` in every preset (#112).
  - `windows_has_no_ctrl_x_or_ctrl_c_prefix`: still passes with the new rows.
  - `no_conflicts`, `no_shadowing`, `no_prefix_clash` and `check_keys`: pass for all presets.
  - `edit_menu_outline_items`: Edit lists the six new items in order, with `New Heading` after a separator. Labels come from `key_label`: `C-RET`-style for Emacs, `Ctrl+Enter` for Windows (whatever `format_keys` prints today).
  - `go_and_file_menus`: Go has `Follow Link` at 25, and File has `Move File…` at 35.
  - `escape_meta_promotes`: `meta_command(Emacs, "left") == Some("editor::promote")`.
  - Update the back/forward tests in en-app to press `alt-[` in the Emacs preset.
- [ ] **Step 2:** Run `cargo test -p en-ext`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(keys): outline, refile, link and file-move commands in every preset`.

### Task 8: en-editor — outline commands, one undo step each

**Files:**
- Create: `crates/en-editor/src/outline.rs`, `crates/en-editor/tests/outline.rs`
- Modify: `crates/en-editor/src/{editor.rs, lib.rs}`

**Interfaces:**
- Consumes: Tasks 1, 2b, 6, 7, and plan 4's `OrgEditor::apply`.
- Produces:
  - `apply_moved`, `fold_heads` and `EditorEvent::OutlineChanged`.
  - **Handlers.** `promote`, `demote`, `promote_subtree`, `demote_subtree`, `move_subtree_up`, `move_subtree_down`, `insert_heading`, `insert_todo_heading`, following "Builder's calls" (which line, where the point lands, narrowing). Every successful op emits `OutlineChanged`.
  - **Errors.** An `OpError` echoes `message()` through `EditorEvent::Message`.
  - **Read-only.** A read-only editor refuses with plan 4's `Buffer is read-only`.
  - **`apply_moved` steps.**
    1. Refuse with `Cannot move past superior level or boundary` when narrowed and any splice reaches outside the narrowed range, or when a new heading would land at the range's end at the root's level or above.
    2. Take `head_folds` of each `Moved.from`.
    3. `apply(op.splices, op.caret, EditKind::Op)`.
    4. `set_head_folds` at each `Moved.to`.
  - **Point after promote and demote.** It is `map_offset(splices, point)`, so the point keeps its place in the text.

- [ ] **Step 1: Write the failing tests** (`tests/outline.rs`; `#[gpui_kit::test]`, keys pressed in the Emacs preset unless a test says otherwise):
  - `promote_demote_heading_only`: `alt-right` on `** b` in `"* a\n** b\n*** c\n"` gives `*** b` with `c` unchanged. `alt-left` back gives the original bytes.
  - `subtree_relevel`: `alt-shift-right` re-levels b and c.
  - `body_line_alt_left_is_word_motion`: on a body line, `alt-left` moves the point one word back and leaves the text unchanged.
  - `move_keeps_folds`: `"* A\nx\n* B\ny\n"`, A folded. `alt-down` on A gives `"* B\ny\n* A\nx\n"`, A is still folded, B is still open, and the point is on A's line.
  - `promote_keeps_folds`: a folded child that is promoted stays folded.
  - `move_down_deep_is_no_sibling`: `"* A\n*** deep\n** mid\n"`, `alt-down` on `deep`. The echo is `Cannot move past superior level or boundary` and the text is unchanged.
  - `move_on_body_line_not_on_heading`: echo `Not on a heading`.
  - `undo_move_is_one_step`: `alt-down`, then `ctrl-/`. The bytes equal the original, the edited place is shown, and `is_dirty()` is false.
  - `narrowed_root_move_refused`: narrowed to A. `alt-down` on A gives the boundary message and no change. `alt-down` on A's first child (with a sibling) moves it and the view is still narrowed.
  - `insert_heading_ctrl_enter`: on a folded `* A` with children, `ctrl-enter` inserts the new heading after A's subtree (the bytes per Task 2b's goldens). The point is after `* `, and the new heading's row is visible.
  - `insert_heading_crlf_and_bom`: the newline is CRLF and the BOM stays.
  - `insert_todo_heading_keys`: `ctrl-shift-enter` and `alt-shift-enter` insert `* TODO `.
  - `read_only_refuses`: in a lossy buffer, `alt-down` echoes `Buffer is read-only` and the bytes are unchanged.
  - `keys_per_preset`: Windows `alt-shift-up` and macOS `ctrl-cmd-up` move the subtree. `ctrl-enter` (Windows) and `cmd-enter` (macOS) insert a heading.
- [ ] **Step 2:** Run `cargo test -p en-editor --test outline`. Expected: FAIL.
- [ ] **Step 3:** Implement in `outline.rs` as an `impl OrgEditor` block, with the action listeners registered where `editor.rs` registers the others.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): move, promote, demote and C-RET as single undo steps`.

### Task 9: en-app — refile within the file (`C-c C-w`); the sidebar follows outline ops at once

**Files:**
- Create: `crates/en-app/src/refile_ui.rs`, `crates/en-app/tests/refile.rs`, `crates/en-app/tests/outline_cmds.rs`
- Modify: `crates/en-app/src/{workspace.rs, saving.rs, lib.rs}`, `crates/en-editor/src/outline.rs` (the `editor::refile` handler emits `EditorEvent::Refile { heading }`; it gives `Not on a heading` in the preamble)

**Interfaces:**
- Consumes: Task 8; plan 3's `completing_read` and `Request`; plan 4's `refresh_from_buffer`.
- Produces:
  - **The picker.** On `EditorEvent::Refile`, `refile_ui::open` builds a `Request` with:
    - prompt `Refile to: `, history `org-refile`;
    - candidates: one `<file name>` (`Payload::Path`, meaning the file's top), then each heading `<file name>/<olpath joined by />` (`Payload::Heading`) with the TODO keyword and tags as the annotation;
    - the moved subtree's own headings left out.
    The candidates come from the editor's live document. Accepting runs `move_to(heading, Into(t))`, or `FileTop`, through `apply_moved`, with echo `Moved <title>`.
  - **The basis.** The accept hook checks that the editor's `version()` still equals the version captured when the request was built. Otherwise: `The outline changed; nothing was moved`.
  - **`Workspace.indexed_version`.** This is the editor version each index entry was built from:
    - set at open, when the index entry's `(len, mtime)` equals `Opened.disk`, to the editor's version then;
    - otherwise `refresh_from_buffer` runs at open, and the version is set when it lands;
    - each `refresh_from_buffer` and `refresh_after_save` records the version of the text it used when its entry lands. They and `entry_landed` are private to `saving.rs` on plan 4's branch: make them `pub(crate)` and pass the version through `entry_landed`.
    - **cleared when the index is read from disk.** `index_done` replaces every entry from disk, open files' included (startup files can open before the first index lands, and a `todo_keywords` change re-runs it). It clears `indexed_version`, then runs `refresh_from_buffer` for every open tab, which sets the version again when it lands.
    - A path with no `indexed_version` entry gives `indexed_heading_ref(..) == None` (Task 12a-1), and a drop or refile from it echoes `The outline changed; nothing was moved`.
  - **`OutlineChanged`** calls `refresh_from_buffer(path)` at once, so the sidebar shows the new order without waiting for the 2 s tick.

- [ ] **Step 1: Write the failing tests:**
  - `refile_into_heading` (`tests/refile.rs`): `"* A\n* B\n** b\n* C\n"`, point on A, `ctrl-c ctrl-w`, type `B`, accept `x.org/B`. The text is `"* B\n** b\n** A\n* C\n"`, the echo is `Moved A`, and one `ctrl-/` restores the bytes.
  - `refile_to_file_top`: accept `x.org`. A becomes a level-1 heading at the end.
  - `own_subtree_not_listed`: on A with child `a`, there is no candidate `x.org/A` or `x.org/A/a`.
  - `refile_stale_version_refused`: open the picker, then edit the buffer through `run_command`/`apply` from the test before accepting. The echo is `The outline changed; nothing was moved` and the text holds only the test's edit.
  - `refile_keys_per_preset`: Windows `ctrl-shift-r`, macOS `ctrl-c ctrl-w`.
  - `sidebar_follows_move_at_once` (`tests/outline_cmds.rs`): `alt-down` on A, then `run_until_parked` with no clock advance. The sidebar rows under the file are in the new order.
  - `indexed_version_tracks_buffer`: after `alt-down`, `run_until_parked` gives `indexed_version[path] == editor.version()`.
  - `index_rebuild_resets_indexed_version`: a dirty open tab, then re-run the index (as a `todo_keywords` change does). Right after `index_done`, the path has no `indexed_version`. After parking, it equals `editor.version()` again, and the index entry's headings are the buffer's.
- [ ] **Step 2:** Run `cargo test -p en-app --test refile --test outline_cmds`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): refile within the file; the sidebar follows outline ops at once`.

### Task 10a-1: following links inside the root (`C-c C-o`, Ctrl+click): internal and `file:` Org links

**Files:**
- Create: `crates/en-app/src/links.rs`, `crates/en-app/tests/links.rs`
- Modify:
  - `crates/org-view/src/display.rs` (`Styler::link_at`) and `crates/org-view/tests/` (one test);
  - `crates/en-editor/src/{outline.rs, editor.rs}`: the `follow_link` handler, and a Ctrl/Cmd press on a link in `press`;
  - `crates/en-app/src/{workspace.rs (JumpTo::Search), lib.rs}`.

**Interfaces:**
- Consumes: Tasks 3a, 3b and 7; `open_at`, `open_file`, `visit`.
- Produces:
  - **`Styler::link_at`.** It uses the cached chunk objects, heading titles included.
  - **The editor.**
    - `editor::follow_link` emits `FollowLink { target }`. The target is the link's `target` bytes, or the whole `raw` range for a bare URL. With no link at the point it echoes `No link found`.
    - A press with `e.modifiers.secondary()` (Ctrl on Windows and Linux, Cmd on macOS) on a link emits `FollowLink`. It does not move the point and sets no drag anchor. On anything that is not a link, it is a plain press.
  - **`Workspace::follow_link`.** It parses with `parse_link` and records a navigation visit before leaving.
    - **`Internal(s)`:** `find_search` in the current document, then jump.
    - **`File { path, search }`:**
      - The path is resolved against the linking file's folder; `~/` is `link_home(root)` or the OS home.
      - If the path does not exist and holds `%XX`, the decoded path is tried once.
      - A path ending `.org` is opened with `open_at(path, JumpTo::Search(s))`, or `open_file` when there is no search. `JumpTo::Search` runs `find_search` on the opened document. A missing file echoes `<path> does not exist`.
      - A search of digits only (`::12`) is a line number, as in `org-link-open-as-file`: `JumpTo::Point` at that line's start (the last line if the file is shorter). It never goes to `find_search`. An internal `[[12]]` is a fuzzy search, as in Org.
      - Other files echo `Links to non-Org files are not followed yet` until Task 10b.
    - **`Id`, `Web` and `Other`:** these echo `Links of type <kind>: are not followed yet` until Tasks 10a-2 and 10b.
  - **`link_home`** is pure, on the root's string form.

- [ ] **Step 1: Write the failing tests** (`tests/links.rs`; the root is a tempdir):
  - `file_link_with_heading_search`: `ctrl-c ctrl-o` on `[[file:sub/c.org::*Two]]` lands on `* Two` in `root/sub/c.org`. `[[./sub/c.org::12]]` lands on line 12. `alt-[` (back) returns to the link.
  - `ctrl_click_follows_and_keeps_point`: a secondary-click on the link follows it, and the linking file's point is unchanged.
  - `file_link_relative_to_linking_file`: from `sub/c.org`, `[[file:../a.org]]` opens `root/a.org`.
  - `percent_fallback`: `[[file:my%20notes.org]]` opens `my notes.org` when no `my%20notes.org` exists.
  - `missing_file`: the echo is `<path> does not exist`, and no tab opens.
  - `internal_star_link`: `[[*Two]]` in the same file jumps there. A miss echoes the goldens' message.
  - `no_link_found`: `ctrl-c ctrl-o` on plain text.
  - `follow_keys_per_preset`: Windows `f12`, macOS `ctrl-c ctrl-o`.
  - `link_home_wsl` (pure): `link_home(r"\\wsl.localhost\<distro>\home\<user>\org") == Some(r"\\wsl.localhost\<distro>\home\<user>")`, `\\wsl$\…` likewise, and `C:\Users\<user>\org` gives `None`.
  - `link_at_heading_title` (`org-view/tests`): a link in a heading title is found, and an offset just past `]]` is not.
- [ ] **Step 2:** Run `cargo test -p en-app --test links -p org-view`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): follow internal and file: links`.

### Task 10a-2: en-app — `id:` links, and the narrow-on-follow setting

**Files:**
- Create: `crates/en-app/tests/links_id.rs`
- Modify: `crates/en-app/src/{links.rs, settings.rs, settings_page.rs}`

**Interfaces:**
- Consumes: Task 10a-1; `Index::resolve_id`, `duplicate_ids`; `open_heading`.
- Produces:
  - **`Id { id, search }`:**
    - the open editors' live documents are searched first (`Document::id`, file-level drawer included);
    - then the index's `resolve_id`;
    - a heading opens with `open_heading(.., narrow = settings.follow_link_narrows)`, and a file-level ID opens the file;
    - a `search` part runs `find_search` after landing;
    - if the ID is in `duplicate_ids`, the echo says so.
  - **The setting** `follow_link_narrows` (bool, default `false`), on the Settings page with plan 4's settings, and in `customize-variable`. It applies to every link that lands on a heading.

- [ ] **Step 1: Write the failing tests** (`tests/links_id.rs`):
  - `c_c_c_o_follows_id_to_other_file`: `a.org` has `[[id:X][go]]` and `b.org` has `* T` with `:ID: X`. `ctrl-c ctrl-o` makes `b.org` active with the point on `* T`, and back returns.
  - `id_in_dirty_buffer_uses_live_offset`: `b.org` is open, and `* NEW\n` is typed at its top (not saved). Following lands on `* T`'s live `line_start`.
  - `file_level_id_opens_file`: an ID in the file-level drawer before the first heading.
  - `duplicate_id_says_so`: the same ID in two files gives the echo, landing in the first.
  - `unknown_id`: echo `Cannot find entry with ID "nope"`.
  - `follow_narrows_when_set`: with the setting on, the target tab is narrowed to `* T`; with it off (the default), it is not.
- [ ] **Step 2:** Run `cargo test -p en-app --test links_id`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): follow id: links through live buffers and the index`.

### Task 10b: en-app — links that leave the app: the browser, other files, `pdf:`, other types

**Files:**
- Create: `crates/en-app/tests/links_external.rs`
- Modify: `crates/en-app/src/links.rs`, and the module where #115 put its per-platform argv builder (find it on main: `grep -rn "explorer.exe" crates/en-app/src`)

**Interfaces:**
- Consumes: Tasks 10a-1 and 10a-2; #115's reveal command, its argv builder and its platform type.
- Produces:
  - **`open_argv(platform, target) -> Vec<String>`,** beside #115's reveal builder and on its platform type: Windows `["explorer.exe", target]`, macOS `["open", target]`, Linux `["xdg-open", target]`.
  - **`set_opener`:** the injectable runner, defaulting to a detached `std::process::Command` spawn. If #115 already added a hook, reuse it under its own name.
  - **`Web(url)`:** refused when the URL has whitespace, a control character or `"`. Otherwise the opener gets `open_argv`.
  - **`File`/`pdf:` with a non-Org path:**
    - missing: `<path> does not exist`;
    - `opens_externally(path)`: `open_argv`;
    - else: #115's reveal, with the "shown in the file manager" echo.
  - **The allow-list:** `pdf png jpg jpeg gif webp svg bmp tif tiff heic txt md csv json html htm epub mobi doc docx xls xlsx ppt pptx odt ods odp rtf mp3 m4a wav ogg flac mp4 mov mkv webm avi`, compared without case.
  - **`Other`:** stays `Links of type <kind>: are not followed yet`, and the opener is never called.

- [ ] **Step 1: Write the failing tests** (the opener records each argv; nothing is spawned):
  - `web_link_opens_browser`: `[[https://example.org/a?b=1&c=2%20x][x]]` gives exactly one call, `[<platform opener>, "https://example.org/a?b=1&c=2%20x"]` (`url_with_ampersand_one_arg`).
  - `open_argv_per_platform` (pure): all three platforms.
  - `bad_url_refused`: a URL containing `"` gets the echo text and no call.
  - `pdf_link_opens`: `[[pdf:doc.pdf::3]]` and `[[file:doc.pdf]]` (the file exists) give one open call with the resolved path.
  - `exe_link_reveals_not_opens`: `[[file:tool.exe]]` gives no open call, one reveal call, and the echo.
  - `elisp_link_never_runs`: `[[elisp:(delete-file "x")]]` and `[[shell:rm x]]` give no opener call of any kind, the echo, and `x` still exists.
  - `bare_url_follows`: a bare `https://…` in the body works.
- [ ] **Step 2:** Run `cargo test -p en-app --test links_external`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): web links in the browser, documents in their app, nothing executed`.

### Task 11: en-app — which-key hints after a prefix key

**Files:**
- Create: `crates/en-app/src/which_key.rs`, `crates/en-app/tests/which_key.rs`
- Modify: `crates/en-ext/src/lib.rs` (`Hint`, `hints`), `crates/en-ext/tests/keys.rs`, `crates/en-app/src/{workspace.rs, settings.rs, settings_page.rs}`

**Interfaces:**
- Consumes: Task 7; GPUI's `Context::observe_pending_input`, `Window::pending_input_keystrokes` and `Window::possible_bindings_for_input` (gpui-pre 0.3.11; the last gives the bindings reachable from the focused element, so contexts and the preset tag are already applied).
- Produces:
  - **`en_ext::hints`.** It groups by the stroke after the first `pending` strokes, shown through `format_keys(p, stroke)`. The label is the command's M-x name; a stroke with more strokes after it is one `... +prefix` entry. `NO_ACTION` and ids unknown to en-ext are skipped. Labels are cut to 40 characters with `…`.
  - **The panel.** It shows `which_key_delay_ms` after the pending input starts and while it lasts:
    - placed at the bottom of the window above the echo area, three columns, `<key>  <label>`;
    - it hides when the pending input clears (the chord dispatched, `C-g`, or the timeout);
    - it does nothing while `which_key` is off.
  - **Settings:** `which_key` (default `true`) and `which_key_delay_ms` (default 1500, or 800 per Step 1).

- [ ] **Step 1: Probe first.** Write `prefix_survives_hint`: press `ctrl-c`, advance the test clock 2,000 ms, press `ctrl-t`; `org-todo` runs (the TODO state changes).
  - If GPUI dropped the prefix, change the default delay to 800 ms, rename the test `prefix_hint_before_timeout` (press `ctrl-c`, advance 800 ms, the panel shows, press `ctrl-t`, it runs), and say so in the report.
  - Keep the other tests the same either way.
  - The headless platform cannot show what Windows does. GPUI also times a pending chord out after 1 s when the keystroke carries text (`key_char`), and plan 4's #114 found that Windows sends text for ctrl chords. The report says this, and Task 16's visual check asks whether the hint appears on Windows.
- [ ] **Step 2: Write the failing tests:**
  - `hints_group_and_label` (en-ext, pure): Emacs, pending `ctrl-x`. There is an `n  ... +prefix` entry, a `k  close-tab` entry, keys sorted, and no `NO_ACTION`.
  - `hint_lists_next_keys` (en-app): Emacs, focus on the editor, press `ctrl-c`, advance the delay. The panel lists `C-t` `org-todo`, `C-w` `org-refile` and `C-o` `org-open-at-point`.
  - `hint_waits_for_delay`: at delay − 100 ms there is no panel.
  - `hint_gone_after_chord_or_quit`: after the second stroke, and after `ctrl-g`, there is no panel and nothing else changed.
  - `hint_off_setting`: with `which_key` false, there is no panel after the delay.
  - `windows_has_no_prefix_hints`: Windows preset, press `ctrl-shift-n`. It is a full binding, so there is no panel.
- [ ] **Step 3:** Run `cargo test -p en-ext -p en-app --test which_key`. Expected: FAIL.
- [ ] **Step 4:** Implement.
- [ ] **Step 5:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 6:** Commit `feat(app): which-key hints after a prefix key`.

## Part C — moves across files, the sidebar and file moves (high-risk)

### Task 12a-1: en-app — the move engine: references, basis, preflight, same-file and closed-to-closed moves

**Files:**
- Create: `crates/en-app/src/outline_move.rs`, `crates/en-app/tests/refile_across.rs`
- Modify: `crates/en-app/src/{saving.rs (Why::Refile), lib.rs, workspace.rs}`

**Interfaces:**
- Consumes: Tasks 1, 4, 8 and 9 (`indexed_version`); `org_store::{load, save, save_pair, emacs_lock}`; `Index::{set_entry, update_file}`; the corpus's `set_file`.
- Produces:
  - `Basis`, `HeadingRef`, `DestRef`, `MoveOutcome`, `move_heading`, `buffer_heading_ref`, `indexed_heading_ref`, and `Why::Refile`.
  - **`indexed_heading_ref`.** For an open file, the basis is `Buffer(indexed_version[path])`, and `None` when the path has no `indexed_version` (Task 9). For a closed one, it is `Disk { len, mtime }` from the entry. The offset and olpath come from the index's `HeadingEntry`.
  - **Resolving a reference.**
    - `Buffer(v)` requires `editor.version() == v`, then `heading_matching(offset, olpath)`.
    - `Disk` loads the file. It requires the load's `len` and `mtime` (as `(secs, nanos)`) to equal the basis, then `heading_matching`.
    - On a mismatch the index refreshes: for a closed file, `file_entry` from the load just made (off the UI thread), then `set_entry`; for an open one, `refresh_from_buffer`. Never `Index::update_file`, which reads the disk on the calling thread.
  - **This task's cases.** Same file, open (in the buffer) or closed (load, `move_to`, `save`). Different files with both closed, through `save_pair(target, source)`. The other cross-file cases return `Refused("not yet")` until Tasks 12a-2 and 12a-3.
  - **Test hook** `outline_move::set_before_door_write(Rc<dyn Fn(&Path)>)`: called between a door side's load and its `save`.
  - **Test hook** `outline_move::write_log() -> Vec<(PathBuf, Via)>` with `enum Via { Door, Buffer }`: a thread-local record, in order, of every write the engine causes (`Door` when a door write lands, `Buffer` when `save_file` returns `Saved`). File names below stand for their paths.
  - **After a move,** both files' index entries, corpus entries and sidebar rows refresh: from the saved text for a door write, and through the buffer refresh for an open file. The echoes are those in Messages.

- [ ] **Step 1: Write the failing tests** (`tests/refile_across.rs`; the root is a tempdir; references come from `indexed_heading_ref` or `buffer_heading_ref`):
  - `same_file_open_buffer_one_undo`: drag-equivalent `move_heading(B, Before(A))` in an open file. The buffer changes, `ctrl-/` restores it, and the file on disk is unchanged until it is saved.
  - `same_file_closed_moves_on_disk`: a closed file's heading moves, and the disk has the new order.
  - `same_file_closed_door_write_checks_hash`: the `before_door_write` hook rewrites the file between the load and the save. `save` returns `Conflict`, the result is `Refused("<name> changed on disk; nothing was moved")`, and the disk keeps the external bytes.
  - `closed_to_closed_moves`: `a.org` `* X` (with `:ID: x1`) goes `Into` `b.org`'s `* T`. `b.org` gains `** X` and its drawer, `a.org` lacks it, the echo is `Moved X to b.org`, and `resolve_id("x1")` points into `b.org`.
  - `closed_source_locked_writes_nothing`: a dangling `.#a.org`. The result is refused, and both files' bytes and mtimes are unchanged.
  - `closed_source_unwritable_dir_duplicates`: `a.org` is in `src/`, which is set to 0555 after indexing (`// gate: allowed`). The result is `Duplicated(..)` with the exact message, `b.org` has `X`, and `a.org` still has `X`.
  - `stale_buffer_basis_refused`: take the reference, type into the open file, then move. The result is `Refused("The outline changed; nothing was moved")` and nothing changed.
  - `disk_changed_since_index_refused`: the closed case of the above.
  - `into_own_subtree_refused`: the message is Org's.
  - `crlf_target_takes_crlf`: moving from an LF file into a CRLF file gives CRLF lines.
- [ ] **Step 2:** Run `cargo test -p en-app --test refile_across`. Expected: FAIL.
- [ ] **Step 3:** Implement. All disk reads and door writes run on `background_spawn`, and the results come back to the main thread.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): move engine — references, basis checks, same-file and closed-file moves`.

### Task 12a-2: en-app — the move engine with one open side: target first, then source

**Files:**
- Create: `crates/en-app/tests/refile_open.rs`
- Modify: `crates/en-app/src/{outline_move.rs, saving.rs}`

**Interfaces:**
- Consumes: Task 12a-1; plan 4's `save_file`, `FileState`; `apply_moved`/`apply`, `fold_heads`.
- Produces: the rows "disk T, buffer S" and "buffer T, disk S" of the four-case table, exactly as written there. The "buffer T, buffer S" row still returns `Refused("not yet")` until Task 12a-3.
  - **Buffer preflight:** `file_state` has no `pause` or deletion pending, and is not `saving`; the editor is not lossy or read-only; `verify(path, expect) == Same` and a fresh `org_store::emacs_lock(path)`, both off-thread.
  - **Live splices:** each buffer change is computed and applied in one main-thread turn after re-checking the basis, as the paragraph under the four-case table says.
  - **The source.** The removal is applied to its buffer only after the target is on disk.
  - **The arriving subtree** is folded with `fold_heads`. Here it is applied with `EditKind::Op`; Task 12a-3 switches it to `apply_arrival`.
  - **Undo.** Each buffer's change is one undo step.
  - **A file opened during a move:** the `find_tab` re-check before each door write (under the four-case table).

- [ ] **Step 1: Write the failing tests** (`tests/refile_open.rs`):
  - `open_source_closed_target`: `b.org` on disk has `X`. `a.org`'s buffer lacks `X` and is saved (no ` •`). One `ctrl-/` in `a.org` puts `X` back, which duplicates it; that is the stated undo semantics.
  - `open_target_closed_source`: `b.org`'s buffer has `X` folded and is saved before `a.org` is written (`write_log() == [(b.org, Buffer), (a.org, Door)]`). `a.org` on disk lacks `X`.
  - `open_target_save_fails_source_untouched`: `b.org` is open and its folder is 0555; `a.org` is closed. The target save fails, `a.org` still has `X` on disk, and the echo is the "is now in … (not saved …)" text.
  - `open_target_paused_refuses_before_any_write`: `b.org` has a conflict pause. The result is `Refused("b.org has unresolved changes on disk; nothing was moved")`, and no buffer or file changed.
  - `open_source_locked_refuses`: `a.org` is open, and a dangling `.#a.org` is created after it was opened, so `FileState.lock` is still empty. The move is refused before any write.
  - `tab_opened_during_move_not_door_written`: `b.org` is closed at preflight and opened before the door write is dispatched. The result is `Refused`, and `b.org` on disk is unchanged.
  - `open_file_never_door_written`: with `b.org` open and clean, the move goes through the buffer: `editor.text()` has `X`, `saving::writes()` rose by one, and `write_log()` has `(b.org, Buffer)` and no `(b.org, Door)`.
- [ ] **Step 2:** Run `cargo test -p en-app --test refile_open`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): cross-file moves with one open side — target saved before the source changes`.

### Task 12a-3: en-app — both sides open, races, and undoing an arrival

**Files:**
- Create: `crates/en-app/tests/refile_both_open.rs`
- Modify: `crates/en-app/src/{outline_move.rs, saving.rs}`, `crates/en-editor/src/{edit.rs, undo.rs, outline.rs}`, `crates/en-editor/tests/outline.rs`

**Interfaces:**
- Consumes: Task 12a-2.
- Produces:
  - The "buffer T, buffer S" row of the four-case table, exactly as written there. S's buffer is not touched before T's save lands.
  - **The "also saved" note** is added when a saved buffer was dirty before the move.
  - **Autosave off.** The move still saves both files ("Builder's calls").
  - **`EditKind::Arrival` and `OrgEditor::apply_arrival`** (Shared interfaces). It is used for every insert into an open target, in this row and in Task 12a-2's "buffer T, disk S" row.
    - An `Arrival` entry never merges.
    - Undoing it applies the inverse as usual, puts the removed text on that editor's kill ring and the clipboard, as a kill does (`kill.rs`; paste reads the clipboard first), and echoes the entry's note: Messages' "undo arrival" text, built by the engine.
    - Redo re-applies it as usual.
- [ ] **Step 1: Write the failing tests** (`tests/refile_both_open.rs`, plus one in `en-editor/tests/outline.rs`):
  - `both_open_source_removal_waits_for_target_save`: straight after `move_heading` returns, before parking, `a.org`'s buffer still has `X`. After parking, `write_log() == [(b.org, Buffer), (a.org, Buffer)]` and both buffers are clean.
  - `open_target_save_fails_open_source_untouched`: both open, `b.org`'s folder is 0555. The target save fails, `a.org` still has `X` in its buffer and on disk, and the echo is the "is now in … (not saved …)" text.
  - `typing_in_source_during_target_save_duplicates`: both open. Type into `a.org` after `move_heading` starts and before `b.org`'s save lands. The outcome is `Duplicated`, `a.org`'s buffer holds `X` and the typed text, and `b.org` has `X` on disk.
  - `also_saved_note`: a dirty target buffer gives the echo ending ` (also saved other changes in b.org)`.
  - `autosave_off_still_saves_both`: with `autosave` false, both files are saved by the move.
  - `undo_arrival_keeps_subtree`: both open, after the move, `ctrl-/` in `b.org`. `b.org`'s buffer lacks `X`, the echo is the "undo arrival" text, and `ctrl-y` (Emacs paste) inserts `X`'s text. `a.org` is unchanged by the undo.
  - `arrival_undo_is_one_step` (en-editor): `apply_arrival` then undo restores the bytes in one step, and the kill ring's newest entry is the inserted text.
- [ ] **Step 2:** Run `cargo test -p en-app --test refile_both_open` and `cargo test -p en-editor --test outline`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): cross-file moves with both files open; undoing an arrival keeps the subtree`.

### Task 12b: en-app — refile across the folder (`refile_scope`)

**Files:**
- Create: `crates/en-app/tests/refile_folder.rs`
- Modify: `crates/en-app/src/{refile_ui.rs, settings.rs, settings_page.rs}`

**Interfaces:**
- Consumes: Tasks 9, 12a-1, 12a-2, 12a-3; plan 3's `search_sources::heading_items` (reuse it if it fits, as the whole-folder headings source).
- Produces:
  - **The setting** `refile_scope`: `"file"` (default) or `"folder"`, on the Settings page and in `customize-variable`.
  - **Folder scope candidates.** Every indexed file's top and headings. Open files take their live outline (`buffer_heading_ref`, the version captured at request time); closed files take index entries (`indexed_heading_ref`). The candidates are built on `background_spawn` when they number more than `SYNC_MAX`.
  - **Accepting.** A candidate in the current file goes through Task 9's in-buffer path. Any other goes through `move_heading`.

- [ ] **Step 1: Write the failing tests:**
  - `file_scope_default_lists_only_current`.
  - `folder_scope_lists_other_files`: candidates include `b.org` and `b.org/T`.
  - `refile_to_other_closed_file`: accept `b.org/T` from an open `a.org`. `b.org` on disk has the subtree and `a.org`'s buffer lacks it and is saved (case "disk T, buffer S").
  - `refile_to_other_open_file`: `b.org` is open. It gets the subtree folded and is saved first.
  - `own_subtree_not_listed_folder`.
- [ ] **Step 2:** Run `cargo test -p en-app --test refile_folder`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): refile to any file in the folder`.

### Task 13: en-app — the sidebar drop resolver (pure port)

**Files:**
- Create: `crates/en-app/src/sidebar_drag.rs`, `crates/en-app/tests/sidebar_drag.rs`
- Modify: `crates/en-app/src/lib.rs`

**Interfaces:**
- Consumes: `sidebar_rows::{Row, RowKind}`, `filter::Filter`. Read `~/gitrepos/ezwrite/.worktrees/native-windows/native/crates/ezw-desktop/src/sidebar_drag.rs`; it is ours to port.
- Produces: `Pointer`, `HeadingDrop`, `DropAction`, `Mark`, `DropPlan`, `can_drag` and `resolve`, as in Shared interfaces and "Builder's calls".
  - The zones are top < 0.25, middle, and bottom > 0.75.
  - A heading's After line sits at the end of its visible subtree rows (`end_of`, as ezwrite's).
  - Folder rows are never draggable (this sidebar has no "lost" rows; ignore ezwrite's). While the filter is active, nothing is draggable.
  - The port drops ezwrite's trash, sections, selection, external files and depth cap. Its `Drop` name is not used.

- [ ] **Step 1: Write the failing tests** (pure, on hand-built rows like ezwrite's tests):
  - `heading_top_middle_bottom`: Before (line at the row), Into (row mark) and After (line after its subtree) for a heading of another file and of the same file.
  - `heading_on_itself_or_descendant_is_none`.
  - `heading_on_file_row_is_file_top`, `heading_on_folder_row_is_none`.
  - `file_on_folder_is_move_file`: a file onto a folder row anywhere gives `MoveFile { to_dir }` with the `Into` mark. Onto its own folder it gives None.
  - `file_below_rows_is_root`, and None when the file is already at the root.
  - `file_on_file_row_is_none`.
  - `folders_not_draggable`, `filter_disables_drag`.
- [ ] **Step 2:** Run `cargo test -p en-app --test sidebar_drag`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): sidebar drop resolver, ported from ezwrite`.

### Task 14: en-app — dragging headings in the sidebar

**Files:**
- Create: `crates/en-app/tests/drag_ui.rs`
- Modify: `crates/en-app/src/{sidebar.rs, workspace.rs, outline_move.rs}`

**Interfaces:**
- Consumes: Tasks 12a-1, 12a-2, 12a-3 and 13; ezwrite's `sidebar.rs` drag listeners (`on_drag`, `on_drag_move::<SidebarDrag>`, `on_drop`) as the model.
- Produces:
  - **The listeners.** Heading rows get `on_drag(SidebarDrag { key, title })`, with a ghost showing the title. Every row gets `on_drag_move`, which computes `frac` and calls `sidebar_hover`. Rows get `on_drop`, which calls `sidebar_drop(Some(ix))`. The empty area below the rows gets `Pointer::Below`.
  - **The marks.** A 2 px accent line at `Mark::Line` (indented to its depth), an accent wash at `Mark::Into`, and the lifted row at 0.4 opacity.
  - **Starting a drag** calls `refresh_from_buffer` for the row's file when it is open and dirty.
  - **`sidebar_drop`.**
    1. Clears the drag state.
    2. Uses the hovered plan only if it was computed for this row.
    3. Builds `HeadingRef` and `DestRef` with `indexed_heading_ref`.
    4. Calls `move_heading`.
  - **What still works.** Clicks, the chevron, the narrow icon and #115's right-click menu work as before, because a press without movement is not a drag. Escape or a release over nothing clears the marks.
  - **File drags** stay off until Task 15b: `can_drag` is true only for heading rows here.

- [ ] **Step 1: Write the failing tests.** They drive `sidebar_hover`/`sidebar_drop` directly, with rows from the live sidebar.
  - `drag_heading_within_closed_file`: hover heading C's row top with B's key, then drop. The disk order is `C` before `B`, and the echo is `Moved B`.
  - `drag_heading_into_heading_of_other_file`: `Into` gives Task 12a's result.
  - `drag_heading_onto_file_row`: the subtree becomes a level-1 heading at the end of that file.
  - `drag_in_dirty_buffer_with_repeated_titles`: an open journal-like file with two `** Notes` under different dates. Type a new heading at the top (dirty), start the drag on the second `Notes` row (which triggers the refresh), park, hover, drop. The second `Notes` moved, and the first did not.
  - `drop_without_hover_does_nothing`, `escape_cancels`: no plan, no change, no marks.
  - `marks_follow_hover`: the hover state gives `Mark::Line { boundary, depth }` for a top-zone hover and `Mark::Into` for the middle, asserted on state, not pixels.
  - `click_still_opens_heading`: a click on a heading row still jumps there.
- [ ] **Step 2:** Run `cargo test -p en-app --test drag_ui`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): drag headings in the sidebar — reorder, nest, move to another file`.

### Task 15a: en-app — moving a file on disk; everything keyed by its path follows

**Files:**
- Create: `crates/en-app/src/file_move.rs`, `crates/en-app/tests/file_move.rs`
- Modify:
  - `crates/en-app/src/{workspace.rs, saving.rs, nav.rs, view_memory.rs, sidebar_rows.rs, lib.rs}`;
  - `crates/en-editor/src/editor.rs`: `pub fn set_path(&mut self, p: PathBuf, cx: &mut Context<Self>)`; the tab label follows.

**Interfaces:**
- Consumes: Task 5's `move_file`; `Index::{update_file, set_entry}`, `org_index::file_entry`; the corpus `set_file`/`remove_file`.
- Produces: `Workspace::move_file_to`, and its handler for `app::move_file`. The handler opens a minibuffer of the root's folders, `Move <name> to: `, with history `move-file`, for the active tab's file.
  - **The folder minibuffer** lists only the index's folders (the sidebar's folder rows plus the root), so a file never moves into a dot folder or out of the index.
  - **Refusals.** The same folder gives `Ok` with no change and no echo. A tab whose `FileState` is `saving` or has a `pause` is refused with Messages' texts, and so is a file whose open is in flight (`pending`). All `MoveError`s map to Messages' texts.
  - **While the rename runs,** `FileState.moving = true`. `check_file` and the watcher ignore both paths while it is set, and also for any old-path event that arrives after, until the next focus check.
    - `save_file` on a `moving` file returns `Paused` and records `again`, as it does while `saving`. When the move lands, either way, the queued save runs on the file's path then: the new path on `Ok`, the old one on an error. Without this, an autosave that verified the old path before the rename could write it again after the rename, leaving two files, or find it missing and raise the deleted bar.
  - **On `Ok`, retarget:**
    - the `files` key;
    - every `TabPanel.path` equal to the old path, a show-both panel of that file included. `find_tab` matches on `TabPanel.path`, not on the editor's path, so without this the tab is lost to every save and check;
    - the editor's `set_path`;
    - `idle` (the autosave timer's key; a timer started before the move must save the new path) and `no_visit`;
    - `lossy`, `pending`, `jump` and `split_after`;
    - the view-memory entry (re-keyed by the new rel);
    - navigation history places;
    - the sidebar `Open` keys: `file:<old>` and `h:<old>:*` become `file:<new>` and `h:<new>:*`;
    - `indexed_version`;
    - the index: `update_file(old)` removes the old entry, and `set_entry(file_entry(new, text…))` adds the new one, from the buffer text if open, else read off-thread;
    - the corpus: `remove_file(old)`, then `set_file(new)`. The `remove_file` line ends `// gate: allowed (in-memory Corpus::remove_file, no fs)`, as in `workspace.rs`, or the gate's grep fails. `update_file(old)` only stats the gone path.
  - **Echo:** `Moved <name> to <folder>/`.

- [ ] **Step 1: Write the failing tests** (the root is a tempdir):
  - `moves_closed_file_and_index`: `a.org` moves to `sub/`. The disk has `sub/a.org`, the index has `sub/a.org` and not `a.org`, a text search finds it under the new path, and its `id:` resolves to the new path.
  - `refuses_existing_name`: `sub/a.org` exists, so the echo is the text, and both files are unchanged.
  - `refuses_locked`.
  - `open_tab_saves_to_new_path`: `a.org` is open and dirty. After moving it, `tab_paths()` lists `root/sub/a.org`, `alt-s` writes `sub/a.org` (through the hash check, with the expect unchanged), and no `a.org` reappears.
  - `autosave_during_move_waits`: `a.org` is open and dirty. Start `move_file_to`, and before parking call `save_file(old path, Why::Autosave)`: it returns `Paused`. After parking, `sub/a.org` holds the buffer text, no `a.org` exists, the tab is clean and has no pause.
  - `idle_timer_saves_new_path`: type into `a.org`, move it before the 2 s autosave fires, then advance the clock. `sub/a.org` holds the typed text.
  - `move_open_file_no_deleted_bar`: after the move, call `check_file(old path)` and deliver a watcher event for the old path. There is no deleted bar, the tab's path is the new one, and the tab is not closed.
  - `dirty_tab_stays_dirty`: the ` •` stays, and so does the undo history.
  - `nav_back_goes_to_new_path`: a visit recorded before the move; back opens `sub/a.org`.
  - `sidebar_open_state_follows`: an expanded file row stays expanded under its new folder.
  - `m_x_move_file`: `alt-x move-file`, then pick `sub/`, moves the active tab's file.
- [ ] **Step 2:** Run `cargo test -p en-app --test file_move`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): move a file to another folder; its tab, state and index follow`.

### Task 15b: en-app — dragging files onto folders, Embark and the menu; links that still point to the old place

**Files:**
- Create: `crates/en-app/tests/file_move_ui.rs`
- Modify: `crates/en-app/src/{sidebar.rs, sidebar_drag.rs (can_drag for file rows), file_move.rs, embark.rs, completing.rs (Payload::Line), commands.rs}`, `crates/en-search/src/text.rs` (`Corpus::files()`, an iterator over `(rel, text)`; today it has only `text(rel)`)

**Interfaces:**
- Consumes: Tasks 13, 14, 15a and 10a-1 (`link_home`, link resolution); #115's right-click menu (it lists the Embark actions on a file, so a new Embark action shows there by itself).
- Produces:
  - **Dragging.** File rows become draggable. `DropAction::MoveFile` runs `move_file_to`.
  - **Embark.** A file candidate gets `m` "move to folder", which opens the same folder minibuffer.
  - **`links_to`.** It scans every corpus text for `file:` links (Task 3a's `parse_link` on each `[[…]]`) whose path resolves, as Task 10a-1 resolves it, to the old absolute path. It runs on `background_spawn` over a snapshot of the corpus after each move.
  - **After the move.** When the count is above 0, the echo is Messages' text. `app::links_to_moved` (`list-links-to-moved-file`) lists the hits as `<rel>:<line>  <line text>` with `Payload::Line { path, offset }`, and accepting opens that place.
  - **`Payload::Line`** is a new `Payload` variant. Embark offers `o` open for it.

- [ ] **Step 1: Write the failing tests:**
  - `drag_file_onto_folder`: `sidebar_hover(file key, folder row middle)`, then `sidebar_drop` moves the file.
  - `drag_file_below_rows_to_root`.
  - `embark_move_file`: from `search::files`, `C-.`, then `m`, then pick `sub/`.
  - `links_to_counts_and_lists`: `b.org` has `[[file:a.org][x]]` and `c.org` has `[[file:./a.org::*H]]`. Moving `a.org` to `sub/` echoes `2 file: links still point to the old place of a.org (M-x list-links-to-moved-file)`. The list has both, and accepting one opens `b.org` at the link.
  - `links_to_pure`: relative, `~/`, `..` and absolute forms; a link to another file is not counted.
  - `no_links_no_echo_suffix`: the plain `Moved …` echo only.
- [ ] **Step 2:** Run `cargo test -p en-app --test file_move_ui`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): drag files onto folders; list file: links left pointing at the old place`.

### Task 16: full gate, Windows check and the branch review

**Files:**
- Modify:
  - `docs/perf.md`: an "Outline commands" line, with the time of `alt-down` on a folded top-level heading of `journal.org` and of a cross-file refile between two closed corpus-sized files;
  - `CLAUDE.md`: plan 5's keys in one line (`M-←/→`, `M-S-←/→`, `M-↑/↓`/`M-k`/`M-j`, `C-RET`, `C-c C-w`, `C-c C-o`, back `M-[`/forward `M-]`), and the writer `org-store/src/rename.rs`.

- [ ] **Step 1:** Run `tools/gate.sh --full`. Expected: `gate: passed`.
- [ ] **Step 2:** Make scratch roots outside `~/org` and the Windows org folder. Reading those folders is fine; their content is never committed. Both `~/emacsnext-scratch/check/` and `C:\Users\<user>\emacsnext-scratch\check\` hold:
  - copies of `~/org/tasks.org` and of one daily file with `id:` links into the copied notes;
  - three `notes/` files those links point to;
  - one CRLF file and one BOM file;
  - a `sub/` folder;
  - `en-cli gen-fixtures`'s `journal.org`;
  - a file with `[[https://example.org][web]]`, `[[file:doc.pdf]]` (a copied PDF), `[[file:~/emacsnext-scratch/check/sub/x.org]]`, `[[*Heading]]` and `[[elisp:(message "x")]]`.
- [ ] **Step 3:** Run `tools/run-windows.sh --build`, then take the two timings named under Files on both roots and record them in `docs/perf.md`. Commit `docs: outline command timings on Windows`.
- [ ] **Step 4:** Ask for the Opus branch review (Review Focus above). It gets one fix round, then the same reviewer checks the fix.
- [ ] **Step 5:** Ask for the visual check with `tools/board.sh wait <#this issue> "Visual check on Windows: run tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check' (and again with --root 'C:\Users\<user>\emacsnext-scratch\check') and try …"`, with this checklist:
  - **Structure (Emacs preset):**
    - `M-↑/↓` and `M-k`/`M-j` on folded and open subtrees: the folds are kept;
    - `M-←/→` on a heading and on a body line (word motion);
    - `M-S-←/→`;
    - `C-RET` on a folded heading, `C-S-RET`, `M-S-RET`;
    - `C-/` undoes each in one step;
    - `M-RET` (Alt+Enter) is still zen;
    - `M-[`/`M-]` go back and forward.
  - **Windows preset:** Alt+Shift+arrows, Ctrl+Enter, Ctrl+Shift+R refile, F12 follow; the Edit and Go menus show the keys.
  - **Narrowed:** narrow with a gutter bullet (#116), move a child (it stays narrowed), try to move the root (refused).
  - **Refile:**
    - `C-c C-w` within the file;
    - with `refile_scope` = folder, to a closed file and to an open one;
    - open both files in Emacs afterwards and check that only the moved subtree changed (`git diff --no-index` against pristine copies).
  - **Sidebar drag:** reorder within a file, nest under a heading, drop on another file's heading and on a file row; drag in a file with unsaved edits; the line and highlight marks; Escape cancels; chevrons, the narrow icon and right-click still work.
  - **Failure safety:** edit the target in Emacs (no save) with `emacs -Q`, so a lock exists, then refile into it: refused, and nothing moved. Make the source read-only (`attrib +r` on Windows), then refile from it: the echo says it is in both, and both files hold it.
  - **File moves:** drag a file onto `sub/` and back; drop onto a folder that has the same name inside (refused); move an open dirty file, then save it (the new path); the links count and `M-x list-links-to-moved-file`; on the `C:\` root, try moving to another drive if one exists (refused).
  - **Links:**
    - `C-c C-o` and Ctrl+click on `id:`, `file:…::*Heading`, `[[*Heading]]`;
    - the web link opens the browser;
    - the PDF opens in its viewer;
    - the `elisp:` link only echoes;
    - a `~/` link on the `\\wsl.localhost` root works;
    - back returns.
  - **Which-key:** `C-c` and wait, `C-x` and wait, `C-x n` and wait; then the chord still runs; `C-g` closes the panel. If the panel never appears on Windows (GPUI drops the chord at 1 s), say so: a follow-up sets the delay to 800 ms.

  The user's notes become follow-up issues. The plan is done when the user resumes the issue.

## Notes for later plans

- Cut/copy/paste subtree (`C-c C-x C-w`, `M-w`, `C-y`) with the kill ring; refile-copy (`C-c M-w`); `C-u C-c C-w` (jump to a target); refiling a region of several headings; `org-reverse-note-order`.
- Dragging headings in the editor by #116's gutter bullet (Logseq style); dragging folders in the sidebar; dragging several files at once.
- Rewriting `file:` links after a move (a batch of door writes, each hash-checked), and renaming files.
- `video:`, `message:`, `denote:` links through the plugin API; `org-link-abbrev-alist`; coderefs.
- Escape-as-Meta covers one stroke only (plan 3), so `Esc [` is back, but `Esc g l` is still not `M-g l`.
- A which-key panel for `M-x`-less presets could also list the current context's single-stroke keys (`C-h m`-like).
