# emacsnext Plan 9 — Rich views: property cards, kanban, saved query views — Implementation Plan

Loop label / slug: `plan9-views`. High-risk (a view edits user files: a card dragged between columns, an in-place property edit, a card in another file): one Opus review of the branch before it lands (Task 15).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** What Obsidian's Bases and Kanban plugins do, but in Org and better looking (user, 2026-11-21: "similar to what Obsidian does but all in Org and better visually"):
1. A properties drawer shows as a card, folded, editable in place (change a value, add a field).
2. A saved query view: a query over the index (tags, TODO, properties, dates), shown as a table, cards or a board, grouped and sorted, over one file or the whole folder. The query is saved in the Org file itself.
3. A kanban board: columns by TODO state (default), by a property or by a tag. Cards are headings with tag, date and property chips. Dragging a card to another column is a TODO change with Org's logging (or a property or tag change).
4. A card jumps to its heading. Hooks for plan 8's motion layer.

All data stays plain Org: no sidecar database, no cache that cannot be rebuilt. A view is text the user can edit in Emacs.

**Architecture:**
- **org-index** stores more per heading: all its properties, planning dates and priority (for queries); per file: its TODO keyword set and its view blocks. `Index.files` holds `Arc<FileEntry>` so a snapshot for off-thread evaluation costs O(files). The cache format version is bumped; an old cache is rebuilt, never read wrongly.
- **org-core** gets pure property and tag ops (`set_property`, `remove_property`, `set_tags`; plans 4-6 have no tag op), checked against Emacs goldens, and the one view-block scanner `view_blocks(doc)`.
- **org-query** (new crate, no GPUI, no file writes): parses a `#+begin_view` block into a `ViewSpec`, evaluates it over an index `Snapshot`, and builds the table, card and board models. A board drop becomes an `Edit` intent (a value), never a write.
- **org-view / en-editor** show a properties drawer as a card row (`RowKind::PropertyCard`; chips in `en-editor/src/chips.rs`); the workspace edits it in place through an overlay field, as one undo step.
- **en-app** renders views in a tab and runs every edit from a view through plan 5's move engine's references and checks (`HeadingRef`, `Basis`, preflight, `save_file`, `org_store::save`): one new thin module, `view_edit.rs`, and no new write path.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0`, plan 1-5 crates. `org-query` depends on `org-core`, `org-index` only (`serde` if the cache needs it). `org-index` turns on serde's `rc` feature (an existing dependency). No other new dependency.

**Spec:** `docs/superpowers/specs/2026-11-17-emacsnext-design.md`; the requests in `docs/superpowers/specs/2026-11-21-emacsnext-user-requests.md`, sections 2 (motion), 3 (this plan) and 4 (design language: cards, chips, keycaps; mockups in `.superpowers/mockups/reading/`, local).

**Base:** stacked on `loop/plan5-outline` (it needs plan 5's `Basis`/`HeadingRef`, preflight and `save_file` paths) and through it `loop/plan4-editing` (`set_todo`, logging, note prompt, conflict handling). Plans 4 and 5 are merged to main before Task 1, or this branch is stacked. Where plan 4/5 named a function differently from this plan, follow their code and say so in the task report. Plan 6 (lists, dates) and plan 7 (agenda, capture) are not required; plan 8 (motion) is not required: this plan only emits hooks.

## Open questions for the user

Each has a default; the plan is written to the default.

1. **How a view is stored.** Options: (a) a special block `#+begin_view NAME` ... `#+end_view` holding `key: value` lines; (b) a heading with view properties (`:VIEW_QUERY:` ...).
   - *Default:* (a). It is valid Org: Emacs 30.2's `org-element` sees a `special-block` of `:type "view"` with `:parameters` the name; `TAB` folds it, `C-c C-c` does nothing, nothing evaluates it. It lives wherever the user puts it, in any file, and several views per file are fine. A block is only a view when closed before the next headline (CLAUDE.md's block rule); `#+begin_view`/`#+end_view` match case-insensitively (`#+BEGIN_VIEW` is the same view).
   - Export (checked, architect round 1): HTML gives `<div class="view">` with the key lines as one paragraph of text, Markdown the same text, and LaTeX `\begin{view}` (an undefined environment: a PDF export of that file fails unless the user defines `view`). `M-q`/auto-fill inside the block merges the key lines into one paragraph; the parser accepts that form (Task 3).
   - Format (all keys optional except `show`; comments are whole lines starting with `# `, which are Org comments: never filled, never exported):
     ```
     #+begin_view Open work
     # from: file | folder | path:projects/ ; show: table | cards | board
     # by: todo | tag:a,b,c | prop:STATUS ; group: file | tag | todo | prop:NAME | none
     from: folder
     where: todo=TODO,WAITING tag=work prop.STATUS!=done scheduled<=+7d
     show: board
     by: todo
     sort: deadline, priority desc
     group: file
     fields: todo title tags deadline prop.SOURCE
     #+end_view
     ```
   - **Fill-tolerant.** Line rules, in order: a whole line starting with `# ` is a comment (kept); a line starting with a known key (`from:`, `where:`, `show:`, `by:`, `sort:`, `group:`, `fields:`) starts a clause; a line starting with any other `name:` is an unknown line, kept byte for byte; any other non-blank line continues the previous clause (the newline read as a space). Inside a clause a known key after whitespace starts a new clause. So the block `M-q` makes (Task 3's test input, recorded from Emacs 30.2) parses to the same `ViewSpec`. A trailing ` # …` on a key line is part of the value, not a comment.
   - Unknown keys and lines are kept byte for byte when the view is edited from the app, and an unparsable view shows the error in its place, never rewritten. `view-save` on a block whose clauses share a line (after `M-q`) writes those clauses one per line; it is the user's explicit edit.
2. **Order inside a board column.** *Default:* the view's `sort:` decides it; dragging within a column does not reorder anything and writes nothing. The user may want manual order later (a `:ORDER:` property, or heading order). That is a follow-up: it would write heading order and needs plan 5's move ops.
3. **A board over the whole folder, with files that use different `#+TODO` words.** *Default:* columns are the union of all keywords in file order of first appearance, each coloured by done/not-done; a card dropped on a keyword its file does not define is refused (`<file> does not use <KEYWORD>`).
4. **Where in the editor a view shows.** *Default:* the `#+begin_view` block shows as a one-line header (name, `show` kind, count) with an Open button; the view opens in its own tab (not inline in the text). An inline preview is a follow-up.
5. **Dragging a card onto a column whose keyword needs a log note (`@`).** *Default:* the note prompt of plan 4 opens; Esc cancels and the card returns. Nothing is written until the note is confirmed. This is the one named difference from `C-c C-t`, where Esc (plan 4's `req.restore`) still changes the state without the note entry, as Org does; the board writes less, never more. (User question, architect round 1.)
6. **Tag boards and `#+FILETAGS`.** *Default:* a card whose column comes only from `#+FILETAGS` (or inheritance) cannot be dragged out of it: `<tag> comes from #+FILETAGS; nothing was changed`.

## Builder's calls (decided here; the user can override)

- **The design language is the reading view's.** Cards, chips (tag, date, TODO keycap, property key/value) and keycaps are one component set in `crates/en-editor/src/chips.rs` (en-editor's rows draw the property card, and en-editor cannot depend on en-app; en-app's views reuse `en_editor::chips`), using plan 8 tokens when they exist and constants named as tokens until then. The reading view (#148) is waiting on the user's pick; the chips take their look from the Shine theme and are restyled there later without changing structure.
- **Properties cards (editor).**
  - A `:PROPERTIES:` drawer is one card row, `RowKind::PropertyCard` in place of org-view's `RowKind::FoldedDrawer` for that drawer, folded as before (Task 7a does not change fold state). Keys are muted chips, values are text. `ID`, `CREATED`, `MODIFIED` are shown muted; `ID` is read-only by default (`property_card_readonly` setting, default `ID`).
  - Editing: click a value (or `Enter` on a focused chip) opens a one-line field over the value. The field is a workspace overlay, a sibling of the editor element, never inside the `OrgEditor` key-context element (plan 4's find-bar lesson: editor keys must not edit the buffer while the user types a value). It is gpui-kit's `Input` in the new key context `PropertyField > Input`. `Enter` makes the workspace call the editor's `commit_property` (one `set_property` `apply`, one undo step), `Esc` cancels. `+` adds a field (key, then value). A chip's menu removes a field.
  - The caret entering the drawer in the text reveals the raw lines (plan 2's inline reveal); the card is the display for everything else. Setting `properties_as_cards` (default true) turns cards off.
  - Keys are `[A-Za-z0-9_-]+` with an optional trailing `+` (Org's append form); values are single-line; anything else is refused in the input with a message. A value is written as Org writes it with `org-entry-put`: `:KEY: value`, and the drawer is created after the planning line when absent. Where Emacs 30.2 disagrees, Emacs wins (goldens, Task 2b).
- **Query semantics** (Task 4), one small grammar, no scripting:
  - `from: file` is the file that holds the view block (not the active tab); `folder` is the index root; `path:X` is the root-relative subtree `X`.
  - `where:` terms separated by spaces are ANDed; a comma inside a term is OR (`todo=TODO,WAITING`). Fields: `todo`, `tag` (a heading's own tags plus `#+FILETAGS`; inherited tags when `EvalOptions.tag_inherit`, Task 6's `tag_inherit` setting, default false), `prop.NAME`, `scheduled`, `deadline`, `closed`, `priority`, `title`, `file`, `level`, `text` (title contains, case-insensitive).
  - Operators: `=`, `!=`, `<`, `<=`, `>`, `>=` (dates and priority), `~` (contains), `?` (has the field), `!?` (lacks it). A bare `todo` means has a keyword.
  - Dates: `today`, `+Nd`, `-Nw`, `YYYY-MM-DD`. Today comes in as a parameter (tests pin it).
  - `sort:` fields with `asc`/`desc`; missing values last; stable. `group:` makes sections.
  - The query never runs code, never reads the file system beyond the index, and a malformed term is an error shown on the view with the term and the column, not a silent empty result.
- **Boards.**
  - Columns by `todo` (default): the keywords of the scope (each file's `FileEntry.todo_keywords`, unioned), plus a `(no state)` column at the start only when some matching heading has none. By `tag:a,b,c`: those tags in that order plus `(other)`; a card's column is the first board tag, in `by:` order, that it has (own or filetag). By `prop:NAME`: the distinct values of the first `NAME` line in first-seen order plus `(none)`.
  - A card is one matching heading. It shows: TODO keycap, title, tag chips, scheduled/deadline chips, up to `card_fields` property chips (default 3, from `fields:`), and the file name when the scope is a folder.
  - A card dropped on another column makes exactly one `Edit` intent (a drop on its own column makes none):
    - `todo`: `set_todo(doc, idx, Some(KEYWORD), &TodoHow::To(Some(KEYWORD)), &ws.now(), note)`: plan 4's op and logging, plan 4's note prompt. `(no state)` is `To(None)`.
    - `prop`: `set_property(NAME, value)` (the `(none)` column removes it).
    - `tag`: the heading's **own** tags become: own tags minus every board tag, then the target tag appended; other tags keep their order (one op, one write). `(other)` removes every board tag. A card whose source column comes only from `#+FILETAGS` (or inheritance) is refused: `<tag> comes from #+FILETAGS; nothing was changed`.
  - Done-state columns can be collapsed; a column shows a count.
- **Every edit from a view is a heading edit through plan 5's references.** A card's `HeadingRef` is built with plan 5's `indexed_heading_ref(rel, offset)` only while the workspace's `index_gen` equals the generation the card's rows were evaluated from (when the result is accepted, or at drop time if `index_gen` has not moved); otherwise the drop is refused with `The outline changed; nothing was changed` and the view re-evaluates. An offset from one index generation is never paired with a basis from another. The edit module resolves, preflights and applies the reference exactly as plan 5's engine does for a move. A mismatch refuses with plan 5's text, refreshes the index, and the card returns to its column. An open file is changed in its buffer and saved through `save_file(path, Why::ViewEdit)`; a closed one is loaded once, changed, and saved with `Expect::File`, after re-checking `find_tab` just before the door write (a file opened since the preflight refuses). A view never calls `org_store::save` on an open file.
- **A view never modifies its own block.** The block's text changes only through the editor (the user types, or `view-save` replaces the block's bytes as an ordinary buffer edit, one undo step, saved by the normal autosave/`save_file`). Opening, sorting or dragging in a view never rewrites it. Toggling a view's `show` kind from the tab is a view-local state, remembered in app data (not in the file) unless the user presses Save View.
- **Freshness.** A view is derived from the index. Every index change (open, watcher refresh, an edit's `set_entry`) bumps the workspace's `index_gen`; an open view then re-evaluates from `Index::snapshot()` (O(files) `Arc` copies on the UI thread) on `background_spawn` when the scope holds more than `SYNC_MAX` headings (headings scanned, not result rows), and diffs by `CardId`; unchanged cards keep their identity (for plan 8's motion). Evaluation is generation-checked: an answer whose generation is not the latest is dropped.
- **Card identity is for display only.** `CardId(u64)` hashes `(rel, the heading's ID property if any, else its olpath and its occurrence index among equal olpaths in that file)`. It survives edits elsewhere in the file and the card's own drop (no flicker). Writes never use it; they use the `HeadingRef`.
- **Large folders.** Evaluation is O(headings) over the snapshot and runs off the UI thread; rendering is virtualised: table rows and board columns draw only the visible cards (columns use gpui's `list`, cards have variable heights). Scroll work is proportional to the viewport.
- **Motion hooks: plan 8's one contract.** Plan 9 adds variants to plan 8's one `MotionEvent` enum and emits them with `cx.emit(..)` from the entity that applied the change, after applying it, on the main thread: the view tab for card events, the `OrgEditor` for `PropertyEdited` (its commit applies the change). The enum lives where plans 6/8 put it: plan 6's architect round (in progress) puts it in `crates/en-editor/src/motion.rs` (pure, std only; en-app's `motion/events.rs` is `pub use en_editor::motion::MotionEvent;`), because `OrgEditor` cannot name an en-app type. So plan 9's variants use std field types only (`card: u64` is `CardId.0`, `column: String` is the column's key), never org-query or en-app types. A TODO drop also emits plan 8's existing `TodoChanged`. If neither plan 6 nor plan 8 has created the enum, Task 7b creates it at that place with plan 8's Shared-interfaces list verbatim plus plan 9's variants, with no subscriber; the later plan adopts the file. Nothing animates in this plan, nothing waits on a subscriber, and no event delays a write or a keystroke. No `ViewMotion` type and no sink trait.
- **Jump to the heading.** Click or `Enter` on a card/row opens its file at the heading (unfolded, shown), through plan 5's link-follow open path; Back returns. In a stale basis case it opens by the index's offset and the index refreshes.
- **Keys** (all in `en-ext`'s tables, three presets): `M-x view-open` (pick a view from the open file, then the folder), `view-new`, `view-edit` (jumps to the block), `view-save`, `view-refresh`, `view-set-kind` (table/cards/board). `C-c v` opens the view picker in the Emacs preset (verify free); "—" where a preset has no sensible key.
- **Not in plan 9:** inline previews, manual card order, formulas and rollups, backlink views, agenda views (plan 7), export, editing a card's body in the board, drag between boards, charts/gallery with images, `org-columns`, dynamic blocks.

## Global Constraints

Plans 1-5's constraints stay binding: CLAUDE.md "Rules" and plans 2-5 rules. Restated and added:

- **No new write path.** User files are written only by `org_store::save`/`save_pair` (`atomic.rs`) and `save_file`. The gate's fs-write grep is unchanged. `org-query` and `view_edit.rs` contain no write call. Nothing is ever written into a data store of views: a view's persistence is the Org text or app data (`AppData::write`).
- **A view edits the heading the user pointed at.** Every write uses a `HeadingRef` (with its `Basis`) built from the index at the card's evaluation generation (Builder's calls). A write whose basis no longer matches is refused (plan 5's messages); offsets are never re-found by title for a write.
- **One edit, one heading, one write.** A drop or an in-place edit changes only that heading's bytes (keyword, CLOSED/planning, LOGBOOK, property drawer, tag string). Untouched bytes stay exactly as they were; CRLF and BOM are kept. A board edit never touches a second file.
- **Emacs locks, pauses, conflicts.** A file with an Emacs lock, a conflict or lock pause, a lossy or read-only state, or a save in flight refuses the edit before any write. The card returns and the echo says why. "Save anyway" never applies.
- **Logging is plan 4's.** A TODO change from a board equals the TODO change `C-c C-t` makes to the same state (CLOSED, LOGBOOK, note prompt, repeaters), byte for byte, on the no-note path and the confirmed-note path: org-core's `set_todo` with `TodoHow::To(..)` and `ws.now()`, the note need from `log_plan`, plan 4's `Note: ` prompt (`todo-note` history), and plan 4's `REPEATER_MESSAGE` (or plan 6's repeater behaviour if it has landed). There is no second implementation of logging. The one named exception: Esc at the note prompt cancels the drop and writes nothing, where `C-c C-t`'s Esc changes the state without the entry (Open question 5).
- **Query is pure and total.** `org-query` never panics on any block text (fuzz test); a view with an error is shown with its error. Unknown keys round-trip.
- **Properties edits are Org's.** `set_property`/`remove_property` equal `org-entry-put`/`org-entry-delete` on Emacs 30.2 goldens. Duplicate keys, `+` keys, a missing drawer, a drawer after planning and logbook lines, and an empty drawer are covered.
- **Index and cache.** `HeadingEntry`/`FileEntry` additions are backwards-safe: `cache.rs`'s `VERSION` goes from 2 to 3, and an old cache is discarded and rebuilt. The cache holds no corpus content beyond what the index holds (property values and view block bodies are index data; the cache is in app data, never committed).
- **No GPUI in the core crates.** `org-core`, `org-index`, `org-view`, `en-ext`, `en-search` and `org-query` have no GPUI in their normal dependency tree; the gate checks it (Task 3).
- **Keys.** Every new command is in `en-ext` for all three presets ("—" allowed); `no_conflicts`, `no_shadowing`, `no_prefix_clash` pass; no Windows row begins with `ctrl-x` or `ctrl-c`; `alt-enter` stays zen. The new key contexts `PropertyField > Input` (Task 7b) and `ViewTab` (the view tab's own rows: `Shift+Left/Right` card moves, Enter to jump; Task 11a) join CLAUDE.md's exact context list (Task 14).
- **Per-keystroke work is unchanged.** Property cards add no per-keystroke cost (built for drawn rows only, cached per line). View evaluation never runs on the UI thread past `SYNC_MAX` headings scanned; the UI thread takes only the `Arc` snapshot. Views add no timers (if plan 8 has landed, its gate grep forbids `from_millis(` under `crates/en-app/src` outside `motion/tokens.rs`).
- **Tests never write outside a tempdir**, every writing line marked `// gate: allowed`; never `~/org` or the Windows org folder. Headless tests use `#[gpui_kit::test]`, assert on state, rows, bytes and echo text, never font metrics; drag tests call the drop entry points directly, never simulate pixels. Linux runs set `WAYLAND_DISPLAY=`.
- **Every task:** test first (Expected: FAIL), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. Task 15 runs `tools/gate.sh --full`.

## Review Focus

For the one Opus review of the branch (Task 15). Blocking = breaks behaviour, tests, or the safety boundary (a view edit that writes without the plan 5 checks, loses text, or changes bytes beyond its heading). Everything else is a ledgered minor.

1. **A drop writes only the card's heading, and only after the checks.** Stale basis, an offset from an older index generation, dirty open buffer, file changed in Emacs after indexing, locked/conflicted/read-only file, a tab opened during the edit, a failure on the write. → Task 8a-1 `drop_stale_basis_refused`, `drop_locked_file_writes_nothing`, `drop_disk_changed_refused`, `tab_opened_during_edit_not_door_written`, `drop_changes_only_heading_bytes`; Task 8a-2 `drop_open_file_buffer_not_door`, `drop_open_changes_only_heading_bytes`; Task 9a `drop_after_index_refresh_never_pairs_old_offset`; Task 11a `card_returns_when_refused`.
2. **Logging equals `C-c C-t`** (no-note and confirmed-note paths; Esc cancels, the named exception). → Task 8b `board_drop_equals_cycle_todo_bytes`, `drop_to_done_with_note_prompts_and_esc_cancels`, `repeater_drop_follows_plan4`.
3. **Property edits are Org's and lose nothing; the field never edits the buffer.** → Task 2b `properties_match_emacs`; Task 7b `edit_value_one_undo`, `add_field_creates_drawer`, `duplicate_key_edits_first`, `readonly_id_refused`, `drawer_other_text_untouched`, `property_field_keys_never_edit_buffer`.
4. **A view cannot rewrite its own block or another file's text by accident.** → Task 3 `unknown_keys_round_trip`, `error_view_not_rewritten`, `filled_block_parses_same`; Task 9a `opening_view_writes_nothing`; Task 12 `view_save_is_one_buffer_edit`.
5. **Query is total and correct.** → Task 3/4 `fuzz_block_never_panics`, `where_matrix`, `dates_relative_to_pinned_today`, `missing_values_sort_last`.
6. **Boards over a folder, and tag boards.** Union columns, a keyword a file lacks, a heading with no state, several board tags, a filetag column. → Task 5 `union_columns_order`, `drop_on_missing_keyword_refused`, `drop_edit_tags_multi_board_tags`, `drop_from_filetag_column_refused`.
7. **Freshness and identity.** A stale evaluation never replaces a newer one; unchanged cards keep identity, including the dropped card; an edit elsewhere (Emacs) re-evaluates. → Task 10 `stale_generation_dropped`, `unchanged_card_keeps_id`, `dropped_card_keeps_id`.
8. **Keys per preset, and big folders stay fast** (evaluation off the UI thread from an `Arc` snapshot). → Task 6 `view_keys_per_preset`; Task 1 `snapshot_is_cheap`; Task 13 perf line.

---

## Shared interfaces

### org-index (Task 1)

```rust
// crates/org-index/src/entry.rs: HeadingEntry and FileEntry gain (all derive as before; cache.rs `VERSION` 2 -> 3)
pub struct Planning { pub scheduled: Option<Date>, pub deadline: Option<Date>, pub closed: Option<Date> }
pub struct Date { pub y: i32, pub m: u8, pub d: u8 }   // calendar day only; times are dropped; derives also PartialOrd, Ord by (y, m, d)
// HeadingEntry { ..., pub props: Vec<(String, String)>, pub planning: Planning, pub priority: Option<char>, pub end: usize /* Headline.subtree_end */ }
pub struct ViewEntry { pub name: String, pub offset: usize /* the #+begin_view line */, pub body: String }
// FileEntry { ..., pub todo_keywords: Vec<(String, bool /* done */)> /* doc.settings, file order */, pub views: Vec<ViewEntry> /* org_core::view_blocks */ }

// crates/org-index/src/scan.rs
// Index { ..., pub files: BTreeMap<PathBuf, Arc<FileEntry>>, .. }   // was FileEntry; serde `rc` feature; cache JSON unchanged
pub struct Snapshot { pub root: PathBuf, pub files: BTreeMap<PathBuf, Arc<FileEntry>> }   // Send; O(files) Arc copies
impl Index { pub fn snapshot(&self) -> Snapshot; }
```

### org-core (Task 2a)

```rust
// crates/org-core/src/ops/property.rs
pub fn set_property(doc: &Document, idx: usize, key: &str, value: &str) -> Result<OpResult, OpError>; // creates the drawer; replaces the first key; `KEY+` as Emacs does (goldens)
pub fn remove_property(doc: &Document, idx: usize, key: &str) -> Result<OpResult, OpError>;           // removes an emptied drawer
pub fn set_tags(doc: &Document, idx: usize, tags: &[&str]) -> Result<OpResult, OpError>;              // required: plans 4-6 have no tag op; Org's tag alignment
// OpError gains BadPropertyKey, MultilineValue, NoSuchProperty

// crates/org-core/src/view_block.rs (Task 1): the one view-block scanner
pub struct ViewBlock { pub name: String, pub body: Range<usize>, pub whole: Range<usize> } // closed before the next headline/EOF, not inside another block; begin/end case-insensitive
pub fn view_blocks(doc: &Document) -> Vec<ViewBlock>;
// crates/org-core/src/planning.rs (Task 1, only if plan 6's timestamp_at has not landed): pure planning-line dates
pub fn planning_dates(doc: &Document, idx: usize) -> (Option<(i32, u8, u8)>, Option<(i32, u8, u8)>, Option<(i32, u8, u8)>); // scheduled, deadline, closed
```

### org-query (Tasks 3, 4, 5; no GPUI, no writes)

```rust
// crates/org-query/src/spec.rs
pub struct ViewSpec { pub name: String, pub from: Scope, pub terms: Vec<Term>, pub show: Show, pub by: Option<By>,
                      pub sort: Vec<SortKey>, pub group: Option<Group>, pub fields: Vec<Field>, pub extra: Vec<String> /* unknown lines, kept */ }
pub enum Scope { File, Folder, Path(String) }   pub enum Show { Table, Cards, Board }   // `Scope`, not `From` (prelude trait)
pub struct ParseError { pub line: usize, pub col: usize, pub msg: String }
pub fn parse_view(block_body: &str, name: &str) -> Result<ViewSpec, Vec<ParseError>>; // fill-tolerant; whole-line `# ` comments kept in `extra`
pub fn render_view(spec: &ViewSpec) -> String;    // block body; unknown lines kept in place; render(parse(x)) == x for every block we wrote
pub use org_core::{view_blocks as find_views, ViewBlock};   // one scanner (Task 1)

// crates/org-query/src/eval.rs
pub struct Row { pub rel: PathBuf, pub offset: usize, pub olpath: Vec<String>, pub entry: HeadingEntry /* clone of what the index holds */ } // no basis: en-app builds the HeadingRef
pub struct EvalOptions { pub tag_inherit: bool }
pub fn evaluate(spec: &ViewSpec, snap: &Snapshot, view_file: &Path /* the file holding the block */, today: Date, opts: &EvalOptions) -> Result<Vec<Section>, Vec<ParseError>>;
pub struct Section { pub title: Option<String>, pub rows: Vec<Row> }

// crates/org-query/src/board.rs
pub struct Board { pub columns: Vec<Column> }  pub struct Column { pub id: ColumnId, pub label: String, pub done: bool, pub cards: Vec<Row> }
pub enum ColumnId { NoState, Keyword(String), Tag(String), Other, Value(String), NoValue }
pub fn build_board(rows: &[Row], by: &By, snap: &Snapshot /* FileEntry.todo_keywords per file */) -> Board;
pub enum Edit { SetTodo(Option<String>), SetProp { key: String, value: Option<String> }, SetTags(Vec<String>) /* the heading's own tags */ }
pub fn drop_edit(board: &Board, card: &Row, to: &ColumnId, snap: &Snapshot) -> Result<Option<Edit>, DropError>;  // pure: the intent only; Ok(None) for the same column
```

### en-app (Tasks 7-12)

```rust
// crates/en-app/src/views/view_edit.rs: the only caller of ops from a view
pub enum EditOutcome { Applied(String) /* echo */, Refused(String) /* card returns */, NeedsNote /* nothing written; ask, then call again with the note */ }
pub fn apply_edit(ws: &mut Workspace, r: HeadingRef, e: Edit, note: Option<String>, cx: &mut Context<Workspace>) -> Task<EditOutcome>;
// resolve basis, preflight (disk reads off-thread), open file via buffer + save_file(path, Why::ViewEdit), closed via load/op/find_tab re-check/save(Expect::File)
// Workspace gains `index_gen: u64` (bumped on every index change) and `Why::ViewEdit` (handled as `Why::Refile`)
// views/{mod.rs, table.rs, cards.rs, board.rs, drop.rs, picker.rs}; chips in crates/en-editor/src/chips.rs

// crates/en-app/src/views/mod.rs
pub struct CardId(pub u64); // hash of (rel, ID property if any, else olpath + occurrence index among equal olpaths); display identity only
```

### `MotionEvent` additions (plan 8's contract; the one enum, at `crates/en-editor/src/motion.rs` per plan 6's placement; pure, std types only)

```rust
// added to plan 8's `pub enum MotionEvent` (created by Task 7b with plan 8's variants verbatim if neither plan 6 nor plan 8 has landed)
CardLifted { view: u64, card: u64 },
CardDropped { view: u64, card: u64, from: String, to: String },   // column keys; after apply_edit returned Applied
CardReturned { view: u64, card: u64 },                            // refused, Esc, or drag cancelled
ColumnReflowed { view: u64, column: String },
CardEntered { view: u64, card: u64 },
CardLeft { view: u64, card: u64 },
PropertyEdited { file: PathBuf, offset: usize /* heading line start */, key: String }, // emitted by OrgEditor after the commit applied
// A TODO drop also emits plan 8's existing TodoChanged { file, offset, from, to } after the change is applied
// (by the OrgEditor for an open file; by the view tab for a closed one, which plan 8's subscriber ignores).
```

Emitted with `cx.emit(..)` after the change, on the main thread. `view` is the view tab's serial, `card` is `CardId.0`, a column key is `ColumnId`'s stable string form (`Keyword:DONE`, `Tag:work`, `NoState`, …). Plan 8's workspace subscriber subscribes to each view tab when it opens; without plan 8 nothing subscribes and nothing waits.

### Messages (exact text; plan 5's `The outline changed; nothing was moved` and `<name> changed on disk; nothing was moved` are reused as `nothing was changed`)

- `The outline changed; nothing was changed` / `<name> changed on disk; nothing was changed`
- Plan 5's preflight texts with this tail: `<name> is being edited in Emacs; nothing was changed` · `<name> has unresolved changes on disk; nothing was changed` · `<name> is not UTF-8 and is read-only; nothing was changed` · `<name> is being saved; try again`
- `<file> does not use <KEYWORD>` · `<tag> comes from #+FILETAGS; nothing was changed` · `Property names use letters, digits, - and _` · `A property value is one line` · `ID is read-only`
- `Moved <title> to <COLUMN>` (TODO or property) · `View error: <msg> (line <n>)`

## File map

| File | Role | Task |
|---|---|---|
| `crates/org-index/{Cargo.toml (serde rc), src/{entry.rs, scan.rs, refresh.rs, cache.rs}}`, `tests/entry_props.rs`; `crates/org-core/src/{view_block.rs, planning.rs (if plan 6 absent), lib.rs}` | properties, planning, priority, subtree end, file keywords, view blocks, `Arc` snapshot | 1 |
| `crates/org-core/src/ops/property.rs` (+ `mod.rs`), `tests/property.rs`, `tools/org-golden-property.{sh,el}`, `tests/golden/property/*` | property and tag ops and Emacs goldens | 2a, 2b |
| `crates/org-query/{Cargo.toml, src/{lib,spec,eval,board}.rs, tests/*}`, `tools/gate.sh` (no-GPUI check) | view blocks, query, boards (pure) | 3, 4, 5 |
| `crates/en-ext/src/lib.rs`, `tests/keys.rs`; `crates/en-app/src/commands.rs`, `settings.rs` | commands, keys, menus, settings | 6 |
| `crates/org-view/src/{display.rs, rows.rs}`, `crates/en-editor/src/{chips.rs, row.rs, editor.rs}` | property card rows in the editor | 7a |
| `crates/en-editor/src/{property_edit.rs, editor.rs}`, `crates/en-app/src/{property_field.rs, workspace.rs, motion/events.rs}` | in-place property edit, the motion event types | 7b |
| `crates/en-app/src/views/{mod.rs, view_edit.rs}`, `tests/view_edit.rs` | edits from a view through plan 5's checks | 8a-1, 8a-2, 8b |
| `crates/en-app/src/views/{mod.rs, table.rs, picker.rs}`, `tests/view_tab.rs` | view tab, evaluation pipeline, table | 9a |
| `crates/en-app/src/views/{cards.rs, mod.rs}`, `tests/view_cards.rs` | cards, jump, view-local kind | 9b |
| `crates/en-app/src/views/mod.rs`, `tests/view_fresh.rs` | freshness, identity, card events | 10 |
| `crates/en-app/src/views/board.rs`, `tests/board_ui.rs` | board, keyboard move | 11a |
| `crates/en-app/src/views/drop.rs`, `tests/board_drag.rs` | pointer drag, hooks | 11b |
| `crates/en-app/src/views/picker.rs`, `crates/org-view/src/display.rs`, `crates/en-editor/src/editor.rs`, `tests/view_save.rs`, `tools/org-golden-view.{sh,el}`, `tests/golden/view/*` | block header, view-new, view-save, Emacs golden | 12 |
| `docs/perf.md`, `CLAUDE.md` | timings, plan 9 rules | 13, 14, 15 |

---

## Part A — index, ops, query (no GPUI)

### Task 1: org-index — properties, planning dates, priority, subtree end, file keywords, view blocks, snapshot

**Files:** Modify `crates/org-index/{Cargo.toml, src/entry.rs, src/scan.rs, src/refresh.rs, src/cache.rs}`, `crates/org-core/src/lib.rs`, `crates/en-app/tests/filter.rs`; Create `crates/org-core/src/view_block.rs` (and `planning.rs` if plan 6 has not landed), `crates/org-index/tests/entry_props.rs`.

**Interfaces:** Produces the `HeadingEntry`/`FileEntry` fields, `ViewEntry`, `Snapshot`/`Index::snapshot` and `org_core::view_blocks` above. Consumes org-core's `properties_with_file_level` (drop the file-level ones), `Headline.priority`/`subtree_end`, `doc.settings`' keyword sets, and planning dates from plan 6's `timestamp_at` if plan 6 has landed, else the new pure `org_core::planning_dates` (plan 4's `Stamp` only writes; nothing parses one yet). **`Arc` touch sites:** `scan.rs:63` and `refresh.rs:36`/`:65` wrap in `Arc::new`, plan 4's `Index::set_entry`, en-app `tests/filter.rs:138`; reads deref unchanged; serde's `rc` feature on the existing dependency; the cache JSON shape is unchanged.

- [ ] **Step 1: Write the failing tests:**
  - `props_in_order`: a heading with `:A: 1`, `:B: two words`, a `:C+:` line gives `[("A","1"),("B","two words"),("C+", ..)]`; file-level properties are not copied into headings.
  - `planning_dates`: `SCHEDULED: <2026-11-21 Sat 09:00 +1w>` gives `scheduled == 2026-11-21` (time and repeater dropped); a heading without them has `None`; `CLOSED: [..]` is read.
  - `priority_and_end`: `* TODO [#A] x` gives `Some('A')`; `end` equals `Headline.subtree_end` (the next heading at the same or a higher level, or the file length).
  - `file_keywords`: a file with `#+TODO: TODO NEXT | DONE CANCELLED` gives `[("TODO",false),("NEXT",false),("DONE",true),("CANCELLED",true)]`; a file without uses the index defaults.
  - `view_blocks_indexed`: two closed views and one unclosed `#+begin_view` give two `ViewEntry`s with names, begin-line offsets and bodies; `#+BEGIN_VIEW` counts; one inside `#+begin_src` does not.
  - `snapshot_is_cheap`: `snapshot()` shares every `FileEntry` (`Arc::ptr_eq`) and the snapshot is `Send`.
  - `old_cache_discarded`: a cache file written with version 2 is not loaded; the index rebuilds, and the new cache round-trips.
  - `index_stays_fast`: the 1,000-file fixture index time stays within 15% of the existing perf number in `docs/perf.md` (a printed check, asserted loosely).
- [ ] **Step 2:** `cargo test -p org-index --test entry_props`. Expected: FAIL.
- [ ] **Step 3:** Implement. Bump `cache.rs`'s `VERSION` from 2 to 3. Property values are copied as they are in the text (trimmed).
- [ ] **Step 4:** `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(index): properties, dates, priority, keywords and view blocks; Arc snapshot`.

### Task 2a: org-core — `set_property`, `remove_property`, tags

**Amendment (2026-11-22, heading-icons plan):** `set_property` / `remove_property` (with `OpError::{BadPropertyKey, MultilineValue, NoSuchProperty}`, their tests above, the heading goldens in `tests/golden/heading_property/` and `properties_match_emacs`) landed with `docs/superpowers/plans/2026-11-22-emacsnext-heading-icons.md` Task 1; Task 2a reuses them and builds only `set_tags`, and Task 2b extends the existing `tools/org-golden-property.{sh,el}` with tag cases only.

**Files:** Create `crates/org-core/src/ops/property.rs`, `tests/property.rs`; Modify `ops/mod.rs`. Plans 4-6 have no tag op (checked, architect round 1), so `set_tags` is built here; if a later-merged plan added one first, reuse it and say so.

- [ ] **Step 1: Write the failing tests** (pure; text in, text out; splices applied with `apply_splices`):
  - `set_creates_drawer_after_planning`; `set_creates_drawer_without_planning`; `set_replaces_first_duplicate`; `set_plus_appends_line`; `set_keeps_other_lines_untouched`; `remove_last_property_removes_drawer`; `remove_missing_is_error`; `bad_key_and_multiline_refused`; `crlf_and_bom_kept`; `set_in_last_heading_without_final_newline`; `drawer_not_closed_is_plain_text_so_new_drawer_is_made` (CLAUDE.md block rule); `caret_and_splices_minimal` (only the touched bytes change).
  - `set_tags_*`: tags written with Org's alignment rules (Org's default `org-tags-column`, -77, as `emacs -Q` writes it; Task 2b's goldens decide); an empty list removes the tag string and its padding.
- [ ] **Step 2:** `cargo test -p org-core --test property`. Expected: FAIL.
- [ ] **Step 3:** Implement. No GPUI, no dependencies.
- [ ] **Step 4:** `tools/gate.sh`. Commit `feat(core): property and tag ops`.

### Task 2b: Emacs goldens for property ops

**Files:** Create `tools/org-golden-property.{sh,el}`, `crates/org-core/tests/golden/property/*`, `tests/property_golden.rs`.

- [ ] **Step 1:** Write the driver as plan 5's `org-golden-outline` does (Emacs 30.2 `--batch -Q`, our inputs, `org-entry-put`, `org-entry-delete`, `org-set-tags`): about 25 cases covering the Task 2a list plus CRLF, empty drawer, drawer with a blank line, a drawer after `:LOGBOOK:`, `CUSTOM_ID`, `+` keys, a value with trailing spaces, an empty value.
- [ ] **Step 2:** The test `properties_match_emacs` compares our op's output for every case. Expected: FAIL where Task 2a guessed wrong.
- [ ] **Step 3:** Fix the ops until equal; where Emacs and the plan's rule differ, Emacs wins and the report says so. Tests never need Emacs (goldens are committed).
- [ ] **Step 4:** `tools/gate.sh`. Commit `test(core): property ops match Emacs 30.2`.

### Task 3: org-query — the view block: parse, render, find

**Files:** Create `crates/org-query/{Cargo.toml, src/lib.rs, src/spec.rs}`, `tests/spec.rs`; Modify workspace `Cargo.toml` (`publish = false`), `tools/gate.sh` (the gate has no no-GPUI check today: add a stage that fails when `cargo tree -e normal -p <crate>` lists `gpui` for `org-core`, `org-index`, `org-view`, `en-ext`, `en-search`, `org-query`), `CLAUDE.md` is Task 14.

- [ ] **Step 1: Write the failing tests:**
  - `parse_example_block` (the open question 1 example, with its whole-line `# ` comments kept in `extra`), `defaults_when_keys_missing` (`from: file`, `show: table`), `trailing_hash_is_value` (`by: todo # x` is the value `todo # x`, an error for `by:`).
  - `filled_block_parses_same`: the Open question 1 example after Emacs 30.2's `fill-paragraph` on the `where:` line (recorded, architect round 1; the two `# ` comment lines are unchanged above it) parses to the same `ViewSpec` as the unfilled block:
    ```
    from: folder where: todo=TODO,WAITING tag=work prop.STATUS!=done
    scheduled<=+7d show: board by: todo sort: deadline, priority desc
    group: file fields: todo title tags deadline prop.SOURCE
    ```
  - `render_round_trips`: for a corpus of 20 blocks, `render_view(parse_view(x)) == x` when we wrote them; edits (change `show`) change only that line.
  - `unknown_keys_round_trip`: `x-note: hi` and unrecognised lines stay in place.
  - `error_view_not_rewritten`: a block with a bad term returns `Err` with line and column, and `render` is never called on it by the app (asserted in Task 12).
  - `find_views_closed_only` (on the re-exported `org_core::view_blocks`): an unclosed `#+begin_view` before the next headline is not a view; a view inside `#+begin_src` is not a view; two views in one section; name from the `begin` line; `#+BEGIN_VIEW`/`#+END_VIEW` count.
  - `fuzz_block_never_panics`: 2,000 random inputs (seeded, deterministic) never panic.
- [ ] **Step 2:** `cargo test -p org-query --test spec`. Expected: FAIL.
- [ ] **Step 3:** Implement with the stdlib only.
- [ ] **Step 4:** `tools/gate.sh`. Commit `feat(query): view block parser and renderer`.

### Task 4: org-query — evaluation

**Files:** Create `crates/org-query/src/eval.rs`, `tests/eval.rs`.

- [ ] **Step 1: Write the failing tests** (an in-memory `Index` built from `file_entry`, no disk; evaluated through `index.snapshot()`):
  - `where_matrix`: every field and operator of Builder's calls on a 12-heading, 3-file fixture (OR with commas, AND with spaces, `?` and `!?`, `prop.X~y`, `level<=2`, `text~word`).
  - `from_scopes`: `file` uses `view_file` (the file holding the block); `folder` all files; `path:projects/` only that subtree; a missing path gives an error row-less view with a message.
  - `dates_relative_to_pinned_today`: `scheduled<=+7d`, `deadline<today`, `closed>=-1w`; headings without the date are excluded by `<`/`>` and included by `!?`.
  - `sort_and_group`: multi-key sort, `desc`, `missing_values_sort_last`, stable for equal keys, `group: file|tag|todo|prop:X`; a heading with two tags appears in each tag group once.
  - `tag_inherit_option`: with `EvalOptions { tag_inherit: true }` a child matches its parent's tag; with false it does not.
  - `empty_result_is_ok`; `error_has_line_and_col`.
  - `eval_10k_headings_under_50ms` (release-mode perf printed, loosely asserted at 5x in debug).
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(query): evaluate views over the index`.

### Task 5: org-query — board and card models, the drop intent

**Files:** Create `crates/org-query/src/board.rs`, `tests/board.rs`.

- [ ] **Step 1: Write the failing tests:**
  - `columns_by_todo_keywords`, `no_state_column_only_when_needed`, `union_columns_order` (two files with different `#+TODO`), `done_columns_marked`.
  - `columns_by_tag`, `columns_by_prop_first_seen_order`, `other_and_none_columns`.
  - `drop_edit_todo` (`Ok(Some(SetTodo(Some("DONE"))))`), `drop_to_no_state_sets_none`, `drop_edit_prop` (set and remove), `drop_edit_tags` (source tag out, target tag in, other tags kept in order, own tags only), `drop_edit_tags_multi_board_tags` (a card with board tags `a` and `b` sits in `a`, the first in `by:` order; dropped on `c` its own tags lose `a` and `b` and gain `c`), `drop_from_filetag_column_refused` (`<tag> comes from #+FILETAGS; nothing was changed`), `drop_on_missing_keyword_refused` (`<file> does not use <KEYWORD>`, from `FileEntry.todo_keywords`), `drop_on_same_column_is_none` (`Ok(None)`).
  - `sort_decides_card_order` (no manual order).
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(query): board model and drop intents`.

## Part B — commands and the editor card

### Task 6: en-ext, settings — view commands, keys, menus

**Files:** Modify `crates/en-ext/src/lib.rs`, `tests/keys.rs`, `crates/en-app/src/{commands.rs, settings.rs, settings_page.rs}`.

- [ ] **Step 1: Write the failing tests:** `view_keys_per_preset` (rows for `view-open`, `view-new`, `view-edit`, `view-save`, `view-refresh`, `view-set-kind` in all three presets, "—" allowed), the three key-conflict tests pass, `windows_has_no_ctrl_x_or_ctrl_c_prefix`, `alt_enter_stays_zen`; settings `properties_as_cards` (true), `property_card_readonly` (`["ID"]`), `card_fields` (3), `tag_inherit` (false) round-trip through `AppData`; the View menu lists the commands with `key_label`.
- [ ] **Step 2-4:** Run (FAIL), implement (commands reach `Workspace::run_command` and are stubs saying `Views are not ready` until Task 9a), gate. Commit `feat(ext): view commands, keys and settings`.

### Task 7a: property cards in the editor (display)

**Files:** Modify `crates/org-view/src/{display.rs, rows.rs}`, `crates/en-editor/src/{row.rs, editor.rs, lib.rs}`; Create `crates/en-editor/src/chips.rs`, `crates/en-editor/tests/property_card.rs`.

**Interfaces:** Produces `RowKind::PropertyCard { heading, drawer: Range<usize>, fields: usize }` in org-view (pure data, in place of `RowKind::FoldedDrawer` for a closed, folded `:PROPERTIES:` drawer when `properties_as_cards` is on), the chip components in `en_editor::chips` (muted key chip, value text, `+` chip, TODO keycap, tag and date chips; en-app's views reuse them), and the card drawing in en-editor's rows. Field text is read from the drawer for drawn rows only, cached per line.

- [ ] **Step 1: Write the failing tests** (headless; assert rows and text):
  - `drawer_shows_as_card_row` (fields in order; raw lines hidden); `unclosed_drawer_is_plain_text`; `cards_off_shows_raw` (`properties_as_cards = false`); `caret_in_drawer_reveals_raw`; `logbook_drawer_unchanged` (other drawers keep `FoldedDrawer`).
  - `rows_built_for_drawn_rows_only` (a 10k-heading file does not read drawer fields off screen); `fold_state_unchanged` (the same folds before and after cards are turned on).
- [ ] **Step 2:** `cargo test -p en-editor --test property_card`. Expected: FAIL.
- [ ] **Step 3:** Implement. No editing yet.
- [ ] **Step 4:** `tools/gate.sh`. Commit `feat(editor): properties drawer shown as a card`.

### Task 7b: editing a property card in place

**Files:** Create `crates/en-editor/src/property_edit.rs`, `crates/en-app/src/property_field.rs`, `crates/en-app/tests/property_field.rs`, and `crates/en-editor/src/motion.rs` plus en-app's `motion/{mod.rs, events.rs}` re-export if neither plan 6 nor plan 8 has created them; Modify `crates/en-editor/src/editor.rs`, `crates/en-editor/tests/property_card.rs`, `crates/en-app/src/{workspace.rs, lib.rs}`, `crates/en-ext/src/lib.rs` (the `PropertyField > Input` context rows: Enter commits, Escape cancels, all three presets).

**Interfaces:** Consumes Task 2a and 7a. Editor methods `commit_property(heading, key, value) -> Result<(), String>` and `remove_property_field(heading, key) -> Result<(), String>`: each is one `apply` (one undo step) of `set_property`/`remove_property`, or the exact refusal message with nothing changed. A click on a value or `+` makes the editor emit `EditorEvent::EditProperty { heading, key: Option<String>, anchor }`; the workspace opens `property_field.rs`'s overlay (gpui-kit `Input`, key context `PropertyField > Input`), a sibling of the editor element, and on Enter calls the editor's commit; the editor emits `MotionEvent::PropertyEdited { .. }` after applying it. Creates or extends the one `MotionEvent` enum with all of plan 9's variants (Shared interfaces; std field types only, so this task needs nothing from later tasks).

- [ ] **Step 1: Write the failing tests** (headless; assert text, undo and echo):
  - `edit_value_one_undo`: edit `:STATUS:` from `open` to `done`; text equals `set_property`'s result; `ctrl-/` restores it in one step.
  - `add_field_creates_drawer` for a heading without one; `add_field_appends` to an existing drawer; `duplicate_key_edits_first`; `remove_field_removes_empty_drawer`.
  - `bad_key_refused` and `multiline_refused` with the exact messages, nothing changed; `readonly_id_refused`.
  - `drawer_other_text_untouched`: lines in the drawer the card cannot show (a `:KEY:` with no value, odd spacing) are preserved byte for byte when another field is edited.
  - `edit_in_narrowed_view_stays_narrowed`.
  - `property_field_keys_never_edit_buffer` (en-app): with the field open, Emacs-preset `ctrl-k`, `ctrl-w`, `ctrl-y`, `alt-d` and typed text change only the field; the buffer's text and version are unchanged until Enter.
  - `property_edited_event_after_commit` (en-app): one `PropertyEdited` after the text changed; none on Esc or a refusal.
- [ ] **Step 2:** `cargo test -p en-editor --test property_card` and `cargo test -p en-app --test property_field`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** `tools/gate.sh`. Commit `feat(editor): edit a property card in place`.

## Part C — edits from a view (high-risk)

### Task 8a-1: view_edit — references, preflight and closed files (TODO, property, tags)

**Files:** Create `crates/en-app/src/views/{mod.rs, view_edit.rs}`, `crates/en-app/tests/view_edit.rs`; Modify `crates/en-app/src/{lib.rs, workspace.rs (index_gen), outline_move.rs (export Basis/HeadingRef helpers only)}`.

**Interfaces:** Consumes plan 5's `HeadingRef`, `indexed_heading_ref`, preflight, the `find_tab` re-check, `set_before_door_write` and the `Via` write log; plan 4's `set_todo` (`TodoHow::To`), `ws.now()`, `org_store::load`/`save`; Tasks 2a and 5. Produces `apply_edit` (closed-file path), `Workspace::index_gen` (bumped on every index change) and the Messages above. The write log hook of plan 5 is reused.

- [ ] **Step 1: Write the failing tests** (root is a tempdir; references from `indexed_heading_ref`):
  - `drop_closed_file_sets_keyword`: a closed file's heading `TODO` to `DONE`: bytes equal `set_todo(.., &TodoHow::To(Some("DONE")), &ws.now(), None)` output (with CLOSED per the file's logging), file on disk updated, index and sidebar refresh, `index_gen` rises, echo `Moved X to DONE`.
  - `drop_changes_only_heading_bytes`: a diff of before/after touches only the heading's own range (line, planning, logbook) and nothing else; CRLF and BOM kept.
  - `drop_stale_basis_refused`, `drop_disk_changed_refused` (`before_door_write` hook rewrites the file; `save` returns Conflict; the external bytes stay), `drop_locked_file_writes_nothing`, `drop_missing_file_refused`, `tab_opened_during_edit_not_door_written` (the file is opened between the preflight and the door write: refused, disk unchanged).
  - `property_drop_sets_and_removes`; `tag_drop_changes_tags_only`.
  - `drop_to_keyword_file_lacks_refused`.
  - `needs_note_writes_nothing`: a target keyword with `@` and `note: None` returns `NeedsNote` and the file is unchanged.
- [ ] **Step 2:** `cargo test -p en-app --test view_edit`. Expected: FAIL.
- [ ] **Step 3:** Implement. Disk reads and door writes run on `background_spawn`; `apply_edit` returns a `Task<EditOutcome>`.
- [ ] **Step 4:** `tools/gate.sh`. Commit `feat(app): view edits on closed files through the plan 5 checks`.

### Task 8a-2: view_edit — open files

**Files:** Modify `crates/en-app/src/views/view_edit.rs`, `crates/en-app/src/saving.rs` (`Why::ViewEdit` handled as `Why::Refile`), `tests/view_edit.rs`.

**Interfaces:** Consumes plan 5's buffer preflight (no pause or pending deletion, not `saving`, not lossy or read-only, `verify` and a fresh `emacs_lock` off-thread) and plan 4's `save_file`. The change is computed from the live document and applied in the same main-thread turn, right after re-checking `version()` against the reference's `Basis::Buffer`.

- [ ] **Step 1: Write the failing tests:**
  - `drop_open_file_buffer_not_door`: an open file changes in its buffer (one undo step), `write_log` shows `Buffer` only after `save_file`, never `Door`.
  - `drop_open_changes_only_heading_bytes` (as 8a-1's, in the buffer; CRLF and BOM kept).
  - `drop_paused_or_lossy_or_readonly_refused` (plan 5's texts with `nothing was changed`), `drop_open_locked_refused`, `drop_open_stale_version_refused` (type into the buffer after the reference was taken).
  - `open_property_and_tag_drop_one_undo_each`.
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(app): view edits on open files through save_file`.

### Task 8b: view_edit — logging notes, repeaters, races

**Files:** Modify `crates/en-app/src/views/view_edit.rs`, `tests/view_edit.rs`.

- [ ] **Step 1: Write the failing tests:**
  - `board_drop_equals_cycle_todo_bytes`: for 10 plan-4 golden inputs, a drop to the keyword `C-c C-t` would reach gives identical bytes (open and closed file), on the no-note path and with a confirmed note.
  - `drop_to_done_with_note_prompts_and_esc_cancels` (`@` keyword spec): `NeedsNote`; plan 4's `Note: ` prompt (`todo-note` history) opens; nothing written until confirmed; Esc leaves the file unchanged and the card returns (the named exception to `C-c C-t`); confirm calls `apply_edit` again with the note and the same reference and writes the LOGBOOK entry plan 4 writes.
  - `repeater_drop_follows_plan4`: a repeating task dropped on DONE behaves as plan 4's `set_todo` (state, dates, log) and echoes plan 4's `REPEATER_MESSAGE` (plan 6's behaviour if it has landed); the outcome says which column the card lands in.
  - `typing_in_buffer_during_note_prompt_refuses` (basis changed while the prompt was open: `The outline changed; nothing was changed`).
  - `two_drops_in_a_row_second_uses_fresh_basis`: a second drop on the same file before the view's re-evaluation is refused with the outline text and writes nothing; after the re-evaluation it succeeds. `drop_during_save_in_flight_refuses` (`<name> is being saved; try again`).
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(app): view edits log like C-c C-t and survive races`.

## Part D — views in the app

### Task 9a: the view tab — opening a view, evaluation, table

**Files:** Create `crates/en-app/src/views/{table.rs, picker.rs}`, `tests/view_tab.rs`; Modify `workspace.rs`, `views/mod.rs`.

**Interfaces:** The view tab follows plan 3's `CollectView` pattern (a non-editor tab with no path: no save, close prompt, check or file state reaches it). Evaluation: `Index::snapshot()` on the UI thread, `evaluate` on `background_spawn` when the scope holds more than `SYNC_MAX` headings (inline otherwise), result tagged with `index_gen`; a result whose generation is not the latest is dropped. Cards hold `Row`s plus the generation; `HeadingRef`s come from `indexed_heading_ref` only at that generation (Builder's calls).

- [ ] **Step 1: Write the failing tests:**
  - `view_open_lists_blocks`: `view-open` picks from the current file's views, then the folder's (from `FileEntry.views`, no file read); opens a tab named after the view.
  - `table_rows_match_evaluate`; `group_sections_shown`.
  - `view_error_shown_in_place`: a bad view shows `View error: ...` and the editor's block is untouched.
  - `opening_view_writes_nothing` (`write_log` empty, file mtimes unchanged).
  - `drop_after_index_refresh_never_pairs_old_offset`: rows evaluated at generation g; a heading inserted above the card in that file and the index refreshed (g+1) before re-evaluation lands; an edit through the card is refused with `The outline changed; nothing was changed` and no byte changes; after re-evaluation the same edit hits the right heading.
  - `large_scope_evaluates_off_thread` (over `SYNC_MAX` headings: the UI-thread part is the snapshot only); `table_draws_only_visible_rows` (10k rows build under a bound).
- [ ] **Step 2-4:** Run (FAIL), implement (virtualised table), gate. Commit `feat(app): view tab and table`.

### Task 9b: cards view, jump to heading, view-local kind

**Files:** Create `crates/en-app/src/views/cards.rs`, `tests/view_cards.rs`; Modify `views/mod.rs`, `crates/en-editor/src/chips.rs` (only if a chip is missing).

- [ ] **Step 1: Write the failing tests:**
  - `cards_show_chips` (TODO keycap, tags, scheduled/deadline, `fields:` properties up to `card_fields`, file name in folder scope).
  - `jump_to_heading`: `Enter` and click open the file at the heading, unfolded; Back returns; a stale offset opens by the index's offset and the index refreshes.
  - `set_kind_is_view_local` (`view-set-kind` remembered in `view-state.json` via `AppData::write`, keyed by root-relative path and view name; the file is not written).
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(app): cards view and jump to heading`.

### Task 10: freshness, identity and the card events

**Files:** Create `tests/view_fresh.rs`; Modify `views/mod.rs`.

- [ ] **Step 1: Write the failing tests:**
  - `index_change_reevaluates` (file edited on disk, then watcher refresh: rows change); `stale_generation_dropped`; `edit_in_editor_reflows_view`.
  - `unchanged_card_keeps_id` (`CardId` stable across a refresh that edits another heading in the same file, shifting offsets); `dropped_card_keeps_id` (a TODO drop changes the file; the card keeps its `CardId` and moves column: no `CardLeft`/`CardEntered` for it).
  - `card_enter_and_leave_events` (a card appearing/leaving emits `CardEntered`/`CardLeft`; a column whose cards changed emits one `ColumnReflowed`).
  - `events_need_no_subscriber` (with no subscriber, emitting costs nothing and nothing waits).
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(app): live views and card events`.

### Task 11a: the board, keyboard moves

**Files:** Create `crates/en-app/src/views/board.rs`, `tests/board_ui.rs`; Modify `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/keys.rs` (the `ViewTab` context rows, three presets).

**Interfaces:** Columns from `build_board`; a move calls `drop_edit`, then `apply_edit`. `Shift+Left/Right` (bound in `en-ext` as `ViewTab` context rows, three presets) moves the focused card to the neighbouring column; it is the accessible route and the headless test route for every write case.

- [ ] **Step 1: Write the failing tests:**
  - `board_columns_render_counts`; `collapse_done_column`; `by_prop_and_by_tag_boards`.
  - `keyboard_move_card_writes` (to DONE: file bytes, column counts, `Moved X to DONE` echo; one `CardDropped` and one `TodoChanged` event after the write).
  - `card_returns_when_refused` (locked file: card back in its column, message shown, `CardReturned` emitted, nothing written).
  - `drop_across_files_in_folder_board` (each card edits its own file only; the other files' bytes and mtimes unchanged).
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(app): kanban board with keyboard moves`.

### Task 11b: dragging a card

**Files:** Create `crates/en-app/src/views/drop.rs`, `tests/board_drag.rs`; Modify `views/board.rs`.

**Interfaces:** `drop.rs` has the pure resolver `resolve_drop(board, card, hover) -> Option<ColumnId>` (column body or header; the source column and a collapsed done column rules), and entry points `board_hover(card, pos)`, `board_drop(card, pos)`, `board_cancel()` that tests call directly. A drop goes through the same path as 11a's keyboard move.

- [ ] **Step 1: Write the failing tests:**
  - `drop_moves_card_and_writes` (drop on DONE; one `CardDropped`); `drop_same_column_nothing`; `escape_cancels_drag` (no write, `CardReturned`); `hover_emits_card_lift_once` (`CardLifted`).
  - `drag_starts_only_from_card_handle` (click on the title jumps, no drag).
  - `drag_while_filter_changes_is_cancelled`; `drag_while_view_reevaluates_keeps_card` (the dragged card's `CardId` survives a re-evaluation; if it left the result, the drag is cancelled).
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(app): drag cards between columns`.

### Task 12: making and saving views, the block header in the editor

**Files:** Modify `crates/en-app/src/views/picker.rs`, `workspace.rs`, `crates/org-view/src/display.rs`, `crates/en-editor/src/editor.rs`; Create `tests/view_save.rs`, `tools/org-golden-view.{sh,el}`, `crates/org-query/tests/golden/view/*`, `crates/org-query/tests/view_golden.rs`.

- [ ] **Step 1: Write the failing tests:**
  - `view_block_shows_header` (a closed `#+begin_view` block as one header row: name, kind, count, Open; an unclosed one stays plain text; caret inside reveals the raw lines); `view_blocks_agree_with_display` (for 20 inputs, `org_core::view_blocks` and org-view's `lines.rs` block rule pick the same blocks).
  - `view_new_inserts_block_as_one_edit`: `view-new` (name, scope, kind) inserts a block under the caret's heading end as one undo step in the buffer; no file write by itself.
  - `view_save_is_one_buffer_edit`: `view-save` replaces only the block's bytes (`render_view`), keeping unknown lines; one undo step; the file is saved by the normal path. `view_save_after_fill_writes_one_clause_per_line`.
  - `view_edit_jumps_to_block`; `error_view_not_rewritten` (`view-save` on a view with errors is refused with the message).
  - `view_in_closed_file_edit_refused` (to change a view the file must be opened; nothing is written from the picker).
  - `emacs_roundtrip` (goldens from `tools/org-golden-view.{sh,el}`: Emacs 30.2 `--batch -Q`, temp `HOME` and `XDG_CACHE_HOME`, lock/backup/auto-save files off, `</dev/null`, `timeout 60`, as plan 4's driver. Recorded: `org-element` gives `special-block` with `:type "view"` and the name as `:parameters`, also for `#+BEGIN_VIEW`; the block after `fill-paragraph` on a key line, which `parse_view` reads as the same `ViewSpec`; the app's inserted block is byte-identical to the documented format. The test reads only committed goldens).
- [ ] **Step 2-4:** Run (FAIL), implement, gate. Commit `feat(app): create, save and show view blocks`.

## Part E — finish

### Task 13: big folders, perf and polish

**Files:** Modify `docs/perf.md`; Create `crates/en-app/tests/view_perf.rs`.

- [ ] **Step 1: Write the failing tests:** `view_over_gen_fixtures_folder` (fixture folder from `en-cli gen-fixtures` at its large size: evaluate a folder-wide board in time bound; first paint of a 5,000-card column draws only visible cards); `scroll_work_proportional_to_viewport`; `property_card_scroll_no_parse_off_screen`.
- [ ] **Step 2-4:** Run (FAIL), tune, gate. Record "Views" lines in `docs/perf.md` (index time delta from Task 1, evaluate time, first paint). Commit `perf(app): views on large folders`.

### Task 14: documentation of the rules in CLAUDE.md

**Files:** Modify `CLAUDE.md`.

- [ ] Add "Plan 9 (views) rules": the view block format (fill-tolerant, whole-line `# ` comments, case-insensitive begin/end), "a view edits only through `view_edit.rs` (plan 5's checks); `org-query` never writes", card `HeadingRef`s only at the evaluation's `index_gen`, the new crate in the no-GPUI list (and the gate's check), the cache version 3 and `Arc<FileEntry>`, the new key contexts `PropertyField > Input` and `ViewTab` added to the exact context list, and "views emit plan 8's `MotionEvent`; no other motion hook". Run `tools/gate.sh`; commit `docs: plan 9 rules`.

### Task 15: full gate, Windows check and the branch review

**Files:** Modify `docs/perf.md`.

- [ ] **Step 1:** Run `tools/gate.sh --full`. Expected: `gate: passed`.
- [ ] **Step 2:** Make scratch roots outside `~/org` and the Windows org folder (reading them is fine, content never committed): `~/emacsnext-scratch/check/` and `C:\Users\<user>\emacsnext-scratch\check\`, each holding: copies of `~/org/tasks.org` (TODO, DONE, WAITING states as in the corpus); a file of headings with `:STATUS:`, `:TYPE:`, `:SUMMARY:`, `:TOPICS:` drawers copied in the corpus' shape; a `notes/` folder of three files; a CRLF file and a BOM file; a file with `#+TODO: TODO NEXT | DONE CANCELLED`; a file with `@`-logging keywords and a repeating task; and `views.org` with five views (a table of open TODOs, a cards view of notes by `:STATUS:`, a board by todo over the folder, a board by prop `STATUS`, a view with an error).
- [ ] **Step 3:** Run `tools/run-windows.sh --build`; take the timings of Task 13 on both roots; record them in `docs/perf.md`. Commit `docs: view timings on Windows`.
- [ ] **Step 4:** Ask for the Opus branch review (Review Focus above). One fix round, then the same reviewer checks the fix.
- [ ] **Step 5:** Ask for the user's check with `tools/board.sh wait <#this issue> "Visual check on Windows: run tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check' (and again with --root 'C:\Users\<user>\emacsnext-scratch\check') and try ..."`; never `~/org`. Checklist:
  - **Property cards:** a drawer shows as a card; edit a value, add a field, remove one, `ctrl-/` undoes each in one step; caret into the drawer shows raw text; open the file in Emacs afterwards and `git diff --no-index` against a pristine copy shows only those lines.
  - **Views:** open each of the five views; the error view shows its message; table, cards and board look right in Shine light and dark; jump from a card to its heading and Back.
  - **Board:** drag a card TODO to DONE (CLOSED line appears as `C-c C-t` makes it); drag to a keyword that needs a note (prompt; Esc cancels and the card returns); drag in an open dirty file; drag a card whose file is open in Emacs (lock): refused, card returns, nothing changed; drag on a `STATUS` property board; keyboard moves; collapse DONE.
  - **Freshness:** edit a heading in Emacs and see the view update; a file with a different `#+TODO` in the folder board.
  - **Saved views:** `view-new`, `view-save`; the block is plain text in Emacs and folds there; reopen after restart.
  - **Motion hooks:** nothing animates yet (plan 8); the card does not flicker on drop.
  The user's notes become follow-up issues. The plan is done when the user resumes the issue.

---

## Notes for later plans

- Plan 8 subscribes to plan 9's `MotionEvent` variants (card lift on drag, column reflow, card enter/leave, property edit) with its tokens and reduce-motion; `TodoChanged` from a drop already reaches its TODO effect.
- Manual card order (a `:ORDER:` property or heading order through plan 5's move ops), inline view previews, formulas/rollups, backlink views, images in cards, views in the agenda (plan 7), and restyling for the reading view's final look (#148).
