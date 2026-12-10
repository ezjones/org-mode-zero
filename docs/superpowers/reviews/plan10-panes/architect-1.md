# Plan 10 (panes): architect ruling, round 1

Plan: `docs/superpowers/plans/2026-11-22-emacsnext-plan10-panes.md` (uncommitted, as of `4230196`).
I read it against:
- `CLAUDE.md`: the Rules section and every plan rules section;
- plan 4's Global Constraints;
- plan 8's motion contract;
- the code on main, mainly:
  - `crates/en-editor/src/{editor,undo,outline,context,find,ime,date_cmds}.rs`
  - `crates/org-view/src/{fold,rows}.rs`
  - `crates/en-app/src/{workspace,saving,dock,outline_move,capture_file,agenda_actions,embark,file_move}.rs`
  - `crates/en-ext/src/lib.rs`
  - gpui-base 0.9.0's `dock/{dock_area,layout/edit,layout/node,tab_group}.rs`

**Bar.** A finding is blocking if the plan, followed as written, would do any of these:
- break existing behaviour or tests;
- break a safety boundary: one door through `save_file` / `org_store::save`, the hash check, never-lose-text, lossy tabs never saved, Emacs locks, or the per-keystroke budget;
- be wrong about the code, so a task cannot be built as specified;
- give one implementer more than about 30 turns of work.

Everything else is a numbered minor.

## Verdict: APPROVE WITH CHANGES

The design is sound:
- one `Buffer` entity owns the file's facts;
- `OrgEditor` becomes a view of it;
- `apply` stays the one door and updates every follower synchronously with the same `Change`.

`FileState` is already keyed by path. Save, the hash check, locks and pauses therefore become one per buffer without any new writer, and the gate's fs-write grep is unchanged. `Basis::Buffer(version)` becomes independent of the view because the version moves into the buffer. That makes the move engine's and capture's basis checks stronger, not weaker.

Eight edits are required (below). None changes what the user asked for. There are 13 minors.

All six "Questions for the user" defaults are safe: each one either reads nothing new from disk or refuses rather than inserting text. I make no product ruling on them.

## Checks against the code

**Supports the plan**
- **The follower path is implementable.** `OrgEditor::apply` (`editor.rs:501`) already does exactly what a follower needs, from values the buffer can hand over:
  - `doc.edit` gives `Reparse` (`org-core/src/document.rs:12`; it has `Clone, PartialEq, Eq`);
  - `lines.apply` gives `LinesChange`;
  - then `View::apply_edit(doc, lines, r, lc)` (`org-view/src/fold.rs:452`), `Styler::apply_edit` and `list.splice`.

  `View::apply_edit` re-rows only the edited lines when the heading levels are unchanged, and rebuilds otherwise. That is the same cost the origin view pays today, so the per-keystroke budget roughly doubles per view and stays bounded.
- **Narrowing follows the text.** `View::apply_edit` moves the narrowing root and drops it when the root is replaced (`fold.rs:479-499`). So "B widens when its root is deleted" holds already.
- **Hidden text stays hidden in a follower.** `rows::build` skips lines under a folded ancestor (`body_vis`, `rows.rs:78`). A follower that has `* A` folded gets no stray rows when A types in `* A`'s body.
- **`FileState` stays when a tab closes.** `close_panel` (`workspace.rs:2593`) never removes `self.files[path]`. Closing a non-last view therefore keeps the one `Expect`, pause and lock without extra code.
- **File moves already reach every tab.** `retarget_path` (`workspace.rs:1957`) loops over every live panel of the old path. With a shared buffer, the second view's `set_path` is a harmless no-op.
- **The dock API exists in gpui-base 0.9.0:**
  - `InsertTarget::{Tabs, Split { node, placement, size }}` (`layout/edit.rs:12`);
  - `move_panel`, `remove_panel`, `set_split_sizes(node, Vec<Pixels>)` (`dock_area.rs:480, 469, 585`);
  - `PaneRef::Split { axis, sizes: &[Option<Pixels>] }` (`layout/node.rs:57`);
  - `NodeId::as_u64`, and `TabGroupContext::node()` is public (`tab_group.rs:789`).

  The plan's description of the dock is accurate.
- **The key prefixes are free:**
  - no Windows row uses `ctrl-k`, because `editor::kill_line` is `NONE` on Windows (`en-ext/src/lib.rs:423`);
  - no macOS row uses `cmd-k` (macOS `ctrl-k` is kill-line, a different key);
  - neither Windows nor macOS binds `ctrl-\` / `cmd-\`. Only the Emacs preset binds `ctrl-\`, to `search::text` (`lib.rs:471`), and the plan does not use it there.
- **Two plan claims check out:**
  - the date, priority and table prompts carry the version they were asked at (`date_prompt.rs:74-122`), so another view's edit makes a pending prompt stale rather than misplaced;
  - `entry_landed` → `rebuild_rows` → `agenda_refresh` (`workspace.rs:684`), so Task 10's live refresh needs no new agenda path.
- **Test counts are fine.** Every task lists 3–6 tests (Task 1: 4, Task 2: 2, Task 3a: 5, Task 3b: 5, Task 4a: 5, Task 4b: 5, Task 4c: 4, Task 5: 5, Task 6: 5, Task 7: 4, Task 8: 5, Task 9: 5, Task 10: 3). No task breaks the overtesting rule.

**Contradicts the plan (each feeds a required edit)**
- **A narrowed follower gets stray rows.** When the heading levels are unchanged, `apply_edit` builds rows for `lc.old.start..lc.old.start + lc.new_len` without clipping them to the accessible lines (`fold.rs:501-509`). `rows::build` treats any heading outside the narrowing as visible: `vis` walks up to a top-level parent and returns true (`rows.rs:47-61`), and lines before the first heading have owner `None`, which `body_vis` treats as visible. The origin view never reaches this case, because its own edits outside its narrowing are dropped or refused. A narrowed follower does reach it. (Required edit 6.)
- **Only the active editor's events reach the workspace.** `sync_active` keeps a single `editor_sub`, on the active editor only (`workspace.rs:2503-2535`). (Required edit 7.)
- **Quit asks one question for all dirty files.** With autosave off, `quit_allowed` (`saving.rs:624`) asks once, "N files have unsaved changes", with Save all, Quit without saving and Cancel. It does not ask once per file. (Required edit 2.)
- **`Workspace::split` has a test of its own.** `crates/en-app/tests/tabs.rs:123` (`split_moves_a_tab_to_its_own_group`) calls it. `jump_other_keeps_agenda` (`tests/agenda_actions.rs:148`) asserts that the caret lands on the heading after agenda `Tab`. (Required edit 3.)
- **The autosave timer holds a view.** `restart_idle_for` (`saving.rs:314`) holds a weak *editor* and reads the path from it when the timer fires. (Required edit 5.)

## Required edits

1. **Task 2 is too big for one implementer; split it into two tasks that each pass the gate.**
   - The size: about 190 `self.doc`/`lines`/`undo`/`version`/`defaults`/`read_only`/`path` uses across 11 en-editor files, many in helpers without `cx` (`clamp`, `heading_line_at_point`, `place`, …), plus roughly 140 en-app source sites and roughly 170 test sites.
   - A single task cannot be split naively, because the gate builds the whole workspace.
   - *Fix:*
     - **Task 2a:** add `cx: &App` to the public accessors (`document`, `text`, `version`, `path`, `read_only`, `is_dirty`, `state_id`, `can_undo`, `can_redo`, `defaults`) while they still read the editor's own fields (`cx` unused). Migrate every en-app and test call site. Run the gate.
     - **Task 2b:** move the fields into `Buffer` and change only en-editor internals. Run the gate.
   - Both tasks change no behaviour. Task 2's two tests go in 2b.
2. **Task 4a: `quit_asks_once_per_dirty_file` and Review Focus 2 are wrong about the code.**
   - *Fix:* `a.org` in two views and `b.org` in one, both dirty, autosave off. Quit shows exactly one prompt, and its text says `2 files have unsaved changes.` (not 3). After "Save all", `saving::writes()` rose by 2.
   - Reword Review Focus 2 and Task 4a's acceptance to "quit counts and saves each dirty file once".
3. **Task 6 breaks two existing tests unless they are named.**
   - **`tests/tabs.rs`.** Add it to Task 6's files. Replace `split_moves_a_tab_to_its_own_group` with the `split_pane` equivalent and keep its "Ctrl+Tab stays inside the focused group" assertion.
   - **`jump_other_keeps_agenda`.** It stays green only if the other pane lands at the heading. Under "open in the focused pane", `agenda_jump_other`'s current `open_heading_checked` would open the file in the agenda's own pane.
   - *Fix:* give `show_in_other_pane` a target, `show_in_other_pane(path, at: Option<JumpTo>, window, cx)`, or route it through the existing `jump`/`take_jump` path. Agenda `Tab` and Embark's `OpenSplit` (which carries `Payload::Heading`) must pass the heading.
4. **Task 6's resize cannot be built as specified.**
   - In gpui-base 0.9.0 the split sizes are `Option<Pixels>`, and a fresh split's are `None`. `set_split_sizes` takes absolute pixels.
   - "5% of the split's extent" and `MIN_PANE_PX` both need the extent in pixels. Nothing records it until Task 7's bounds recorder.
   - *Fix:* move the per-group bounds recorder into Task 6: a `canvas` in `Groups::frame` writes a `Cell<Bounds<Pixels>>` keyed by `TabGroupContext::node()`. Compute the split's extent from its children's recorded bounds. In `resize_and_balance`, draw one frame at a known window size before the first key. Task 7 then reuses the recorder.
5. **Task 4a: autosave must not depend on one view staying alive.**
   - `restart_idle_for` holds a weak editor and gives up when it is gone (`saving.rs:322`).
   - Under this plan, `C-x 0` / `C-x 1` close a duplicate view, and so does Ctrl+W on a non-last view. If the view that typed is closed within 2,000 ms, the file's autosave is skipped silently while it is still open, dirty, in another pane. That breaks plan 4's autosave constraint.
   - *Fix:* the timer holds `WeakEntity<Buffer>` and reads the path from the buffer.
   - Add one line to `autosave_once_and_paused_by_composition_in_either_view`: type in pane 2, close pane 2's view, advance 2,000 ms, and expect one write.
6. **Task 3b must patch org-view for narrowed followers.**
   - As shown under Checks, a narrowed follower gets stray rows: when A inserts a body line above B's narrowed `* B` (and the levels are unchanged), the new row is spliced into B's rows.
   - `narrowed_follower_tracks_and_widens` would fail, and B would show text outside its narrowing.
   - *Fix:*
     - add `crates/org-view/src/fold.rs` to Task 3b;
     - on the partial path, intersect the rebuilt line range with `acc_lines` (the rows are only shifted when the intersection is empty);
     - `build`'s `lo` must still start at a headline or line 0. Clamping `lo` to the narrowed range's first line satisfies that, because that line is the root's headline.

     This is pure data in org-view, which is allowed; plan 8 also touches org-view.
7. **Task 8's drop never reaches the workspace in the real app (Tasks 9 and 10 have the same gap).**
   - `sync_active` subscribes to the active editor only. A `HeadingHover` / `HeadingDrop` emitted by pane 2's editor, while pane 1 is active, is heard by no one. The tests call `pane_drop` directly, so they would pass while the feature does nothing.
   - **Task 9:** focusing the outline pane makes `self.editor` `None`, so the pane stops hearing `PointMoved`.
   - **Task 10:** "an `Edited` from any view" has no subscription to arrive through.
   - *Fix:* add one subscription per editor view, kept for the view's lifetime. Either each `TabPanel` forwards its editor's drag, drop, `PointMoved` and `Edited` events to the workspace through its `ws` handle, or the workspace keeps a per-view subscription map. The command events (Todo, Refile, AskDate, …) stay on the active-editor subscription.
   - Name this in Task 4a, since it is the infrastructure. Tasks 8–10 consume it.
   - Add one line to `drag_between_two_files_refiles`: the drop event is emitted by pane 2's editor while pane 1 is focused, and it reaches `pane_drop`.
8. **Task 9 needs to see what changed, and the plan does not say how.**
   - Rows rebuild "only when … the `Change`'s `reparse.heads`/`new_heads` and levels" change. But nothing outside en-editor ever sees a `Change`: `EditorEvent::Edited` carries only `version`, and `OutlineChanged` is emitted only by outline moves and re-levels (`outline.rs:102, 126, 225`), not when a heading is typed.
   - Diffing every heading's level on each keystroke would be O(headings) per key.
   - *Fix:* `Buffer` keeps `last_change()` (or emits `BufferEvent::Edited { heads_changed: bool }`), and the outline pane observes the buffer it follows.

## Minors

1. **Task 1:** `Buffer::edit(.., before, after)` takes `after` before the edit is applied, but today the recorded `after` is the origin's *clamped* caret, which is known only after its view is patched (`editor.rs:521-526`). Either record the raw caret (and say so), or add a small `Buffer::set_last_after(p)` that the origin calls after its clamp.
2. **Task 3a:** state outright that a follower must not call `place()`. `place` runs `self.undo.close()`, which would close the shared group, and emits `PointMoved` (`editor.rs:777-796`). The follower sets `point` directly, then runs `update_lit` and the two row remeasures.
3. **Task 3b:** `set_defaults` and `reload_document` "reach every view". The loop must skip the calling view, which is leased, and must cope with `opened` calling `e.set_defaults` inside `cx.new` (`workspace.rs:2327`), before the view is an entity in the buffer's list.
4. **Task 3a:** a follower that has a find open (`FindState` holds `start`, `matches` and a `saved: ViewState` cloned from the old document) should end it, keeping its place (`find_end(true)`), so nothing stale is sliced or restored. `sync_active` already ends a find when the active tab changes, so this is only a guard.
5. **Task 4a:** the focus check and the blur autosave loop over `tab_paths` (`workspace.rs:384, 389`). With duplicate views, that runs two checks per buffer. The second, stale check can raise a spurious conflict bar if the user types in between, and the reload can be echoed twice, which `clean_reload_updates_both_views_keeps_each_fold` asserts against. Use `buffer_paths` there.
6. **Task 4a:** `close_checked`'s async tail closes `w.find_tab(&path)` (`saving.rs:578`), which becomes `view_for`'s panel, not the `cur` that was asked about. Close `cur` (held weakly).
7. **Task 4c:** after the buffer check passes, apply through `view_for(path)` at apply time, not through the editor remembered at preflight. `BufSide` and the capture flow hold a strong `Entity<OrgEditor>`, which keeps a closed view alive and registered as a follower.
8. **Task 6:** say which state a new view starts from when `open_file` adds a view of a buffer already open elsewhere. I suggest `view_for(path)`'s `view_state()`, as a split does, rather than fold memory.
9. **Task 10:**
   - say where `LIVE_AGENDA_MS` is defined (with `AUTOSAVE_MS` in `saving.rs`);
   - its timer must satisfy plan 8's stray-motion grep, which fails on `from_millis(` under `en-app/src` outside `motion/tokens.rs`. Reuse whatever exemption plan 8 gives the autosave timer.
10. **Task 5:** say whether gpui-base drops a tab group when its last panel moves out. `delete_pane` relies on it to make `pane_count` fall. If it does not, remove the empty group.
11. **Task 8:** a same-buffer drop goes through `move_heading`'s same-file path, which calls `apply_moved` on `find_tab_editor` (`outline_move.rs:383, 459`). Only that view's `inside_narrowing` is checked. Say whether a drop into a pane narrowed elsewhere is refused (the any-view rule of Question 6) or follows the origin's rule.
12. **Task 4a:** the dock's own tab drag-and-drop can move a second view of `a.org` into a group that already shows `a.org`. That is harmless, but say whether a drop like that merges the two (as `C-x 1` does) or is allowed.
13. **Task 9:** "Its rows are also pane-drag drop targets" has no test and no acceptance bullet. Either drop it from Task 9 or add it as a line in an existing test.

## Questions for the user

No ruling. All six defaults are safe: no default reads the file again, makes a second `FileState`, or inserts text a pane cannot show.
