# Plan 9 (rich views): architect ruling, round 1

Plan: `docs/superpowers/plans/2026-11-21-emacsnext-plan9-views.md` (as of `87b1852`).
Read against `CLAUDE.md`, the user requests (section 3), plan 8's motion contract, plan 5's move engine (plan text; `outline_move.rs` is not built yet on `loop/plan5-outline`), plan 4's TODO code on `loop/plan5-outline` (`org-core/src/ops/todo.rs`, `en-app/src/todo_ui.rs`), plan 6's interfaces, and `crates/org-index` on main.

**Bar.** A finding blocks if following the plan as written would break behaviour or tests, break a CLAUDE.md rule, or weaken the safety boundary. That boundary is: an edit from a view changes only that heading's bytes, through the existing store, locks and basis checks; there is no new write path; a view never rewrites its own block unless the user edits it; and the cache version bump is handled. A task too big for one implementer in about 30 turns also blocks. Everything else is a numbered minor.

## Verdict: APPROVED WITH FIXES

The design is sound. Views are derived from the index, and the view text lives in Org. Every write goes through plan 5's references and plan 4's `save_file` and `org_store::save`. `org-query` is pure. The board's drop is a value (`Edit`), not a write.

Ten blocking findings are below. All ten are applied to the plan in this round. None of them changes what the user asked for. Three questions go to the user (end of this file).

## Checks asked for

- **The view block in Emacs and in Org export.** I ran batch Emacs 30.2 / Org 9.7.11 (`-Q`, temp `HOME`, no lock files) on a sample file in the scratchpad.
  - **It parses as a special block.** `org-element` gives `special-block`, `:type "view"`, `:parameters "Open work"`. `#+BEGIN_VIEW` gives `:type "VIEW"`, so the case is kept as written. `C-c C-c` there does nothing useful, and `TAB` folds it. It is harmless to edit.
  - **It is not harmless to export.**
    - HTML: `<div class="view">` with the key lines as one `<p>` of body text.
    - Markdown: the same text.
    - LaTeX: `\begin{view} … \end{view}`, an undefined environment, so a PDF export of that file fails unless the user defines `view`.
    - The plan's Q1 said "exports as a div", which is true for HTML only. Corrected.
  - **`M-q` (and auto-fill) inside the block merges all the `key: value` lines into one paragraph:** `from: folder # file | folder | … where: todo=TODO,WAITING tag=work … show: board by: todo sort: deadline, priority desc`. This is B9.
  - **Whole-line `# ` comments survive.** Inside the block they are Org comments: `M-q` leaves them alone and no exporter emits them.
- **Query performance on a big folder.** `evaluate(&Index)` cannot cross `background_spawn` as written, because the workspace owns `Option<Index>` by value (B2). With `Arc<FileEntry>` snapshots, the UI thread does O(files) pointer copies, and the O(headings) scan runs off it. Rendering is virtualised, as the plan says.
- **org-index changes and cache migration.** The constant is `VERSION` in `cache.rs` (2 today). `load` already returns empty on a version mismatch, so bumping it to 3 rebuilds the cache and never misreads it. The index lacks per-file TODO keyword sets and view blocks, and the plan needs both (B4).
- **`org-query` dependency rules.** `org-core` and `org-index` have no GPUI, and neither does their dependency tree (walkdir, serde, blake3, notify, dirs). The gate has no no-GPUI check, so the plan's "add the crate to the no-GPUI list if there is one" does nothing (m4).
- **Drag-to-column logging vs `C-c C-t`.** The bytes match if the drop uses `set_todo` with `TodoHow::To(..)`: `log_plan` special-cases only `NextSet`/`PrevSet`. The one conflict is Esc at the note prompt (B7).

## Blocking findings

1. **The motion hook did not follow plan 8's contract (Builder's calls, Task 10).** Plan 8 defines one hook: other plans `cx.emit(MotionEvent::..)` from the entity that applied the change, after applying it, and the workspace owns the single subscriber. Plan 8's notes also say "plan 9 … add events to `MotionEvent`". Plan 9 instead invented `ViewMotion` and a `MotionSink` trait. Plan 8 would then have to bind a second mechanism.
   *Fix (applied).*
   - `ViewMotion`, `MotionSink` and `views/motion.rs` are gone.
   - Plan 9 adds variants to the one `MotionEvent` enum: `CardLifted`, `CardDropped`, `CardReturned`, `ColumnReflowed`, `CardEntered`, `CardLeft` and `PropertyEdited`. A TODO drop also emits plan 8's existing `TodoChanged`.
   - The enum sits where plans 6 and 8 put it. Plan 6's architect round, in progress in parallel, puts it in `crates/en-editor/src/motion.rs`, with en-app's `motion/events.rs` re-exporting it, because `OrgEditor` cannot name an en-app type.
   - So plan 9's fields use std types only: `card: u64`, and `column: String` for the column key. `CardId`/`ColumnId` therefore have no crate-order problem.
   - The view tab emits the card events. `OrgEditor` emits `PropertyEdited` after its commit.
   - If neither plan 6 nor plan 8 has created the enum, Task 7b creates it at that place, holding plan 8's list verbatim plus these variants.
   - The test `no_sink_no_effect` becomes `events_need_no_subscriber`.

2. **Off-thread evaluation could not be written as specified (Tasks 4, 9).** `evaluate(spec, index: &Index, ..)` borrows the workspace's `Index`, and a borrow cannot move into `background_spawn`. The only way to build it as written is to clone the whole index, with every property value, on the UI thread. That would happen on every index refresh, which comes every 2 s while the user types. This breaks CLAUDE.md's rule against UI-thread work.
   *Fix (applied).*
   - `Index.files` becomes `BTreeMap<PathBuf, Arc<FileEntry>>` (serde's `rc` feature on the existing dependency; the cache JSON is unchanged).
   - `Index::snapshot() -> Snapshot` copies only the `Arc`s, which is O(files).
   - `evaluate` takes `&Snapshot`.
   - Task 1 lists the touch sites: `scan.rs:63`, `refresh.rs:36`, `refresh.rs:65`, plan 4's `set_entry`, and en-app `tests/filter.rs:138`.
   - The workspace keeps an `index_gen: u64`, bumped on every index change. Every evaluation is tagged with it.
   - `SYNC_MAX` counts headings scanned, not result rows.
3. **Cards could write to the wrong heading, and card identity broke on every edit (shared interfaces, Tasks 9, 10).**
   (a) `Row.basis: BasisKind` is undefined, and plan 5's `Basis` lives in en-app, which `org-query` cannot import. An implementer would build the `HeadingRef` at drop time with `indexed_heading_ref(rel, card.offset)`. If the index has refreshed since the rows were evaluated, that pairs an old offset with a new basis, and the basis check then passes for whatever heading now sits at that offset.
   (b) `CardId = hash(file, offset, basis)` changes for every card in a file whenever that file changes. For an open file that is every keystroke, and also the dropped card's own write. Every drop would then show as `CardLeft` plus `CardEntered`, and the user check's "the card does not flicker on drop" could not pass.
   *Fix (applied).* `org-query`'s `Row` carries `rel`, `offset`, `olpath` and the entry, and no basis. en-app builds a card's `HeadingRef` with `indexed_heading_ref` only while `index_gen` equals the generation the rows came from: either when it accepts the result, or at drop time if the generation is unchanged. Otherwise it refuses with `The outline changed; nothing was changed`, and the view re-evaluates. Offsets are never paired across generations. `CardId` is identity for display only: a hash of `(rel, ID property if any, else olpath and its occurrence index among equal olpaths in the file)`. Writes never use it. A new test, `drop_after_index_refresh_never_pairs_old_offset`.
4. **The index lacked two things the plan needs (Tasks 1, 5, 9).**
   (a) Folder boards need each file's TODO keywords (union columns, `<file> does not use <KEYWORD>`), but `FileEntry` has no keyword set, and `build_board`'s `scope_keywords: &Keywords` had no source.
   (b) `view-open` lists "the folder's" views, but nothing indexes view blocks. The only way would be to read every file each time the picker opens.
   *Fix (applied).*
   - `FileEntry` gains `todo_keywords: Vec<(String, bool /* done */)>` in file order, from the parsed `doc.settings`.
   - `FileEntry` gains `views: Vec<ViewEntry { name, offset, body }>`.
   - Block finding moves to one pure scanner, `org_core::view_blocks(doc)`. `org-index` and `org-query` both call it, and `org-query::find_views` re-exports it.
   - A test, `view_blocks_agree_with_display`, checks the scanner against org-view's `lines.rs` block rule.
   - `build_board` takes the per-file keyword sets from the snapshot.
5. **The property card could not be built in the crates named, and its input could edit the buffer (Task 7).**
   (a) `crates/en-app/src/views/chips.rs` cannot be used by en-editor's rows, because en-editor does not depend on en-app.
   (b) An input placed "in the card row" sits inside the `OrgEditor` key-context element. Any key the input does not bind would then edit the buffer while the user types a value: Emacs `ctrl-k`, `ctrl-w`, `ctrl-y`, `alt-d`. This is the same hazard as plan 4's B7 (the find bar), and autosave would write the result.
   *Fix (applied).*
   - The chips move to `crates/en-editor/src/chips.rs`, and en-app's views reuse them.
   - The row is `RowKind::PropertyCard`, replacing org-view's existing `RowKind::FoldedDrawer` for `:PROPERTIES:`.
   - The value field is a workspace overlay, a sibling of the editor element. It uses gpui-kit's `Input` in a new key context, `PropertyField > Input`, which is added to the exact context list in Task 14's CLAUDE.md edit.
   - The editor exposes `commit_property`/`remove_property_field` (one `apply`, one undo step). The workspace calls them; the editor emits `PropertyEdited`.
   - A new test, `property_field_keys_never_edit_buffer`.
6. **`apply_edit` was synchronous, but its work is asynchronous (Task 8).** The task says disk reads and door writes run on `background_spawn`, yet the signature returned `EditOutcome` at once. `NeedsNote` had no way to continue, and `Duplicated /* never */` named a case that cannot occur.
   *Fix (applied).*
   - The signature is now `apply_edit(ws, r: HeadingRef, e: Edit, note: Option<String>, cx) -> Task<EditOutcome>`, like plan 5's `move_heading`.
   - `EditOutcome` is `Applied(String) | Refused(String) | NeedsNote`. `NeedsNote` writes nothing; the caller asks and calls again with the note and the same reference, whose basis is checked again.
   - `Duplicated` is removed.
   - Plan 5's `find_tab` re-check before a door write is named, with a test, `tab_opened_during_edit_not_door_written`.
   - Open files save with `save_file(path, Why::ViewEdit)`.
7. **The Global Constraint "logging equals `C-c C-t` byte for byte, note prompt included" contradicted Q5 and Task 8b.** In plan 4's `todo_ui::apply`, Esc at the note prompt (`req.restore`) calls `finish(.., None)`. So Esc after `C-c C-t` still changes the state and only drops the note entry, as Org does. Plan 9's default is that Esc cancels the drop and nothing is written. The plan never said which one `board_drop_equals_cycle_todo_bytes` holds to. It also did not pin `TodoHow` or the clock.
   *Fix (applied).*
   - The drop calls `set_todo(doc, idx, to, &TodoHow::To(to), &ws.now(), note)`. The keyword check uses `next_todo`/`log_plan` as plan 4 does, and the prompt is plan 4's (`Request::new("Note: ", "todo-note", ..)`). Done on a repeating entry echoes `REPEATER_MESSAGE`, or plan 6's repeat behaviour if plan 6 has landed. Logging is not implemented a second time.
   - The Esc difference is a named exception in Global Constraints: Esc cancels the drop and writes less than `C-c C-t`, never more.
   - Byte equality is asserted for the no-note path and the confirmed-note path.
   - The default stays, as a question to the user.
8. **A tag board could write wrong bytes into a heading (Builder's calls "Boards", Task 5).** The query's `tag` field is own tags plus `#+FILETAGS`. Two consequences:
   - A card in column `work` only through `#+FILETAGS: :work:` cannot have `work` removed, so "remove the source tag, add the target" left it in both.
   - A card with two of the board's tags had no defined column. Dropping it removed one tag and left the other, so it could land in a column the user did not choose.
   *Fix (applied).*
   - A card's column is the first board tag, in `by:` order, that it has (own or filetag).
   - A drop to tag `T` sets the heading's **own** tags to: own tags minus every board tag, then `T` appended. Other tags keep their order. `(other)` removes every board tag.
   - If the source column comes from `#+FILETAGS` (or inheritance), the drop is refused with `<tag> comes from #+FILETAGS; nothing was changed`.
   - New tests: `drop_edit_tags_multi_board_tags` and `drop_from_filetag_column_refused`.
9. **Ordinary Emacs editing turned a view into an error (Q1, Tasks 3, 12).** The check showed that `M-q` or auto-fill inside the block merges every key line into one paragraph. The parser would then read `from: folder where: …` as one bad `from:` value. The view would break because of a routine Emacs command. The format's trailing ` # …` comments also merge, and HTML and Markdown export them as text.
   *Fix (applied; tightening only).*
   - The parser is fill-tolerant. A line starting with a known key starts a clause. A line starting with another `name:` is an unknown line, kept as it is. Any other line continues the previous clause. A known key after whitespace starts a new clause mid-line. So Emacs' recorded filled form parses to the same `ViewSpec`. Task 3's test input is that text, pasted, so the test does not depend on Task 12.
   - Comments are whole lines starting with `# ` (Org comments: kept, never filled, never exported). A trailing ` # …` is no longer comment syntax; it is part of the value.
   - `#+begin_view`/`#+end_view` match case-insensitively.
   - Task 12's Emacs golden runs `fill-paragraph` on a block and asserts that the parse is unchanged.
   - `view-save` on a block whose clauses share a line writes those clauses one per line, as an explicit user edit. Unknown lines are kept.
   - Q1's export claim is corrected. Whether to keep `#+begin_view` at all is a user question.
10. **Four tasks were too big for one ~30-turn implementer.**
    - Task 7: the org-view row, editor rendering, the chips, an input, the commits and undo, plus 14 tests.
    - Task 8a: closed and open paths, every preflight refusal, and property and tag edits.
    - Task 9: the tab, the picker, the evaluation pipeline, table and cards, jump, `AppData` state, virtualisation.
    - Task 11: rendering, keyboard move, pointer drag, hooks.
    *Fix (applied).* These are split into 7a/7b, 8a-1/8a-2, 9a/9b and 11a/11b, using letter suffixes so no other number moves. The Review Focus pointers and the File map are re-pointed.

## Minors

Applied:

1. Messages: plan 5's lock text is `<name> is being edited in Emacs; nothing was moved`, not `is open in Emacs (lock)`. All of plan 5's preflight texts are reused with the tail `nothing was changed`: lock, unresolved changes, not UTF-8, being saved.
2. Task 1 "consumes plan 4's `Stamp` parsing", but `Stamp` only writes; nothing parses one. Planning dates come from plan 6's `timestamp_at`/`Timestamp` if plan 6 has landed. Otherwise Task 1 adds a small pure `org_core::planning_dates(doc, idx)`, and plan 6 later folds it into its parser. Priority comes from `Headline.priority`.
3. Task 2a: plans 4–6 have no tag op, so `set_tags` is required, not "only if".
4. Gate: add a no-GPUI check: `cargo tree -e normal -p <crate>` must not contain `gpui`, for `org-core`, `org-index`, `org-view`, `en-ext`, `en-search` and `org-query`.
5. `pub enum From` shadows the prelude trait. It is renamed `Scope`.
6. Task 1: the constant is `VERSION` (bumped 2 to 3), not `CACHE_VERSION`. `end` is `Headline.subtree_end` (the next heading at the same or a higher level, or EOF), not "the next heading's offset".
7. `from: file` means the file that holds the view block, not the active tab.
8. `drop_edit` returns `Result<Option<Edit>, DropError>`, because a same-column drop is `Ok(None)`.
9. `evaluate` takes `&EvalOptions { tag_inherit }`. Task 4 runs before Task 6's setting exists.
10. Task 12: `emacs_roundtrip`'s golden comes from `tools/org-golden-view.{sh,el}` (Emacs 30.2 `--batch -Q`, temp `HOME`, no lock files, `timeout 60`, as in plan 4's driver). The test reads only committed goldens.
11. A drop made before the re-evaluation that follows an earlier edit to the same file is refused with the outline text. After the re-evaluation it succeeds. This defines `two_drops_in_a_row_second_uses_fresh_basis`.
12. The view tab follows plan 3's `CollectView` pattern (a non-editor tab). It has no path, so no save, close prompt, check or file state reaches it.
13. A view's local `show` kind is stored in `view-state.json` via `AppData::write`, keyed by `(root-relative path, view name)`.
14. If plan 8 has landed first, its gate grep forbids `from_millis(` under `crates/en-app/src`. Views use no timers of their own.
15. The board's keyboard moves (`Shift+Left/Right`) need a key context. `ViewTab` is named, and it joins `PropertyField > Input` in CLAUDE.md's exact context list (Task 14).

Ledgered, not applied:

16. Plan 6's earlier draft had its own `MotionCue`/`EditorEvent::Motion`. Its architect round, in progress, replaces that with plan 8's `MotionEvent`, defined once in en-editor, and plan 9 now follows that placement. The coordinator should confirm that plan 8's Task 2 adopts the en-editor home (`events.rs` as a re-export).
17. Export (a later plan): emacsnext's own exporter should skip view blocks. Org's LaTeX exporter fails on them unless the user defines `\newenvironment{view}`.
18. Cards have variable heights (chips wrap), so board columns need gpui's `list`, not `uniform_list`. One clause was added to Builder's calls ("Large folders"). No test is needed.
19. Task 12 is the fullest of the remaining tasks. If it runs past 30 turns, split the editor header row from `view-new`/`view-save`.

## Questions for the user

1. **The view block format.** `#+begin_view` is a valid Org special block and Emacs handles it well. However, exporting the file to LaTeX/PDF fails, and HTML or Markdown export shows the query lines as text. The plan now tolerates `M-q`. Keep `#+begin_view` (default), or store views in a heading's properties (Q1 option b), which never exports and never fills?
2. **Esc at the note prompt after a drop.** In `C-c C-t`, Esc still changes the state (without a note), as Org does. On the board, the default is that Esc cancels the drop and nothing changes. Keep the board default, or match `C-c C-t`?
3. **Tag boards with `#+FILETAGS`.** A card that sits in a column only because of the file's tags cannot be dragged out of it (refused with a message). Is that acceptable, or should such cards be hidden from tag boards?

## Final task list

1, 2a, 2b, 3, 4, 5, 6, 7a, 7b, 8a-1, 8a-2, 8b, 9a, 9b, 10, 11a, 11b, 12, 13, 14, 15 (21 tasks; the Opus branch review is still at Task 15).
