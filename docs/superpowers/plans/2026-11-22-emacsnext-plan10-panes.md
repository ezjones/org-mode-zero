# emacsnext Plan 10 — Panes with Emacs keys — Implementation Plan

Loop label / slug: `plan10-panes`. High-risk: it reworks plan 4's "one editor owns an open file" into one buffer shown by several views, and every save, pause, reload, undo, capture and refile path runs through that change. One Opus review of the branch before it lands (Task 11).

Architect: architect-1 APPROVE WITH CHANGES (2026-11-22), required edits 1-8 applied. Ruling: `docs/superpowers/reviews/plan10-panes/architect-1.md`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Emacs windows in emacsnext. `C-x 2` / `C-x 3` split the focused pane, `C-x 0` / `C-x 1` / `C-x o` close, keep and cycle panes, and the `C-x 4` family opens a file or buffer in the other pane. The same file can show in two panes: one shared text and one undo history, while each pane has its own caret, scroll, folds and narrowing (the user's option A). Extras the user picked: splits and resizes animate, inactive panes dim, a heading can be dragged from one pane to another to refile it, an outline pane follows the caret, and an agenda pane updates as you type.

**Architecture:**
- **en-editor** gets a shared **`Buffer`** entity (`crates/en-editor/src/buffer.rs`). It owns what is the file's: the `Document`, the `Lines` classification, `Defaults`, the version, the undo stack, the saved id, read-only and the path. `OrgEditor` becomes a **view**: it holds `Entity<Buffer>` and keeps what is the pane's (the `View` with folds and narrowing, the `Styler`, the `ListState`, point, mark, find, IME composition, kill ring).
- **One door, synchronous followers.** `OrgEditor::apply` stays the only door for a change to the text. It edits the buffer, patches its own view, then updates every other view of that buffer in the same call with the same `Change` (the `Reparse` and `LinesChange` the buffer just made). A follower re-rows only the edited section, as the origin does. No view is ever behind the buffer, because `View::apply_edit` needs the document exactly as it is after that one change.
- **en-app**: a pane is a dock tab group (plan 2 Task 9b's `DockArea`). A view is a `TabPanel` holding an `OrgEditor`. `crates/en-app/src/panes.rs` holds the pane commands and the lookups that replace "the tab of this path": `views_of(path)`, `view_for(path)` (the focused view, else the most recently focused one). `FileState` stays keyed by path, so it is already one per buffer. Save, autosave, pauses, reload, capture and refile read the buffer through any view and compare buffers, never editors.
- **Extras** come after the core is safe: paint-only motion on plan 8's `fx` and tokens (`pane_motion.rs`), pane-to-pane heading drag on plan 5's move engine (`pane_drag.rs`), `outline_pane.rs`, and a live agenda pane on plan 7's `AgendaView`.

**What the dock gives and lacks (read from `crates/en-app/src/dock.rs`, `workspace.rs` and gpui-base 0.9.0's `dock_area.rs`):**
- Gives: tab groups, `InsertTarget::Split { node, placement, size }` (Right, Bottom), `move_panel`, `remove_panel` with focus handoff, `set_split_sizes`, `layout().root().walk`, drag-and-drop of tabs between groups, the skin (`Skin`, `Groups`) we draw tab bars with.
- Lacks: two tabs sharing one buffer (each `TabPanel` owns its own `OrgEditor` with its own `Document`); a way to split without moving a tab (`Workspace::split` moves the active tab into a new group and only works with two or more tabs); `find_tab(path)` assumes one tab per path; layout is not persisted.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0` (GPUI from `gpui-pre =0.3.11`), plan 1–8 crates. No new dependency.

**Spec:** `docs/superpowers/specs/2026-11-21-emacsnext-user-requests.md` section 5, first bullet (user, 2026-11-21: "pane splitting too with C-x-3 etc the emacs defaults but with our panes"; chose A; picked extras from idea 8). The plan argues from it, from `docs/superpowers/specs/2026-11-17-emacsnext-design.md` ("en-app", "Keys"), and from plan 4's, 5's, 7's and 8's Global Constraints, which stay binding.

**Base:** `main` at `4230196` (plans 1–7 merged). Plan 8 (`2026-11-21-emacsnext-plan8-motion.md`) is merged before Task 1: Task 7 uses its `motion::{tokens, fx, Motion}` and adds `MotionEvent` variants. Plan 9 comes after this plan; nothing here depends on it. Where plan 8 renamed something this plan names, follow the code on main and the plan's intent, and say so in the task report.

## Builder's calls (decided here; the user can override)

- **Pane = tab group, view = tab.** `C-x 2` / `C-x 3` make a new group below / right of the focused one, holding one new view of the focused tab's buffer. The new view copies the source view's point, folds, narrowing and scroll (`ViewState`), as Emacs's new window starts at the old window's point. Focus stays in the original pane (Emacs).
- **The other view's point stays put.** A follower's point, mark and quiet mark map through the change like an Emacs window-point marker: text inserted exactly at the point goes after it, text deleted around it collapses it to the deletion's start, then the usual clamp (char boundary, never before the BOM, never between `\r` and `\n`, the follower's own visible point).
- **Folds and narrowing are per view.** An edit in pane A inside text that pane B has folded leaves B folded (the reveal happens only in the view that edits). B's narrowing follows the text; when its root heading is deleted, B widens.
- **Undo is per buffer; grouping is per view.** One history for the file. Typing merges into the open group only when the same view made the previous edit; a follower never closes or opens a group. `C-/` in either view undoes the newest change, whichever view made it, and moves that view's point to it.
- **Kill ring stays per view.** Yank already reads the clipboard first, so a kill in one pane yanks in the other. A global ring is a later note.
- **Motion events come from the view that acted.** `MotionEvent`s for a change (checkbox, TODO, table, heading moved) are emitted once, by the origin view; followers only re-row.
- **Opening a file opens it in the focused pane** (Emacs's `find-file` / `switch-to-buffer`). If the focused pane has a tab of that file, it is selected; else, if the file is open elsewhere, a new view of that buffer is added to the focused pane (no disk read); else it is read as today. Sidebar clicks, `C-x C-f`, `C-x b`, search results and link follows all use this rule. (Question 1.)
- **`C-x 0` and `C-x 1` never close a file.** The closed pane's tabs move to the neighbouring pane (`C-x 1`: into the kept pane); a moved tab whose buffer the receiving pane already shows is closed instead (its fold state is remembered first). A non-last view closes with no question. (Question 2.)
- **`C-x k` / Ctrl+W closes the tab, which is one view.** The last view of a dirty file asks or saves exactly as plan 4 does; any other view just closes. (Question 3.)
- **Splitting a tab that is not a file** (Settings, Agenda, a collect list) opens the new pane on a view of the most recently focused file buffer; with no file open, it echoes `No file to show in a new pane`. (Question 4.)
- **`C-x 4 f` / `C-x 4 b`** show the file or buffer in the other pane (the next one in `C-x o` order) and focus it; with one pane they split right first. Agenda `Tab` (`agenda::jump_other`) and Embark's "open in split" use the same `show_in_other_pane`.
- **Resize** (`C-x ^`, `C-x }`, `C-x {`, `C-x +`): one press moves the split by `RESIZE_STEP` (5% of the split's extent), never below `MIN_PANE_PX` (160 px); `C-x +` makes the panes of every split equal.
- **Inactive panes dim** with a scrim of the pane background at `INACTIVE_SCRIM` (0.3 alpha) over the pane's content; the scrim takes no mouse events. The inactive pane's caret is drawn as when the window is inactive (no blink). Setting `dim_inactive_panes` (default `true`).
- **Split and resize motion is paint only.** The dock sizes are final at the key and each editor wraps once at its final width. The motion is a cover quad in the pane background that retreats from the old divider to the new one (`MID`, `EASE_OUT`), and a fade-in of the new pane's content; a closed pane's cover fades out (`FAST`). No layout per frame.
- **The outline pane** is one pane at a time, `OUTLINE_PANE_PX` (280 px) to the right of the focused pane. It shows the headings of the most recently focused file view, marks the heading owning that view's caret, scrolls it into view, and a click jumps that view there and focuses it.
- **The agenda pane** is plan 7's agenda tab moved into its own pane to the right (40% of the width), or opened there. While an agenda is visible in any pane, an edit in any buffer refreshes that file's index entry from the buffer `LIVE_AGENDA_MS` (400 ms) after the last edit, so the agenda follows typing without a save. With no visible agenda, nothing extra runs.
- **Pane drag.** A heading's gutter bullet (#116) starts a drag after the pointer moves past GPUI's drag threshold; a click still narrows. Drop targets are heading rows of any editor pane, with the sidebar's zones (top quarter Before, bottom quarter After, middle Into). The drop builds plan 5's `HeadingRef`/`DestRef` with `Basis::Buffer` and calls `move_heading`; nothing else writes.
- **Not persisted.** The pane layout is not saved across restarts in this plan. (Question 5.)

## Global Constraints

Plans 1–8's constraints stay binding: CLAUDE.md "Rules" and the plan 2–6 rules sections, and plan 7's and plan 8's Global Constraints. Restated for two views of one buffer, and added:

- **One door for user files, unchanged.** A user file's bytes reach disk only through `org_store::save` (or `save_pair` for closed files), called for an open file only from `Workspace::save_file`. A buffer shown in two panes is saved once per `save_file` call, from the buffer's text; no view writes, and no path is written once per view. No new writer; the gate's fs-write grep is unchanged.
- **The hash check is never skipped.** There is one `FileState` (one `Expect`, one pause, one lock, one `saving` flag) per path, shared by every view of that buffer. Opening a second view never re-reads the file, never makes a second `FileState`, never resets `expect`. Keep mine adopts the version its bar was raised for, from whichever view it is pressed.
- **Never save a lossy tab.** Lossy and read-only live in the buffer, so every view of a lossy file is read-only and `save` refuses it with `SaveError::Lossy`.
- **Emacs locks and pauses are per buffer.** A lock, a conflict pause or a pending deletion blocks saves, autosaves, moves and captures from every view of that buffer; "Save anyway" from any view skips only the lock test.
- **Autosave** runs 2,000 ms after the last edit in any view, on closing the last view, on blur and quit, always through `save_file`. It is paused while an IME composition is marked in any view of the buffer (`Buffer::composing`), and a composition in one view ends (commits as typed) when another view edits the buffer.
- **Undo is per buffer.** One undo stack per buffer; each command is one step; typing groups up to 20 characters and only with the same view's previous edit; a follower's update never closes, opens or merges a group; undo restores bytes, not fold or narrow state, and shows the edited place in the view that undid. A reload clears the one history and keeps each view's folds by outline path. Undoing an arrival puts the subtree on the undoing view's kill ring.
- **Per-keystroke work is bounded.** A keystroke does the buffer's edit once (one splice, one section re-scan, one `Lines` patch). Each view, the origin and every follower, then does only `View::apply_edit` with that `Change`, `Styler::apply_edit` and a `ListState::splice`: it re-rows only the edited section, and only its drawn rows restyle. No follower re-parses, re-classifies or rebuilds rows from scratch for a plain edit. Typing budget with two views of `journal(3_500_000, 7)`: median under 16 ms per keystroke (Task 3a, `gate.sh --full`).
- **No view is ever behind.** Every view of a buffer is updated with each `Change` inside the `apply` call that made it, before any other code can read the buffer. No editor method updates another editor outside that follow loop, and the follow loop never runs while another view is being updated.
- **Fold state and narrowing per view.** Folds, narrowing, scroll and caret are each view's own. A move keeps each moved heading's fold state in every view; a subtree arriving from another file arrives folded in every view; an insert from outside (capture, refile, agenda) is refused when it reaches outside the narrowing of any view of that buffer (today's single-view rule, kept for each view; Question 6).
- **The caret never sits between `\r` and `\n` or before the BOM, in any view.** A follower's mapped point goes through the same `clamp` the origin's does. Added newlines are the file's newline; the BOM is never moved.
- **Buffer identity, not editor identity.** Every check that today compares "the tab's editor" with a remembered editor (`Workspace::checked`, `capture_buffer_pre`, the move engine's `BufSide`) compares buffers (`Entity<Buffer>` equality), so a focus change between a preflight and its apply never refuses a valid change, and a closed-and-reopened file never passes as the same.
- **Motion is paint only (plan 8).** Splits, resizes, closes and the dim crossfade never delay a key's effect on layout, focus, text or bytes. Durations and curves come from `motion/tokens.rs` only; new triggers are new `MotionEvent` variants, never new timing constants. `motion = off` shows end states and requests no frame.
- **Keys.** Every new command is in `crates/en-ext/src/lib.rs`'s tables for all three presets ("—" allowed); no other file spells a key string. `no_conflicts`, `no_shadowing` and `no_prefix_clash` pass in every preset; no Windows row begins with `ctrl-x` or `ctrl-c`; `alt-enter` stays zen. Commands run through `Workspace::run_command`.
- **Tests never write outside a tempdir.** Every writing, `create_dir_all` and `set_permissions` line ends `// gate: allowed`; `EMACSNEXT_WRITE_GUARD=1` is read at run time; never touch `~/org` or the Windows Documents\org folder.
- **Headless tests** use `#[gpui_kit::test]` and assert on text, offsets, rows, file bytes, echo text, state and event lists, never font metrics or pixels. Drags call the handlers (`pane_drag_start`, `pane_hover`, `pane_drop`) directly; resizes call the commands; Linux runs set `WAYLAND_DISPLAY=`.
- **Few tests (user, 2026-11-22).** Each task lists only the 3–6 tests that cover its acceptance bullets and the safety boundary. No exhaustive matrices, no property tests unless one is the only way to prove a safety rule, no test per edge case. The implementer adds no tests beyond the task's list except to pin a bug found while implementing.
- **Every task:** test first (Expected: FAIL), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. Task 11 runs `tools/gate.sh --full`.

## Review Focus

For the one Opus review of the branch (Task 11). Most likely to bite first.

1. **Two views never mean two saves, a skipped check or a lost edit.** Save from either view writes the buffer once and both tabs turn clean; a conflict raised while pane B is focused blocks pane A's save; keep mine from B adopts the bar's version.
   → Task 4a `save_from_either_view_writes_once`; Task 4b `conflict_pauses_both_views`.
2. **Closing a view never discards or closes the file.** Closing a non-last view of a dirty file asks nothing, keeps the buffer dirty and its `FileState`; the last view asks or saves as plan 4; quit counts and saves each dirty file once, not once per view; `C-x 0` / `C-x 1` move tabs, never close a buffer.
   → Task 4a `close_one_view_of_dirty_file_asks_nothing`, `quit_counts_each_dirty_file_once`; Task 5 `delete_window_moves_tabs_to_neighbour`.
3. **No view reads a buffer it has not followed.** An edit made from the workspace through one view (capture, agenda TODO, refile) leaves the other view's rows equal to rows built fresh from the buffer, in the same turn; no re-entrant update panic.
   → Task 3a `typing_in_one_view_shows_in_the_other`; Task 4c `capture_into_file_shown_twice`.
4. **One undo history, sane grouping.** Typing in A with B open is still one group; undo in B undoes A's edit; `is_dirty` agrees in both views after undo to the saved state.
   → Task 3a `undo_in_either_view_one_history`.
5. **A follower's caret is legal.** In a CRLF file with a BOM, deleting text before B's caret never leaves it between `\r` and `\n` or before the BOM; an insert at B's caret leaves B before it.
   → Task 3a `follower_point_maps_and_clamps`.
6. **Preflights compare buffers.** Focus moving to the other view between a capture's or refile's preflight and its apply never refuses it; a narrowed view refuses an outside insert even when the other view is wide; the arriving subtree is folded in both views.
   → Task 4c `capture_into_file_shown_twice`, `refile_into_open_target_with_two_views`, `capture_refused_when_any_view_narrowed_outside`.
7. **Big files with two panes.** Typing with two views of `journal(3_500_000, 7)` stays under 16 ms median; a split lays the new view out once; the outline pane does not rebuild while typing in a body.
   → Task 3a `two_views_typing_budget`; Task 7 `split_lays_out_once`; Task 9 `outline_typing_body_no_rebuild`.
8. **Pane drag uses plan 5's protocol.** Dropping across files writes the target before the source, a stale drag is refused, a drop inside its own subtree is no target.
   → Task 8 `drag_between_two_files_refiles`, `stale_drag_refused`, `drop_on_own_subtree_is_no_target`.

---

## Shared interfaces

### en-editor (Tasks 1, 2a, 2b, 3a, 3b)

```rust
// crates/en-editor/src/buffer.rs
pub struct Buffer { /* doc, lines, defaults, version, undo, read_only, path, views: Vec<WeakEntity<OrgEditor>> */ }

/// What one edit did, for every view of the buffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub version: u64,               // the buffer's version after the edit
    pub splices: Vec<Splice>,       // sorted by (from, to), as applied
    pub reparse: org_core::Reparse,
    pub lines: org_view::LinesChange,
    pub origin: u64,                // the view's entity id (as_u64)
    pub moved: Vec<org_core::Moved>,  // apply_moved's `MoveOp.moved`; empty for any other edit
}

impl Buffer {
    pub fn new(doc: Document, path: Option<PathBuf>, defaults: Defaults) -> Buffer;
    pub fn document(&self) -> &Document;
    pub fn text(&self) -> &str;
    pub fn lines(&self) -> &org_view::Lines;
    pub fn defaults(&self) -> &Defaults;
    pub fn version(&self) -> u64;
    pub fn path(&self) -> Option<&PathBuf>;
    pub fn read_only(&self) -> bool;
    pub fn state_id(&self) -> u64;
    pub fn is_dirty(&self) -> bool;
    pub fn can_undo(&self) -> bool;
    pub fn can_redo(&self) -> bool;
    pub fn composing(&self, cx: &App) -> bool;          // any live view has marked text (Task 3b)
    pub fn view_count(&self) -> usize;                   // live views (Task 3a)
    pub fn undo_len(&self) -> usize;                     // entries on the undo stack (test accessor)
    /// Apply `splices` and record them for undo (Undo/Redo kinds record nothing). `before`/`after` are carets.
    pub fn edit(&mut self, splices: Vec<Splice>, kind: EditKind, origin: u64, before: usize, after: usize) -> Change; // `after` is the raw caret
    /// The origin view calls this after its own clamp, so the recorded `after` stays the clamped caret (as today).
    pub fn set_last_after(&mut self, p: usize);
    /// The last edit's `Change` (Task 9 reads it to see whether headings changed).
    pub fn last_change(&self) -> Option<&Change>;
    /// Replace the document. `clear_undo`: a reload (history cleared, saved id 0); false: a re-parse with new defaults.
    /// Returns the old document for the views to carry their folds from.
    pub fn swap(&mut self, doc: Document, clear_undo: bool) -> Document;
    pub fn mark_saved(&mut self, id: u64);
    pub fn set_read_only(&mut self, on: bool);
    pub fn set_path(&mut self, p: PathBuf);
}
impl EventEmitter<BufferEvent> for Buffer {}
#[derive(Debug, Clone, PartialEq, Eq)] pub enum BufferEvent {
    Saved, PathChanged,                  // tabs re-render their titles
    Edited { heads_changed: bool },      // emitted once per edit by the origin's `apply` (Task 3a); true when `reparse.heads`/`new_heads` or any heading level changed
}

/// Where a view's offset `p` lands after `splices`: like `org_core::map_offset`, except that an insert exactly at
/// `p` leaves `p` before it (an Emacs window-point). Pure.
pub fn map_view_point(splices: &[Splice], p: usize) -> usize;
```

`UndoStack::record` gains `origin: u64`; an entry merges only with a top entry of the same origin. `EditKind`, `UndoStack`, `KillRing` keep their files.

```rust
// crates/en-editor/src/editor.rs (changed signatures: the file's facts now need `cx`)
impl OrgEditor {
    pub fn new(doc, path, initial, theme, cx) -> Self;                       // unchanged: makes its own Buffer
    pub fn new_view(buffer: &Entity<Buffer>, state: ViewState, theme: EditorTheme, cx: &mut Context<Self>) -> Self; // Task 3a
    pub fn buffer(&self) -> &Entity<Buffer>;                                  // Task 2b
    pub fn document<'a>(&self, cx: &'a App) -> &'a Document;                  // Task 2a, was document(&self)
    pub fn text<'a>(&self, cx: &'a App) -> &'a str;
    pub fn version(&self, cx: &App) -> u64;
    pub fn path<'a>(&self, cx: &'a App) -> Option<&'a PathBuf>;
    pub fn read_only(&self, cx: &App) -> bool;
    pub fn is_dirty(&self, cx: &App) -> bool;
    pub fn state_id(&self, cx: &App) -> u64;
    pub fn reload_document(&mut self, doc: Document, read_only: bool, cx: &mut Context<Self>); // Task 3b: replaces replace_document; every view carries folds, point, narrowing by outline path
    pub fn fold_arrived(&mut self, heads: Range<usize>, cx: &mut Context<Self>); // Task 3b: folds `heads` in this view and every other view
    pub fn set_pane_active(&mut self, on: bool, cx: &mut Context<Self>);     // Task 7: caret drawn as inactive when false (AND-ed with window_active)
    pub fn remeasures(&self) -> usize;                                       // Task 7 test accessor: remeasure_all calls
    pub fn last_follow(&self) -> Option<org_view::RowsChange>;               // Task 3a test accessor: the rows the last follow replaced
}
```

`set_defaults`, `set_read_only`, `set_path`, `mark_saved`, `undo`, `redo` keep their names and act on the buffer; a buffer-level change (`set_defaults`, `reload_document`, `set_read_only`, `set_path`) reaches every view, so calling it on one view is enough and calling it on each view is harmless.

### en-app (Tasks 4a–10)

```rust
// crates/en-app/src/panes.rs
pub const RESIZE_STEP: f32 = 0.05;
pub const MIN_PANE_PX: f32 = 160.;
pub const OUTLINE_PANE_PX: f32 = 280.;
pub const INACTIVE_SCRIM: f32 = 0.3;
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum SplitDir { Below, Right }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Resize { Taller, Wider, Narrower, Balance }

impl Workspace {
    pub fn views_of(&self, path: &Path, cx: &App) -> Vec<Entity<TabPanel>>;   // live panels showing path, open order
    pub fn view_for(&self, path: &Path, cx: &App) -> Option<Entity<OrgEditor>>; // focused view of path, else most recently focused, else first
    pub fn buffer_of(&self, path: &Path, cx: &App) -> Option<Entity<en_editor::Buffer>>;
    pub fn buffer_paths(&self, cx: &App) -> Vec<PathBuf>;                      // open files, once each, open order
    pub fn pane_count(&self, cx: &App) -> usize;                               // = group_count
    pub fn pane_order(&self, cx: &App) -> Vec<NodeId>;                         // layout order (C-x o)
    pub fn split_pane(&mut self, dir: SplitDir, window: &mut Window, cx: &mut Context<Self>); // Task 4a (no keys), Task 5 (keys)
    pub fn delete_pane(&mut self, window, cx);                                 // Task 5
    pub fn only_pane(&mut self, window, cx);                                   // Task 5
    pub fn other_pane(&mut self, window, cx);                                  // Task 5
    pub fn show_in_other_pane(&mut self, path: &Path, at: Option<JumpTo>, window, cx); // Task 6; `at` puts the caret on a heading (agenda Tab, Embark's OpenSplit pass it)
    pub fn resize_pane(&mut self, r: Resize, window, cx);                      // Task 6
}
```

`find_tab_editor(path)` becomes a call of `view_for`; `find_tab(path)` returns the panel of `view_for`. The old `Workspace::split` and `split_when_open` are removed (Task 6 moves their callers to `show_in_other_pane`).

```rust
// MotionEvent variants added in crates/en-editor/src/motion.rs (Task 7; std types only; pane = NodeId::as_u64)
PaneSplit { pane: u64, new_pane: u64, below: bool },
PaneClosed { pane: u64 },
PaneResized { pane: u64 },
PaneFocused { from: Option<u64>, to: u64 },
```

```rust
// crates/en-app/src/pane_drag.rs (Task 8)
pub fn resolve(from: &HeadingRef, target: &Document, target_path: &Path, heading: usize, frac: f32, basis: Basis) -> Option<DestRef>; // pure; None for a drop on itself or inside its own subtree
impl Workspace {
    pub fn pane_drag_start(&mut self, panel: &Entity<TabPanel>, heading: usize, cx: &mut Context<Self>) -> bool;
    pub fn pane_hover(&mut self, panel: &Entity<TabPanel>, row: usize, frac: f32, cx: &mut Context<Self>);
    pub fn pane_drop(&mut self, panel: &Entity<TabPanel>, row: usize, cx: &mut Context<Self>) -> Task<MoveOutcome>;
    pub fn pane_drag_cancel(&mut self, cx: &mut Context<Self>);
}
```

`TabContent` gains `Outline(Entity<OutlinePane>)` (Task 9).

Task 4a adds the per-view subscription (infrastructure for Tasks 8-10): `Workspace` keeps one subscription per editor view for the view's lifetime, forwarding that view's `HeadingHover`, `HeadingDrop`, `PointMoved` and `Edited` events to the workspace (through the `TabPanel`'s `ws` handle, or a per-view subscription map). The command events (Todo, Refile, AskDate, ...) stay on `sync_active`'s active-editor subscription.

### Messages (exact text)

- `C-x 0` with one pane: `Attempt to delete minibuffer or sole ordinary window` (Emacs's text).
- Split with no file to show: `No file to show in a new pane`.
- Resize with no split along that axis: `No pane to resize against`.
- Outline pane with no file view: `No file to outline`.
- Pane drag refusals: plan 5's move engine texts, unchanged.

### The key table (Task 5; "—" = no row; several keys = several rows, the first is the label)

| Command id | M-x name | Emacs | Windows | macOS | Menu |
|---|---|---|---|---|---|
| `pane::split_below` | `split-window-below` | `ctrl-x 2` | `ctrl-k 2` | `cmd-k 2` | View, "Split Below" |
| `pane::split_right` | `split-window-right` | `ctrl-x 3` | `ctrl-\`, `ctrl-k 3` | `cmd-\`, `cmd-k 3` | View, "Split Right" |
| `pane::delete` | `delete-window` | `ctrl-x 0` | `ctrl-k 0` | `cmd-k 0` | View, "Close Pane" |
| `pane::only` | `delete-other-windows` | `ctrl-x 1` | `ctrl-k 1` | `cmd-k 1` | View, "Only This Pane" |
| `pane::other` | `other-window` | `ctrl-x o` | `ctrl-k o` | `cmd-k o` | View, "Next Pane" |
| `pane::find_file_other` | `find-file-other-window` | `ctrl-x 4 f`, `ctrl-x 4 ctrl-f` | `ctrl-k 4 f` | `cmd-k 4 f` | — |
| `pane::switch_buffer_other` | `switch-to-buffer-other-window` | `ctrl-x 4 b` | `ctrl-k 4 b` | `cmd-k 4 b` | — |
| `pane::enlarge` | `enlarge-window` | `ctrl-x ^`, `ctrl-x shift-6` | `ctrl-k ^`, `ctrl-k shift-6` | `cmd-k ^`, `cmd-k shift-6` | — |
| `pane::enlarge_h` | `enlarge-window-horizontally` | `ctrl-x }`, `ctrl-x shift-]` | `ctrl-k }`, `ctrl-k shift-]` | `cmd-k }`, `cmd-k shift-]` | — |
| `pane::shrink_h` | `shrink-window-horizontally` | `ctrl-x {`, `ctrl-x shift-[` | `ctrl-k {`, `ctrl-k shift-[` | `cmd-k {`, `cmd-k shift-[` | — |
| `pane::balance` | `balance-windows` | `ctrl-x +`, `ctrl-x shift-=` | `ctrl-k +`, `ctrl-k shift-=` | `cmd-k +`, `cmd-k shift-=` | — |
| `pane::outline` | `outline-pane` | — | — | — | View, "Outline Pane" |
| `pane::agenda` | `agenda-pane` | — | — | — | View, "Agenda Pane" |

All rows are in the `Workspace` context. Windows has no `ctrl-k` row in any context today and macOS no `cmd-k` row, so the prefixes are free (Task 5's test checks it). The Windows/macOS prefix is the Emacs digit after `Ctrl+K` / `Cmd+K`, with VS Code's `Ctrl+\` / `Cmd+\` for split right. If `check_keys` rejects a punctuation form, keep the `shift-` form only and say so in the report.

## File map

- Create: `crates/en-editor/src/buffer.rs`; `crates/en-editor/tests/it/{buffer,views}.rs`; `crates/en-app/src/{panes,pane_motion,pane_drag,outline_pane}.rs`; `crates/en-app/tests/it/{panes_buffer,panes_disk,panes_edits,panes_cmds,panes_other,pane_motion,pane_drag,outline_pane,agenda_pane}.rs`.
- Modify: `crates/en-editor/src/{lib,editor,undo,kill,ime,input,context,outline,list_cmds,table_cmds,date_cmds,motion,row}.rs`, `crates/en-editor/tests/it/perf.rs`; `crates/org-view/src/fold.rs` (Task 3b); `crates/en-app/tests/it/{tabs,agenda_actions}.rs` (Task 6); `crates/en-app/src/{lib,workspace,saving,dock,file_bar,file_move,capture_file,outline_move,agenda_actions,agenda_view,refile_ui,links,file_style,embark,mb_commands,commands,settings,settings_page,todo_ui,date_prompt}.rs` and the en-app tests whose `document()`/`text()`/`version()`/`path()`/`is_dirty()` calls gain `cx`; `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/it/keys.rs`; `docs/perf.md`; `CLAUDE.md` (a "Plan 10 (panes) rules" paragraph).

---

## Part A — the shared buffer (en-editor; high-risk)

### Task 1: en-editor — the `Buffer` type, `Change`, per-origin undo grouping (high-risk)

**Files:**
- Create: `crates/en-editor/src/buffer.rs`, `crates/en-editor/tests/it/buffer.rs`
- Modify: `crates/en-editor/src/{lib.rs, undo.rs}`

**Interfaces:**
- Consumes: `Document::edit`, `org_view::Lines::apply`, `org_core::map_offset`, plan 4's `UndoStack`.
- Produces: `Buffer`, `Change`, `BufferEvent`, `map_view_point`, `set_last_after`, `last_change` exactly as in Shared interfaces (no `views` yet: Task 3a adds it, and emits `BufferEvent::Edited`). `edit` records the raw `after` caret; the origin calls `set_last_after` with its clamped caret (today's recorded `after`, `editor.rs:521-526`). `UndoStack::record` takes `origin: u64` and merges only with the same origin. `OrgEditor` does not use `Buffer` yet; its own undo calls pass its entity id as the origin, so behaviour is unchanged.

- [ ] **Step 1: Write the failing tests** (`tests/it/buffer.rs`; plain struct calls, no window):
  - `edit_returns_change_and_bumps_version`: `* A\nbody\n`, insert `x` at 6: `version` goes 0→1, `text` is `* A\nbxody\n`, `Change.splices` is the one splice, `Change.lines` covers line 1 only, `is_dirty` is true, `last_change()` equals the returned `Change` and a body edit leaves its heads unchanged.
  - `undo_merges_only_same_origin`: three `Typing` edits from origin 1 at consecutive carets leave `undo_len() == 1`; a fourth from origin 2 at the next caret makes it 2.
  - `map_view_point_keeps_point_before_insert`: splice insert at 5 with `p = 5` gives 5; `p = 6` gives 6 + len; a delete `3..8` with `p = 6` gives 3.
  - `swap_reload_clears_history`: after two edits, `swap(doc, true)` returns the old document, `can_undo` is false, `state_id == 0`, `is_dirty` is false; `swap(doc, false)` keeps the history.
- [ ] **Step 2:** Run `cargo test -p en-editor --test buffer`. Expected: FAIL (no `buffer` module).
- [ ] **Step 3:** Implement `buffer.rs` and the `origin` argument in `undo.rs`. `edit` runs `doc.edit`, `lines.apply`, `version += 1`, and records undo unless the kind is `Undo` or `Redo`. `map_view_point` is a small pure function next to the type (org-core is unchanged).
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): shared Buffer type, Change record, per-view undo grouping`.

**Acceptance:**
- the buffer owns text, lines, defaults, version, undo, saved id, read-only and path;
- typing from two origins never merges;
- `OrgEditor` behaves exactly as before.

### Task 2a: en-editor and en-app — the file's accessors take `cx` (high-risk, no behaviour change)

**Files:**
- Modify: `crates/en-editor/src/editor.rs` (the accessors only); every `crates/en-editor/tests/*.rs`, `crates/en-app/src/*.rs` and `crates/en-app/tests/*.rs` call site

**Interfaces:**
- Consumes: Task 1.
- Produces: `document`, `text`, `version`, `path`, `read_only`, `is_dirty`, `state_id`, `can_undo`, `can_redo`, `defaults` gain `cx: &App` (Shared interfaces). They still read the editor's own fields; `cx` is unused for now (`_cx`). Every en-app source and test call site migrates in this task, so the workspace builds and the gate passes.
- No behaviour change, no new tests: the compiler finds every site, and the existing plan 4-7 suites are the check.

- [ ] **Step 1:** Change the accessor signatures. Run `cargo build --workspace --tests`. Expected: FAIL (every old call site).
- [ ] **Step 2:** Fix every call site in en-editor, en-app and the tests (add the `cx` argument).
- [ ] **Step 3:** Run `tools/gate.sh`. Expected: `gate: passed`, every existing test green with only `cx` arguments added.
- [ ] **Step 4:** Commit `refactor(editor): file accessors take cx`.

**Acceptance:**
- every existing test passes with only `cx` arguments added;
- no field moved yet.

### Task 2b: en-editor — `OrgEditor` reads and writes through its `Buffer` (high-risk, no behaviour change)

**Files:**
- Modify: `crates/en-editor/src/{editor,buffer,undo,kill,ime,input,context,outline,list_cmds,table_cmds,date_cmds,find,select,row}.rs`
- Modify (only a `cx` argument added at a call site; a `read_with(cx, |e, _| ..)` closure's `_` may become `cx`; no assertion or logic change):
  `crates/en-app/src/workspace.rs` (`narrowed_to`), `crates/en-editor/tests/it/{motion,bullets,heading_mark}.rs`,
  `crates/en-app/tests/it/{heading_style,heading_style_write}.rs`
- Test: `crates/en-editor/tests/it/buffer.rs` (two more tests; a module of the one `it` binary)

**Interfaces:**
- Consumes: Tasks 1, 2a.
- Produces: `OrgEditor` holds `buffer: Entity<Buffer>` and no `doc`, `lines`, `defaults`, `version`, `undo`, `read_only` or `path` field. `OrgEditor::new` creates the buffer. `buffer()` is public. The accessors from 2a now read the buffer. `apply` is `self.buffer.update(.., |b, _| b.edit(..))` then its own view patch with the returned `Change`; `undo`/`redo` take entries from the buffer. Helpers that read the text take `cx: &App` (`clamp`, `line_context`, `point_line`, `bom_len`, `heading_line_at_point`, `place`, ...).
- This task is mechanical: the compiler finds every site. No behaviour changes.
- Public methods that gain `cx` in this task: `line_context`, `heading_mark`, `bullet_visible`, `narrowed_title`,
  `narrowed_heading` (`&App`) and `clear_undo` (`&mut Context<Self>`). The 2a accessors relax to `&self` with `cx: &'a App`.
  `selection()` and `composing()` stay cx-free.
- `Buffer` may gain `pub(crate)` helpers that are outside Shared interfaces (`group_open`, `set_group_open`, `close_group`,
  `clear_history`, `peek_step`, `commit_step`, `set_note`, `set_defaults`). `Buffer::set_defaults` re-parses with the new
  defaults and calls `swap(doc, false)`, which `debug_assert`s that the text is unchanged.

- [ ] **Step 1: Write the failing tests** (`tests/it/buffer.rs`, `#[gpui_kit::test]`):
  - `new_editor_owns_a_buffer`: `OrgEditor::new` then `ed.read(cx).buffer().read(cx).text()` equals the document's text; typing `x` changes the buffer's `version` and `is_dirty`.
  - `editor_undo_is_the_buffers`: type `ab`, then `buffer.read(cx).can_undo()` is true; `ctrl-/` empties it and `is_dirty` is false.
- [ ] **Step 2:** Run `cargo nextest run -p en-editor --profile task -E 'test(/buffer::/)'`. Expected: FAIL (no `buffer()`).
- [ ] **Step 3:** Move the fields and fix every en-editor site. Borrow the buffer with `self.buffer.read(cx)` into a local, and drop that borrow before any `&mut cx` call.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed` with every existing test green (the plan 4-7 save, undo, refile and capture suites are the check that nothing changed).
- [ ] **Step 5:** Commit `refactor(editor): OrgEditor is a view over a shared Buffer`.

**Acceptance:**
- every existing test passes with only `cx` arguments added at the call sites listed above (as in 2a); no assertion changes;
- `OrgEditor` has no text-owning field left.

### Task 3a: en-editor — two views of one buffer: followers, points, undo, budget (high-risk)

**Files:**
- Create: `crates/en-editor/tests/it/views.rs`
- Modify: `crates/en-editor/src/{buffer,editor,undo,kill}.rs`, `crates/en-editor/tests/it/perf.rs`

**Interfaces:**
- Consumes: Task 2b.
- Produces:
  - `OrgEditor::new_view(buffer, state, theme, cx)`: a view starting from `state` (point, `View` clone, scroll), registered in the buffer's `views`. Dropped views are pruned on the next edit.
  - **The follow loop** in `apply`: after the buffer edit and the origin's own patch, each other live view gets `follow(&Change)`: `view.apply_edit(doc, lines, &change.reparse, &change.lines)`, `styler.apply_edit`, `list.splice`, point/mark/quiet mark through `map_view_point` then `clamp`, `goal`/`hovered`/`drag_anchor` cleared, search `marks` cleared, `cx.emit(EditorEvent::ViewChanged)` and `notify`. A follower never calls `place()` (it runs `self.undo.close()`, which would close the shared group, and emits `PointMoved`); it sets `point` directly, then runs `update_lit` and the two row remeasures. A follower with a find open ends it keeping its place (`find_end(true)`), so nothing stale is sliced or restored. A follower calls nothing that closes the undo group or emits `Edited`, `PointMoved` or a `MotionEvent`.
  - The origin view alone emits `Edited { version }` and the change's `MotionEvent`s, and the buffer's `BufferEvent::Edited { heads_changed }` (Shared interfaces; Task 9 consumes it).

- [ ] **Step 1: Write the failing tests** (`tests/it/views.rs`; two views A and B of one buffer in one window):
  - `typing_in_one_view_shows_in_the_other`: A types `xyz` on line 2 of a 40-line file; B's `text(cx)` equals A's, and B's `view().rows()` equal the rows of a fresh `View::new` over the buffer with B's folds; B's `last_follow()` replaced one row (the edited line's), not the file's.
  - `follower_point_maps_and_clamps`: a CRLF file starting with a BOM; B's point at the start of line 3; A deletes a range ending at B's point minus 1 and inserts `"\r\n"` before it: B's point is a char boundary, not before the BOM, not between `\r` and `\n`; an insert exactly at B's point leaves B before it.
  - `undo_in_either_view_one_history`: A types `abc` (one group, though B follows each key); in B `ctrl-/` removes `abc` and moves B's point there; `ctrl-?` in A brings it back; `is_dirty` agrees in A and B after undoing to the saved state.
  - `follow_from_outside_in_one_turn`: inside one `cx.update`, `A.update(apply)` then `B.read(..).view().rows()` already shows the change (no deferred catch-up); no panic.
  - `two_views_typing_budget` (`#[ignore]`, `gate.sh --full`, in `tests/it/perf.rs`): two views of `org_fixtures::journal(3_500_000, 7)`, 200 typed characters in A: median per key under 16 ms including B's follow.
- [ ] **Step 2:** Run `cargo test -p en-editor --test views`. Expected: FAIL (no `new_view`).
- [ ] **Step 3:** Implement. The loop takes the view list out of the buffer before updating views (no buffer borrow held during a view update).
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Run `cargo test --release -p en-editor --test perf two_views_typing_budget -- --ignored` once and put the median in the report.
- [ ] **Step 5:** Commit `feat(editor): several views of one buffer; followers re-row only the edited section`.

**Acceptance:**
- an edit in one view is in every view in the same call, rows patched, not rebuilt;
- a follower's caret is legal and stays before text inserted at it;
- one undo history; typing groups as before.

### Task 3b: en-editor — reload, re-parse, moves, arrivals, folds, narrowing and composition across views (high-risk)

**Files:**
- Modify: `crates/en-editor/src/{buffer,editor,outline,ime,context}.rs`, `crates/en-editor/tests/it/views.rs`; `crates/org-view/src/fold.rs` (narrowed followers, below); `crates/en-app/src/saving.rs` (`reload_tab` calls `reload_document`; its carry code moves into the editor)

**Interfaces:**
- Consumes: Task 3a.
- Produces:
  - `reload_document(doc, read_only, cx)`: `Buffer::swap(doc, true)`, then each view carries its own folds (`org_view::carry_folds`), point (`carry_point`) and narrowing (by outline path) from the old document. Replaces `replace_document`; plan 4's `reload_tab` logic moves here.
  - `set_defaults`: `swap(reparsed, false)`, then each view carries as above. The early return on equal defaults stays, and is correct because the change reached every view.
  - `apply_moved`: `Change.moved` carries the moved ranges; each follower reads its own `head_folds(mv.from)` before its `apply_edit` and sets them at `mv.to` after, as the origin does.
  - `fold_arrived(heads, cx)`: folds `heads` in every view.
  - `Buffer::composing(cx)`; a follower with marked text unmarks it (the text stays as typed) when another view edits.
  - `set_read_only` sets the buffer and notifies every view.
  - The loop that reaches every view in `set_defaults` and `reload_document` skips the calling view (it is leased) and copes with a call from inside `cx.new` (`opened` calls `e.set_defaults` at `workspace.rs:2327`, before the view is in the buffer's list).
  - `org_view::View::apply_edit` (`fold.rs:501-509`): on the partial path (heading levels unchanged) it must clip the rebuilt line range to the accessible lines (`acc_lines`) of a narrowed view; when the intersection is empty the rows are only shifted. `build`'s `lo` still starts at a headline or line 0: clamping `lo` to the narrowed range's first line (the root's headline) satisfies that. Without this a narrowed follower gets rows outside its narrowing (`rows::build` treats headings outside the narrowing as visible). Pure data in org-view; plan 8 also touches org-view.

- [ ] **Step 1: Write the failing tests** (`tests/it/views.rs`):
  - `reload_keeps_each_views_folds`: A has `* A` folded, B has `* B` folded; `reload_document` with `* B` moved above `* A` and text changed: A still folds `A`, B still folds `B`, undo is empty in both, neither is dirty.
  - `move_keeps_folds_in_both_views`: `M-↓` in A on folded `* A`; in B, where `* A` was also folded and `* B` open, both keep their state after the move.
  - `edit_inside_other_views_fold_keeps_it_folded`: B folds `* A`; A (unfolded) types in `* A`'s body; B's rows still show `* A` folded and B's point is not inside hidden text.
  - `narrowed_follower_tracks_and_widens`: B narrowed to `* B`; A inserts a line above `* B`: B's narrowed range shifts and B shows the same rows; A deletes the `* B` subtree: B is widened. Also: after A's insert above `* B`, B's rows equal rows built fresh for B's narrowing (no row outside it).
  - `composition_ends_when_other_view_edits`: B composing (`marked` set); `Buffer::composing` is true; A types: B's marked text is committed, `composing` is false.
- [ ] **Step 2:** Run `cargo test -p en-editor --test views`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): reload, re-parse, moves and arrivals reach every view with its own folds`.

**Acceptance:**
- whole-document changes and structure moves keep each view's own fold, point and narrowing;
- a composition never survives another view's edit;
- read-only reaches every view.

---

## Part B — the workspace owns buffers, not tabs (en-app; high-risk)

### Task 4a: en-app — views in panes, one save per buffer, closing views (high-risk)

**Files:**
- Create: `crates/en-app/src/panes.rs`, `crates/en-app/tests/it/panes_buffer.rs`
- Modify: `crates/en-app/src/{lib,workspace,saving,dock}.rs`

**Interfaces:**
- Consumes: Tasks 3a, 3b.
- Produces:
  - `views_of`, `view_for`, `buffer_of`, `buffer_paths`, `pane_count` (Shared interfaces). A most-recently-focused list (`focus_order: Vec<EntityId>`) updated in `panel_focused`.
  - `split_pane(dir)` without keys: a new `TabPanel` with `OrgEditor::new_view` of the focused view (`view_state()`), put in a new group (`InsertTarget::Split { placement: Bottom | Right }`), focus kept in the original pane. No disk read, no new `FileState`, no lock check.
  - `save_file`, `landed`, `restart_idle_for`, `refresh_from_buffer`, `refresh_after_save`, `index_version_at_open`: read the buffer through `view_for`; `landed` calls `mark_saved` once on the buffer.
  - Autosave never depends on one view staying alive: `restart_idle_for`'s timer holds a `WeakEntity<Buffer>` (not a weak editor, `saving.rs:322`) and reads the path from the buffer when it fires, so closing the view that typed (`C-x 0`, `C-x 1`, Ctrl+W on a non-last view) within 2,000 ms still autosaves the open, dirty file.
  - `dirty_tabs` becomes per buffer (`buffer_paths` filtered); quit counts and saves each dirty file once (`quit_allowed`, `saving.rs:624`, still asks one question: "N files have unsaved changes" with Save all, Quit without saving, Cancel). The focus check and the blur autosave loop over `buffer_paths`, not `tab_paths` (`workspace.rs:384, 389`), so a duplicate view never runs a second, stale check (a spurious conflict bar, a doubled reload echo).
  - `close_checked`: when `views_of(path).len() > 1`, the view closes at once (its fold state remembered), with no save and no question; the last view behaves as plan 4. Its async tail closes the tab that was asked about, held weakly (`cur`), not `w.find_tab(&path)` (`saving.rs:578`), which now resolves to `view_for`'s panel.
  - The per-view subscription (Shared interfaces): `sync_active` keeps its single active-editor subscription for command events, and each editor view also gets a subscription for its lifetime that forwards `HeadingHover`, `HeadingDrop`, `PointMoved` and `Edited` to the workspace. Tasks 8, 9 and 10 consume it; without it a drop or caret move in an inactive pane is heard by no one.
  - Tab titles: `TabContent::title` reads the buffer; `TabPanel` observes its buffer (`BufferEvent`) so both tabs' dirty dots update.
  - Every loop over `live(cx)` that applies a buffer-level setting (`set_defaults` at `workspace.rs` ~833) may stay per view (harmless, Shared interfaces).

- [ ] **Step 1: Write the failing tests** (`tests/it/panes_buffer.rs`; tempdir root):
  - `split_shows_same_buffer_without_reading_disk`: open `a.org`, `split_pane(Right)`: `pane_count == 2`, `views_of(a).len() == 2`, both views' buffers are the same entity, `file_state(a)` is the one from the open, focus is still on the first pane; typing in the first shows in the second.
  - `save_from_either_view_writes_once`: type in pane 1, `app::save` from pane 2: `saving::writes()` rose by 1, the file bytes are the buffer's, both tab labels lose ` •`.
  - `close_one_view_of_dirty_file_asks_nothing`: dirty `a.org` in two views, close one with `app::close_tab`: `cx.has_pending_prompt()` is false, the buffer is still dirty, `file_state(a)` unchanged; closing the last view then asks as plan 4 does.
  - `quit_counts_each_dirty_file_once`: `a.org` in two views and `b.org` in one, both dirty, autosave off: quit shows exactly one prompt whose text says `2 files have unsaved changes.` (not 3); after "Save all", `saving::writes()` rose by 2.
  - `autosave_once_and_paused_by_composition_in_either_view`: type in pane 2, advance 2,000 ms: one write; set a composition in pane 1, type in pane 2, advance: no write until the composition ends. One more line: type in pane 2, close pane 2's view, advance 2,000 ms, and expect one write.
- [ ] **Step 2:** Run `cargo test -p en-app --test panes_buffer`. Expected: FAIL (no `split_pane`).
- [ ] **Step 3:** Implement. `find_tab_editor` calls `view_for`; `find_tab` returns `view_for`'s panel.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): a file shown in two panes is one buffer, saved once`.

**Acceptance:**
- a split shows the same buffer with no disk read and no second file state;
- a save from either view writes once and cleans both tabs;
- closing a non-last view never asks, saves or discards, and never costs the file its autosave; quit counts and saves each dirty file once;
- every editor view's drag, drop, `PointMoved` and `Edited` events reach the workspace, active or not.

### Task 4b: en-app — conflicts, locks, reload, deletion, lossy and file moves per buffer (high-risk)

**Files:**
- Create: `crates/en-app/tests/it/panes_disk.rs`
- Modify: `crates/en-app/src/{saving,file_bar,file_move,workspace}.rs`

**Interfaces:**
- Consumes: Task 4a.
- Produces:
  - `check_file`/`checked` remember the buffer, not the editor: `checked` drops its answer when `buffer_of(path)` is no longer that buffer.
  - `reload_tab` becomes `reload_buffer(path, l, doc)`: one `reload_document` on `view_for(path)`; every view carries its own folds (Task 3b).
  - `take_theirs`, `keep_mine`, `show_both`, the deleted bar's keep-mine and close: act on the buffer from whichever view is focused; "Close tab" on the deleted bar closes every view of that file.
  - The conflict bar, lock banner, deleted bar and "Not UTF-8" bar show on every view of that file (they are keyed by path today; check the bar's lookup uses the focused panel's path, not "the" tab).
  - `file_move`: `set_path` on the buffer once; every view's tab follows.

- [ ] **Step 1: Write the failing tests** (`tests/it/panes_disk.rs`):
  - `conflict_pauses_both_views`: `a.org` in two views, dirty; the file changes on disk and the check runs: `file_state(a).pause` is a conflict; `app::save` from either view returns `Paused` and writes nothing; `app::keep_mine` from pane 2 writes once with `Expect::File` of the bar's version.
  - `clean_reload_updates_both_views_keeps_each_fold`: clean `a.org` in two views with different folds; an external change reloads: both views show the new text, each keeps its own folded heading, one echo `Reloaded a.org from disk`.
  - `lock_blocks_saves_from_both_views`: a dangling `.#a.org`: autosave and `app::save` from either view write nothing; `app::save_anyway` from pane 2 writes once.
  - `lossy_file_read_only_in_both_views`: a non-UTF-8 file in two views: typing in either is refused with `Buffer is read-only`, and `save_file` returns `Refused`.
  - `moved_file_both_views_follow`: move `a.org` into `sub/` with two views open: both tabs' paths are `sub/a.org`, a save writes `sub/a.org`, no deleted bar.
- [ ] **Step 2:** Run `cargo test -p en-app --test panes_disk`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): pauses, locks, reloads and file moves act once per buffer`.

**Acceptance:**
- one conflict, lock or deletion pause per file, honoured by every view;
- a reload reaches every view and keeps each one's folds;
- a moved file's views all follow the new path.

### Task 4c: en-app — capture, refile, agenda and links into a buffer shown twice (high-risk)

**Files:**
- Create: `crates/en-app/tests/it/panes_edits.rs`
- Modify: `crates/en-app/src/{capture_file,outline_move,agenda_actions,refile_ui,links,file_style,todo_ui,date_prompt}.rs`

**Interfaces:**
- Consumes: Tasks 4a, 4b; plan 5's move engine; plan 7's capture.
- Produces:
  - `capture_buffer_pre` compares `buffer_of(full)` with the buffer remembered at preflight (not the editor).
  - The move engine's `BufSide` keeps the buffer; `buffer_pre`/`buffer_live` read the version from it.
  - After the buffer check passes, the apply goes through `view_for(path)` at apply time, not the editor remembered at preflight; `BufSide` and the capture flow hold the buffer and a weak view, never a strong `Entity<OrgEditor>` (that would keep a closed view alive and registered as a follower).
  - Arrivals and captured entries are folded with `fold_arrived` (every view), not `fold_heads`.
  - `outside_narrowing(path, splices)` checks every view of the buffer: refused when any view's narrowing excludes a splice (Global Constraints).
  - Agenda TODO changes, date and priority prompts, style picks and link follows into an open file go through `view_for(path)`.

- [ ] **Step 1: Write the failing tests** (`tests/it/panes_edits.rs`):
  - `capture_into_file_shown_twice`: `inbox.org` in two views; start a capture into it, move focus to the other view of `inbox.org` before the apply, finish: the entry is in the buffer once, folded in both views, saved once, echo `Captured to inbox.org`.
  - `refile_into_open_target_with_two_views`: `b.org` in two views, `a.org` open: refile `* X` into `b.org`'s `* T`: `write_log() == [(b.org, Buffer), (a.org, Buffer)]`, `X` folded in both `b.org` views; `ctrl-/` in the second `b.org` view removes `X` and its kill ring's newest entry is `X`'s text.
  - `capture_refused_when_any_view_narrowed_outside`: `inbox.org` in two views, the second narrowed to another heading: capture is refused with `inbox.org is narrowed; widen it first; nothing was captured` and nothing changed.
  - `agenda_todo_into_open_file_with_two_views`: `t` on an agenda row of `tasks.org` shown twice: both views show `DONE`, one undo step in the buffer, one save.
- [ ] **Step 2:** Run `cargo test -p en-app --test panes_edits`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): captures, refiles and agenda edits reach a buffer shown in two panes`.

**Acceptance:**
- no preflight compares editors;
- an arriving subtree is folded in every view;
- the narrowing rule holds for every view.

---

## Part C — Emacs window commands

### Task 5: en-ext and en-app — the keys; `C-x 2`, `C-x 3`, `C-x 0`, `C-x 1`, `C-x o`

**Files:**
- Create: `crates/en-app/tests/it/panes_cmds.rs`
- Modify: `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/it/keys.rs`, `crates/en-app/src/{panes,commands,workspace,menu_bar}.rs`

**Interfaces:**
- Consumes: Task 4a's `split_pane`.
- Produces:
  - Every row and command of the key table (all presets), View menu places with Title Case labels (#255) from `key_label`.
  - `delete_pane`: the focused group's tabs move to its neighbour (`InsertTarget::Tabs`), duplicates of a buffer the neighbour already shows close (remembered first); focus to the neighbour's active tab; the sole pane echoes Emacs's text. If gpui-base keeps an empty group after its last panel moves out, `delete_pane` removes it, so `pane_count` falls.
  - `only_pane`: every other group's tabs move into the focused group with the same rule.
  - `other_pane`: focuses the active tab of the next group in `pane_order` (wrapping).
  - `split_pane` from a non-file tab: Builder's calls.

- [ ] **Step 1: Write the failing tests:**
  - `pane_keys_per_preset` (`en-ext/tests/it/keys.rs`): the table's rows exist for each preset exactly; no Windows row begins with `ctrl-x` or `ctrl-c`; no Windows row in any context is `ctrl-k` alone and no macOS row is `cmd-k` alone; the existing `no_conflicts_in_any_preset`, `no_shadowing_in_any_preset`, `no_prefix_clash_in_any_preset` stay green.
  - `split_below_and_right` (`panes_cmds.rs`): `ctrl-x 2` on `a.org` gives two groups stacked (the split's axis is vertical), focus in the top one; `ctrl-x 3` there gives three groups.
  - `delete_window_moves_tabs_to_neighbour`: pane 2 holds a second view of `a.org` and the only tab of `b.org`; `ctrl-x 0` in pane 2: one pane left with `a.org` once and `b.org`, nothing closed that was dirty, no prompt; `ctrl-x 0` again echoes `Attempt to delete minibuffer or sole ordinary window`.
  - `delete_other_windows_merges`: three panes, `ctrl-x 1` in the middle: one pane, every file still open once.
  - `other_window_cycles_layout_order`: three panes (one holding only the agenda tab), `ctrl-x o` three times returns to the first and passes through the agenda's pane.
- [ ] **Step 2:** Run `cargo test -p en-ext --test keys` and `cargo test -p en-app --test panes_cmds`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat: Emacs window keys C-x 2/3/0/1/o in all three presets`.

**Acceptance:**
- the five commands act as Emacs's on our panes, in every preset;
- closing panes never closes a file.

### Task 6: en-app — `C-x 4 f`, `C-x 4 b`, opening in the focused pane, the other-pane callers, resize

**Files:**
- Create: `crates/en-app/tests/it/panes_other.rs`
- Modify: `crates/en-app/src/{panes,workspace,dock,mb_commands,agenda_actions,embark,links}.rs`; `crates/en-app/tests/it/tabs.rs` (`split_moves_a_tab_to_its_own_group` becomes its `split_pane` equivalent and keeps its "Ctrl+Tab stays inside the focused group" assertion); `crates/en-app/tests/it/agenda_actions.rs` (`jump_other_keeps_agenda` stays green)

**Interfaces:**
- Consumes: Task 5.
- Produces:
  - `show_in_other_pane(path, at: Option<JumpTo>)`: Builder's calls; a file not open is read and opened in the other pane; `at` lands the caret on the heading through the existing `jump`/`take_jump` path. A new view of an already-open buffer starts from `view_for(path)`'s `view_state()`, as a split does, not from fold memory.
  - The bounds recorder (moved here from Task 7; resize needs it): a `canvas` in `Groups::frame` writes a `Cell<Bounds<Pixels>>` per group keyed by `TabGroupContext::node()`. A split's extent is computed from its children's recorded bounds. gpui-base's split sizes are `Option<Pixels>` (`None` for a fresh split) and `set_split_sizes` takes absolute pixels, so `RESIZE_STEP` and `MIN_PANE_PX` both work from this extent. Task 7 reuses the recorder.
  - `pane::find_file_other` / `pane::switch_buffer_other`: plan 3's `C-x C-f` / `C-x b` prompts (same sources, history `file` / `buffer`), accepting into `show_in_other_pane`. `C-x b`'s candidates come from `buffer_paths` (each file once).
  - `open_file` follows "opens in the focused pane" (Builder's calls). `agenda_jump_other` and Embark's `OpenSplit` (which carries `Payload::Heading`) call `show_in_other_pane` and pass the heading as `at`, so the caret lands on it; `Workspace::split` and `split_when_open` are removed. A follower or new view never calls `place()` for this; the jump uses the view's normal jump path.
  - `resize_pane`: `set_split_sizes` on the focused group's nearest split of the right axis, by `RESIZE_STEP`, clamped at `MIN_PANE_PX`; `Balance` sets every split's children equal.

- [ ] **Step 1: Write the failing tests** (`tests/it/panes_other.rs`):
  - `find_file_other_window`: one pane on `a.org`; `ctrl-x 4 f` then `b.org` Enter: two panes, `b.org` in the right one and focused, `a.org` untouched on the left; again with `c.org` uses the same right pane.
  - `switch_buffer_other_window`: `a.org` in two views; `ctrl-x 4 b` lists `a.org` once.
  - `open_file_shows_in_focused_pane`: `b.org` shown in pane 2, focus in pane 1; a sidebar click on `b.org` adds a view of `b.org` to pane 1 (no new `FileState`, `pending` never held `b.org`).
  - `agenda_tab_uses_other_pane`: agenda `Tab` on a row opens its file in the other pane with the caret on the heading and leaves the agenda's pane as it was.
  - `resize_and_balance`: two side-by-side panes, one frame drawn at a known window size before the first key (so the recorded bounds exist); `ctrl-x }` twice widens the focused one by two steps; `ctrl-x +` makes them equal; `ctrl-x ^` with no vertical split echoes `No pane to resize against`.
- [ ] **Step 2:** Run `cargo test -p en-app --test panes_other`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): C-x 4 family, open in the focused pane, pane resize`.

**Acceptance:**
- the `C-x 4` commands show their target in the other pane and focus it;
- every "open in a split" caller uses the other pane;
- resize and balance move the dividers by step and never below the minimum.

---

## Part D — the extras

### Task 7: en-app — inactive panes dim; split, close and resize animate (paint only)

**Files:**
- Create: `crates/en-app/src/pane_motion.rs`, `crates/en-app/tests/it/pane_motion.rs`
- Modify: `crates/en-editor/src/{motion,editor}.rs`, `crates/en-app/src/{dock,panes,workspace,settings,settings_page}.rs`, `crates/en-app/src/motion/{mod,driver}.rs` (subscriber arms only)

**Interfaces:**
- Consumes: plan 8's `motion::{tokens::{FAST, MID, EASE_OUT}, fx, Motion}`; Tasks 5, 6 (the group bounds recorder).
- Produces:
  - The four `MotionEvent` variants (Shared interfaces), emitted by the workspace after the layout change is applied.
  - `pane_motion`: a cover quad per split/close/resize event, positioned from the per-group bounds Task 6's recorder already writes, keyed by the pane, replaced (not stacked) by a new event on the same pane; the dim scrim per inactive pane with an `fx` crossfade (`FAST`) on `PaneFocused`.
  - `OrgEditor::set_pane_active`; the workspace sets it on focus change for every editor view.
  - Setting `dim_inactive_panes` (`settings.json`, the Settings page).

- [ ] **Step 1: Write the failing tests** (`tests/it/pane_motion.rs`):
  - `inactive_panes_dim`: three panes; the two unfocused report `dimmed` (a test accessor on the workspace listing dimmed nodes) and their editors' `pane_active` is false; with `dim_inactive_panes = false`, none are dimmed.
  - `split_lays_out_once`: `ctrl-x 3`: before any frame or clock advance, the dock has two groups and focus is final; the new view's `remeasures() == 1` after the clock passes `MID`; one `PaneSplit` event.
  - `pane_motion_off_creates_no_effects`: with `motion = off`, split, resize, close and `ctrl-x o` start no effect and `Motion::running == 0`.
  - `repeated_resize_one_effect`: `ctrl-x }` five times within `FAST` leaves one running cover effect for that pane.
- [ ] **Step 2:** Run `cargo test -p en-app --test pane_motion`. Expected: FAIL.
- [ ] **Step 3:** Implement. The scrim is a plain absolute div with no mouse listener; no logic reads a tween value.
- [ ] **Step 4:** Run `tools/gate.sh` (including plan 8's stray-motion-constant grep). Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): inactive panes dim; splits and resizes animate`.

**Acceptance:**
- unfocused panes dim and show an inactive caret; the setting turns it off;
- split, close and resize show a cover motion with the layout final at the key and one wrap per view;
- `motion = off` shows nothing moving.

### Task 8: en-app — drag a heading from one pane to another to refile (high-risk: writes through plan 5's engine)

**Files:**
- Create: `crates/en-app/src/pane_drag.rs`, `crates/en-app/tests/it/pane_drag.rs`
- Modify: `crates/en-editor/src/{editor,row}.rs` (the bullet's drag payload and the rows' drop zones as `EditorEvent`s), `crates/en-app/src/{workspace,outline_move}.rs`

**Interfaces:**
- Consumes: plan 5's `move_heading`, `buffer_heading_ref`, `HeadingRef`, `DestRef`, `MoveOutcome`, and the sidebar drag's marks (`sidebar_drag::Mark` look); Task 4c; Task 4a's per-view subscription (the drag and drop events of any pane's editor).
- Produces:
  - In en-editor: the gutter bullet starts a GPUI drag carrying `HeadingDrag { buffer: EntityId, heading: usize, version: u64 }`; a click without motion still narrows (#116). Heading rows accept the drop and emit `EditorEvent::HeadingHover { row, frac }` / `HeadingDrop { row }`; the editor draws the mark the workspace gives it (`set_drop_mark(Option<Mark>)`).
  - `pane_drag::resolve` (pure) and the workspace handlers (Shared interfaces). The source reference is taken at drag start with `buffer_heading_ref`; the target's with `buffer_heading_ref` at drop time; `pane_drop` calls `move_heading` and echoes plan 5's texts. Escape cancels (`pane_drag_cancel`).

- [ ] **Step 1: Write the failing tests** (`tests/it/pane_drag.rs`; tempdir):
  - `drag_between_two_files_refiles`: `a.org` in pane 1, `b.org` in pane 2; drag `* X` from pane 1, hover `* T`'s row at `frac 0.5`, drop: `b.org` gains `** X` folded, `a.org` lacks it, `write_log() == [(b.org, Buffer), (a.org, Buffer)]`, echo `Moved X to b.org`. One more line: the drop event is emitted by pane 2's editor while pane 1 is focused, and it reaches `pane_drop` through Task 4a's per-view subscription.
  - `drag_within_same_buffer_two_views_moves_once`: `a.org` in both panes; drag `* C` from pane 1 to Before `* A` in pane 2: the text has `C` first, once; one undo step; each view keeps its folds.
  - `drop_on_own_subtree_is_no_target`: hovering `* X`'s own child row gives no mark and the drop changes nothing.
  - `stale_drag_refused`: start the drag, type in `a.org`, drop: `Refused("The outline changed; nothing was moved")`, both files unchanged.
  - `bullet_click_still_narrows`: a click on the bullet with no motion narrows to the heading, as #116.
- [ ] **Step 2:** Run `cargo test -p en-app --test pane_drag`. Expected: FAIL.
- [ ] **Step 3:** Implement. The handlers are the only drop path; tests never simulate pixel drags.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): drag a heading between panes to refile it`.

**Acceptance:**
- a heading dragged to another pane moves with plan 5's protocol and messages;
- a stale or self drop changes nothing;
- the bullet still narrows on click.

### Task 9: en-app — the outline pane that follows the caret

**Files:**
- Create: `crates/en-app/src/outline_pane.rs`, `crates/en-app/tests/it/outline_pane.rs`
- Modify: `crates/en-app/src/{dock,panes,workspace}.rs`

**Interfaces:**
- Consumes: Task 5 (`split_pane` with a size), `EditorEvent::{PointMoved, OutlineChanged, ViewChanged}` through Task 4a's per-view subscription (focusing the outline pane makes `self.editor` `None`, so the active-editor subscription alone would stop hearing `PointMoved`), `jump_to_heading`, and the followed buffer's `BufferEvent::Edited { heads_changed }` / `Buffer::last_change()` (Tasks 1, 3a).
- Produces:
  - `OutlinePane` in `TabContent::Outline`: a virtualised list of heading indices of the followed view's buffer (the narrowed subtree's headings when that view is narrowed), each row's title read from the live document when drawn; chevrons collapse headings in the pane only; the current heading marked and scrolled into view.
  - It follows the most recently focused editor view (never itself); on a focus change to another file it shows that file.
  - Rows rebuild only when the followed view changes or the observed buffer reports `BufferEvent::Edited { heads_changed: true }` (headings changed in count or level, from the `Change`'s `reparse.heads`/`new_heads`); nothing outside en-editor sees a `Change` otherwise, and the pane never diffs headings per key (O(headings)). Typing in a body or a title re-draws drawn rows only. A rebuild counter for the test.
  - `pane::outline` toggles it (`OUTLINE_PANE_PX` right of the focused pane); with no file view it echoes `No file to outline`.

- [ ] **Step 1: Write the failing tests** (`tests/it/outline_pane.rs`):
  - `outline_pane_follows_caret`: `M-x outline-pane` on a three-heading file: the pane lists the three; moving the caret into the second heading marks row 2.
  - `outline_pane_switches_with_focus`: two file panes; focusing the other pane makes the outline list the other file's headings.
  - `outline_click_jumps`: clicking row 3 puts the followed view's point at heading 3's start, unfolds it if folded, and focuses that view.
  - `outline_typing_body_no_rebuild`: 50 characters typed in a body leave the rebuild counter unchanged; adding a heading line increments it once.
  - `outline_pane_toggles`: the command again closes it; the file panes are untouched.
- [ ] **Step 2:** Run `cargo test -p en-app --test outline_pane`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): an outline pane that follows the caret`.

**Acceptance:**
- the outline pane lists the focused file's headings, marks the current one and jumps on click;
- typing does not rebuild it.

### Task 10: en-app — the live agenda pane

**Files:**
- Create: `crates/en-app/tests/it/agenda_pane.rs`
- Modify: `crates/en-app/src/{agenda_view,panes,saving,workspace}.rs`

**Interfaces:**
- Consumes: plan 7's `open_agenda`, `agenda_refresh`, `refresh_from_buffer`; Task 5; Task 4a's per-view subscription (an `Edited` from any view, active or not).
- Produces:
  - `pane::agenda`: moves the agenda tab into its own pane to the right at 40% (or opens the week agenda there); a second press focuses it.
  - Live refresh: while `agenda_visible(cx)` (an agenda tab is the active tab of some group), an `Edited` from any view restarts a per-path timer of `LIVE_AGENDA_MS`; when it fires, `refresh_from_buffer(path)`, whose landing already calls `agenda_refresh`. The timer goes through the same helper `restart_idle_for` uses. `LIVE_AGENDA_MS` is defined in `saving.rs` beside `AUTOSAVE_MS` and is treated like it under plan 8's stray-motion grep (which fails on `from_millis(` under `en-app/src` outside `motion/tokens.rs`): reuse whatever exemption plan 8 gives the autosave timer. Nothing is saved by it.

- [ ] **Step 1: Write the failing tests** (`tests/it/agenda_pane.rs`):
  - `agenda_pane_opens_beside`: one file pane; `M-x agenda-pane`: two panes, the agenda in the right one, the file pane unchanged.
  - `agenda_updates_while_typing`: with the agenda pane visible and autosave off, type `SCHEDULED: <today>` under a heading; after `LIVE_AGENDA_MS` and parking, the agenda shows that heading; the file on disk is unchanged and `writes()` did not rise.
  - `no_live_refresh_without_visible_agenda`: agenda tab open but not active in its group: typing starts no extra refresh (a refresh counter) before the 2,000 ms idle path.
- [ ] **Step 2:** Run `cargo test -p en-app --test agenda_pane`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): a live agenda pane`.

**Acceptance:**
- the agenda can sit in its own pane and follows typing within half a second, without saving;
- with no visible agenda, typing costs nothing extra.

### Task 11: full gate, docs, Windows check and the branch review

**Files:**
- Modify:
  - `docs/perf.md`: a "Panes" line: the two-view typing median (`two_views_typing_budget`) and a `ctrl-x 3` on `journal.org`, on Windows;
  - `CLAUDE.md`: a "Plan 10 (panes) rules" paragraph: a file open in several panes is one `Buffer`; `OrgEditor::apply` is the one door and updates every view in the same call; one `FileState` per path; undo per buffer, grouping per view; folds, narrowing, caret per view; preflights compare buffers; the plan 10 keys (`C-x 2/3/0/1/o`, `C-x 4 f/b`, `C-x ^ } { +`; Windows `Ctrl+K` prefix and `Ctrl+\`, macOS `Cmd+K` and `Cmd+\`).

- [ ] **Step 1:** Run `tools/gate.sh --full`. Expected: `gate: passed`.
- [ ] **Step 2:** Make the scratch roots `~/emacsnext-scratch/check/` and `C:\Users\<user>\emacsnext-scratch\check\` (never `~/org` or the Windows org folder): copies of `tasks.org` and a daily file, one CRLF file with a BOM, `en-cli gen-fixtures`'s `journal.org`, and an `inbox.org` capture target.
- [ ] **Step 3:** Run `tools/run-windows.sh --build`, take the two timings for `docs/perf.md`. Commit `docs: pane timings on Windows`.
- [ ] **Step 4:** Ask for the Opus branch review (Review Focus above; the bar: blocking = breaks behaviour, tests, or the one-door/hash-check/never-lost boundary; everything else is a ledgered minor). One fix round, then the same reviewer checks the fix.
- [ ] **Step 5:** Ask for the visual check with `tools/board.sh wait <#this issue> "Visual check on Windows: run tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check' and try …"`, with this checklist:
  - **Emacs keys:** `C-x 3`, `C-x 2`, `C-x o` around, `C-x 0`, `C-x 1`; `C-x 4 f`, `C-x 4 b`; `C-x }`, `C-x {`, `C-x ^`, `C-x +`; which-key after `C-x 4`.
  - **Windows preset:** `Ctrl+\`, `Ctrl+K 2/3/0/1/O`, `Ctrl+K 4 F`; the View menu shows the keys.
  - **One file, two panes:** type in one, watch the other; fold differently in each; narrow one; undo from the other; save from either (one dot clears on both tabs); edit the file in Emacs (conflict bar on both, keep mine from either); `journal.org` in two panes: typing still feels instant.
  - **Closing:** `C-x 0` on a pane with a dirty file (moves, no question); close the second view (no question); close the last (asks or saves).
  - **Extras:** splits and resizes animate, inactive panes dim; drag a heading from one pane onto a heading in another (refiles), onto itself (nothing); `M-x outline-pane` follows the caret and jumps; `M-x agenda-pane` updates while typing a SCHEDULED stamp; `motion` set to `off` stops the motion.

  The user's notes become follow-up issues. The plan is done when the user resumes the issue.

## Questions for the user

Answered (user, 2026-11-22): all defaults, as written below.

Each has a default; the plan is written to it.

1. **Opening a file already shown in another pane** (sidebar click, `C-x C-f`, `C-x b`): show it in the focused pane as a second view (Emacs), or jump to the pane that shows it (today's behaviour)? *Recommended:* the focused pane (Emacs).
2. **`C-x 0` / `C-x 1` and the closed pane's tabs:** move them into the neighbouring pane (nothing closes), or close the pane's tabs (asking for dirty ones)? *Recommended:* move them (Emacs's delete-window never kills a buffer).
3. **`C-x k` on a file shown in two panes:** close only this tab (one view), or close the file everywhere (Emacs's kill-buffer)? *Recommended:* this tab only; the last view asks as today.
4. **Splitting a non-file tab** (Settings, Agenda): open the new pane on the most recent file, or refuse? *Recommended:* the most recent file; `No file to show in a new pane` when none is open.
5. **Remember the pane layout across restarts?** *Recommended:* not in this plan; a later plan can save the layout with the open tabs.
6. **Capture or refile into a file where one pane is narrowed elsewhere:** refuse (today's rule, applied to every pane) or allow when another pane shows the whole file? *Recommended:* refuse, the text says to widen; it never inserts text hidden in a pane the user is looking at.

## Notes for later plans

- A global kill ring shared by every view and file (Emacs's).
- Saving and restoring the pane layout and open tabs.
- Indirect buffers (`C-x 4 c`, clone-indirect-buffer) as their own narrowing per buffer.
- The agenda pane marking the line of the caret's heading, and a "follow mode" in the agenda (`F`).
- Plan 9's views (cards, kanban) can live in panes: they get a `TabContent` and the pane commands for free.

## Ledgered minors (architect-1)

Minors 1-10 and 13 are folded into the tasks above as one-line wording fixes. The rest are not redesigned here:

- **11 (Task 8):** a same-buffer drop goes through `move_heading`'s same-file path, which calls `apply_moved` on `find_tab_editor` and checks only that view's `inside_narrowing`. Whether a drop into a pane narrowed elsewhere is refused (the any-view rule of Question 6) or follows the origin's rule is left to the implementer's report; default: the any-view rule.
- **12 (Task 4a):** the dock's own tab drag-and-drop can move a second view of `a.org` into a group that already shows `a.org`. Harmless; it is allowed and not merged.
