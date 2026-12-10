# emacsnext Plan 4 — Editing and saving — Implementation Plan

Loop label / slug: `plan4-editing`. High-risk (writes user files): one Opus review of the branch before it lands (Task 20).

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the viewer an editor that saves safely. It gets typing, IME, a selection with the Emacs mark, undo/redo, the kill ring and clipboard, and incremental find (isearch). Saves go through one checked door (`org-store`): an atomic write, a hash check before every write, an Emacs lock banner, a choice when the file has changed on disk, and autosave that pauses when it must. TODO-state writing (#73) is exactly what Org writes. The Edit menu's items come alive.

**Architecture:** `org-store` (new crate, no GPUI) owns every read and write of a user file. Only `crates/org-store/src/atomic.rs` writes. `save` re-reads the file, compares the blake3 hash, checks for an Emacs lock and then writes atomically, all in one synchronous call.

Edits are byte splices. `Document::edit` (org-core) applies them and re-scans only the sections they touch. `Lines::apply` and `View::apply_edit` (org-view) patch the line table and the rows. The editor (`en-editor`) runs every change through one pipeline, `OrgEditor::apply`, which also records undo.

`en-app` holds the per-file disk state (`saving.rs`): saves, the external-change checks (watcher, window focus, before each write), the conflict and lock bars, and autosave. TODO commands compute their splices with pure org-core functions, checked byte for byte against goldens produced by Emacs 30.2's own Org.

**Tech Stack:** Rust 1.99 (edition 2024), `gpui-kit =0.9.0` (GPUI from `gpui-pre =0.3.11`), plan 1–3 crates. New: `org-store` (deps `blake3 = "1"`, `org-index` for `protect`); `chrono = { version = "0.4", default-features = false, features = ["clock"] }` in `en-app` only, for the local time of log stamps (0.4.45 is already in `Cargo.lock`). Emacs 30.2 (`/usr/bin/emacs`, Org 9.7.11) is used once, by a `tools/` script, to produce TODO goldens. Tests and the gate never need it.

**Spec:** `docs/superpowers/specs/2026-11-17-emacsnext-design.md`. The parts it argues from: "en-editor", "en-app" (Saving), "Settled after the builder check" (Emacs side files, conflict protocol, concealed text and folds, reparse), and "Decided by the user", in particular the last bullet, "Plan 4 (user, 2026-11-19)". That bullet's three decisions are binding: Emacs edit keys, autosave, and TODO writing. Issue #73 gives the TODO work. Plans 1–3 are merged to main before this plan starts.

## Open questions for the user

Each question has a default. The plan is written to its default, so work does not wait on an answer.

1. **TODO keys on Windows and macOS.** Shift+←/→ and Ctrl+Shift+←/→ are selection keys there. *Default:* in those presets they always select. TODO changes use fast selection (Windows `Ctrl+Shift+T`, macOS `C-c C-t`), which falls back to the plain cycle when the file defines no fast keys, or `M-x org-shiftright` and its siblings. Org's Shift-arrow TODO keys exist in the Emacs preset only.
2. **Repeating tasks** (`SCHEDULED: <… +1w>`). Org resets a repeating entry to TODO and moves its date when it is marked DONE. *Default:* not in plan 4. The entry stays DONE, and the echo area says `This entry repeats; repeaters are not applied yet (the date did not move)`. Repeaters go to a later plan.
3. **Logging default.** The user's Emacs leaves `org-log-done` at Org's default (off), yet the corpus holds `CLOSED:` lines and `- State` entries from an earlier setup. *Default:* Org's default, so a file only gets `CLOSED:` when it says `#+STARTUP: logdone` or when the new setting `todo_log_done` is `"time"`.

## Builder's calls (decided here; the user can override)

- **Text storage stays a `String`, not a rope.** The spec leaves "the rope implementation" to the builder. org-core, org-view and the index all work on `&str` byte offsets. A splice into 3.5 MB is one memmove of well under 1 ms, and the typing budget is measured (Task 8a).
- **Reparse is incremental, by section.** `Document::edit` re-scans only the region from the headline that owns the edit to the next headline after it. Blocks and drawers never cross a headline, so a section's classification depends only on its own lines. An oracle test checks the result against a full parse. A whole-file re-parse happens only when the TODO keywords change (an edit to a `#+TODO:` line) or the BOM or the first line ending changes. Such an edit is outside the 16 ms typing budget, just as Org needs `C-c C-c` there.
- **Invisible edits follow the user's Emacs** (`org-catch-invisible-edits 'show-and-error` in the user's Emacs config). Typing, Enter, Backspace, Delete, `C-k` and `M-d` refuse to edit when the character at or before point is hidden by a fold. Instead they reveal it and say `Folded text revealed; repeat the edit to apply it`. Kills and yanks of an explicit region, undo and TODO commands may change hidden bytes, as the spec allows. After an undo the edited place is shown.
- **`delete-selection-mode` is on** (it is on in the user's Emacs). Typing, pasting, Backspace and Delete replace an active region.
- **Undo is linear with redo.** Emacs's undo-of-undo is not copied. Typing groups up to 20 characters (Emacs's amalgamation size). A save closes the open group. History is capped at 2,080,000 bytes of splice text, the user's `undo-limit` (13 × 160000); the newest entry is always kept.
- **The kill ring keeps 120 entries** (Emacs 30's `kill-ring-max`). Kills write the system clipboard. Yank first takes in an external clipboard text that differs from the ring head, as Emacs's interprogram paste does.
- **Key collisions from plan 3's notes are settled in Task 7:**
  - Emacs `C-w` is kill-region, so close-tab is `C-x k` only.
  - Emacs `C-o` is open-line. The open-file dialog keeps no Emacs key, since `C-x C-f` is find-file.
  - Save is `M-s` and `C-x C-s`.
  - Windows `Ctrl+X` is Cut and `Ctrl+C` is Copy, so no Windows row may begin with `ctrl-x` or `ctrl-c`. Windows narrow and widen move to `Ctrl+Shift+N` and `Ctrl+Shift+W`, and Windows `org-todo` is `Ctrl+Shift+T`.
  - macOS keeps `ctrl-x n s/w` and `ctrl-c ctrl-t` (its clipboard keys are `cmd-`).
  - Windows `Ctrl+F` and macOS `Cmd+F` move from consult-line to the new Find. consult-line stays in M-x and keeps its Emacs `M-g l`.
- **Edit menu items become editor commands** (`editor::undo`, `editor::cut`, …) in the same menu places. They are enabled when a tab is open, so `key_label` gives each its key in every preset.
- **Find is our own isearch bar** at the bottom of the editor pane. It uses smart case (a capital letter makes the search case-sensitive, as in Emacs), shows a lazy count `3/17` (the user has `isearch-lazy-count t`), wraps, and opens folds to show the match. `C-g` restores the point and the folds.
- **The IME sees only the point's line.** UTF-16 offsets in the input handler are relative to the start of that line, so no call costs O(file). A composition is inserted into the text as it is typed, and its commit is one undo step. Autosave waits while a composition is marked.
- **Saves run on the background executor.** They take a snapshot of the text and its undo state id. While a save is in flight a second request for the same file is queued, not run. Edits typed during a save leave the buffer dirty.
- **An unmodified buffer never writes.** That covers save, autosave, close, blur and quit, and it is how "open and save gives identical bytes" holds without depending on the editor. The one exception is "Keep mine": it is the user's explicit choice to put the buffer on disk (for example a clean tab whose file was deleted), and it still runs the full check.
- **One editor per path.** `open_file` reuses an open tab and a split moves a panel, so every `FileState` belongs to exactly one editor. The show-both editor has `path() == None`, so no save, autosave, check or file state ever reaches it.
- **What a dirty tab shows in the sidebar and in search.** The index and the search corpus are refreshed from the buffer after each save and after each 2 s idle tick. Heading clicks for an open file resolve through the outline path in the editor's live outline, never through the index's possibly stale offset.
- **Lock detection follows Emacs's lock files.** Locks are `.#name.org` next to the file: a dangling symlink on Linux, a small regular file on Windows. They are found with `symlink_metadata`, next to the path as opened and, when it differs, next to its canonical path (Emacs locks the truename). The app never creates, changes or removes one. A lock is checked at open, on window focus, before every write, and every 2 s while a tab is lock-paused. **Note: the user's Emacs runs with lock files turned off, so the banner will not fire for their own Emacs. The hash check is the guard that matters there.**
- **TODO goldens come from Emacs 30.2.** Our own elisp driver (`tools/org-golden.el`) runs `emacs --batch -Q` with `LC_ALL=C TZ=UTC` and a fixed time over inputs we write. The results are committed as test expectations: that is observed behaviour, not copied Org test text. Where Emacs disagrees with a rule written in Task 6a or 6b-2, Emacs wins and the task report says so.
- **Org's state-change logging is followed exactly** for the keyword specs (`!`, `@`, `/!`) and for the `#+STARTUP` words `logdone`, `lognotedone`, `nologdone`, `logdrawer`, `nologdrawer`, `logstatesreversed` and `nologstatesreversed`. The `LOGGING` and `LOG_INTO_DRAWER` properties are not read in plan 4. `org-adapt-indentation` is taken as nil (Org ≥ 9.5's default; the user does not set it).
- **Note prompts.** A note (`@`) is asked for in the minibuffer, one line, before anything changes. `C-g` applies the state change without the log entry, as `C-g` in Org's note buffer does.
- **Fast selection** is a small popup in the `TodoSelect` context. It opens only when the file defines fast keys (Org's `org-use-fast-todo-selection 'auto`). The popup reads the file's own key characters, which is a stated exception to "no file other than en-ext spells a key string". Its Space, Escape and `C-g` rows are in en-ext.

## Global Constraints

Plans 1–3's constraints stay binding (CLAUDE.md "Rules", "Plan 2 rules", plan 3's Global Constraints), except that user files are now written. Restated and added:

- **One door for user files.** A user file is written only by `org_store::save`, and the bytes reach disk only in `crates/org-store/src/atomic.rs` (`write_atomic`). The write uses a temp file in the same directory named `.<name>.<pid>-<n>.emacsnext-tmp`, which the index already ignores. Then fsync, then rename. The canonical target is kept, so a symlink survives, and so is the Unix file mode. No directory is created, and a failed write removes its temp file.
  - `tools/gate.sh`'s fs-write grep allows exactly `crates/org-index/src/cache.rs`, `crates/en-app/src/app_data.rs` and `crates/org-store/src/atomic.rs`. Task 1 changes the grep and CLAUDE.md's writer list together.
- **The hash check is never skipped.** `org_store::save` re-reads the file and compares its blake3 hash with the `Expect` the buffer holds, in the same synchronous call as the write. There is no `await` between the check and the rename. "Keep mine" and "Save anyway" pass through the same check: keep mine adopts the version the conflict bar was raised for (recorded in the pause, never a fresh read) as the expected one, so a change made after the bar appeared conflicts again; save anyway skips only the lock test.
- **Never save a lossy (non-UTF-8) tab.** The editor is read-only for it, and `org_store::save` itself refuses `lossy: true` with `SaveError::Lossy`.
- **Emacs locks block saving.** When `.#<name>` exists next to the file (`symlink_metadata`, so a dangling symlink counts), save and autosave refuse with `SaveError::Locked` and the tab shows the lock banner. Only an explicit "Save anyway" writes. The app never writes, removes or takes a lock.
- **Autosave** runs 2,000 ms after the last edit, on tab close, on window blur and on quit, always through `org_store::save`. It pauses for a file that has a conflict, a lock or a deletion pending, and while an IME composition is marked (`save_file` itself returns `Paused` for `Autosave` and `Blur` while `composing()`). The setting `autosave` (default `true`) turns it off.
- **Tests never write outside a tempdir.** Every test line that writes a file, and every line calling `create_dir_all`, ends with `// gate: allowed`. `.cargo/config.toml` (new) sets `[env] EMACSNEXT_WRITE_GUARD = "1"` and `tools/gate.sh` exports it. While it is set, `org_store::save` refuses (`SaveError::Protected`) any path that `org_index::protect::check_not_protected(path, &[])` refuses, so no test or `cargo run` can write into `~/org` or the Windows Documents\org folder. The Windows exe (launched directly by `tools/run-windows.sh`) does not have it set. The guard is read at run time with `std::env::var`, never with `env!` or `option_env!`: Cargo builds the Windows exe with the same `.cargo/config.toml`, and a baked-in guard would refuse the user's own files.
- **The source text is the truth.** Every change is a list of `Splice`s applied by `Document::edit`, and untouched bytes stay as they were.
  - An inserted newline is the file's newline (`Document::newline`), and pasted or yanked text has its line endings converted to it.
  - The point never sits between `\r` and `\n` or before the BOM, and no edit removes or moves the BOM.
- **Per-keystroke work is bounded.** A splice is a memmove. Offsets shift in one pass over the headline and line tables. Only the edited section is re-scanned, re-classified and re-rowed, and only drawn rows are restyled. The perf checks are `en-editor/tests/perf.rs`'s typing budgets (each a median under 16 ms on `journal(3_500_000, 7)`, plus `big_section` and `long_line`), run by `gate.sh --full`, and the `typing` figure of `en-app --timing` on Windows (Task 20).
- **Undo.** Each command is one undo step, and consecutive typing groups up to 20 characters. Undo does not restore fold or narrow state, but shows the edited place. A reload from disk clears undo and keeps the fold state by outline path.
- **Keys.** Every new command is in `en-ext`'s tables for all three presets ("—" allowed). The Edit and File menus take their labels from `key_label`. `no_conflicts`, `no_shadowing` and `no_prefix_clash` pass in every preset.
- **Headless tests** use `#[gpui_kit::test]` and assert on text, offsets, rows, file bytes and echo text, never on font metrics. Every conflict, lock and atomic-write test uses a tempdir.
- Every task: test first (Expected: FAIL), implement, `tools/gate.sh` (Expected: `gate: passed`), commit. Task 20 runs `tools/gate.sh --full`.

## Review Focus

For the one Opus review of the branch (Task 20). Most likely to bite first.

1. **Nothing writes without the check.** Every write path goes through `org_store::save`: save, autosave, close, blur, quit, keep mine, save anyway. The re-read and the rename happen in one call. A clean buffer writes nothing.
   → Task 1 `save_detects_conflict`, `no_temp_left`; Task 14a `unedited_save_touches_nothing`; Task 17b `clean_buffer_close_blur_quit_write_nothing`; Task 8b `timing_leaves_file_untouched`; the gate grep.
2. **An edit made in Emacs is never lost.** If the buffer is dirty and the disk changed, that is a conflict, never a reload and never an overwrite. A second external change after the conflict makes "keep mine" conflict again.
   → Task 15a-2 `dirty_tab_conflicts_instead_of_reloading`, `conflict_pause_keeps_its_version`; Task 15b `keep_mine_overwrites_observed_version_only`.
3. **Edits typed during a save are not marked saved,** and the disk holds the snapshot. → Task 14a `edits_during_save_stay_dirty`. A settings change re-parses a dirty buffer without marking it saved → Task 19b `defaults_change_keeps_dirty_buffer`.
4. **The incremental reparse equals a full parse** after any edit sequence, including headings that appear or vanish, `#+TODO` edits, blocks opened mid-section, CRLF and BOM files.
   → Task 3 `oracle_random_edits`; Task 4a `lines_oracle_random_edits`; Task 4b `view_oracle_random_edits`; long runs in `--full`.
5. **Byte fidelity.** CRLF and BOM survive typing, Enter, paste, select-all-and-delete, and undo-all.
   → Task 8b `crlf_enter_and_paste`, `bom_never_moves`; Task 10a `select_all_delete_keeps_bom`; Task 11 `undo_all_restores_bytes`; Task 1 `save_round_trip_identical_bytes`.
6. **Org-exact TODO writes.** The output equals what Emacs 30.2's Org writes: padding, `CLOSED:` before `SCHEDULED:`, CLOSED removed together with its empty line, LOGBOOK reuse and creation, reversed order, notes. The goldens are only as good as the driver: check its `this-command`/`last-command` binding, the `org-add-log-note` call for `!` logs, and that every `!`/`@` case's `.after.org` holds its entry. → Task 6b-1 `goldens_match_emacs_closed`, Task 6b-2 `goldens_match_emacs`.
7. **Invisible edits.** Typing next to a fold reveals and aborts, a region kill across folds takes the hidden bytes, and undo shows its place.
   → Task 8a `typing_at_folded_heading_end_reveals_and_aborts`; Task 12 `kill_region_across_fold_takes_hidden_bytes`; Task 11 `undo_reveals_folded_edit`.
8. **Keys per preset.** Windows Cut, Copy and Paste work, the narrow keys moved, and nothing is shadowed and no prefix clashes. The Edit menu shows keys. Editor keys pressed in the find bar never edit the document. → Task 7 `windows_has_no_ctrl_x_or_ctrl_c_prefix`, `edit_menu_labels_per_preset`; Task 13b `find_bar_keys_never_edit`.
9. **Locks.** A dangling `.#` symlink is detected, the app leaves it untouched, and "Save anyway" still checks the hash. → Task 2 `lock_symlink_detected`; Task 16 `lock_untouched_by_app`, `save_anyway_still_checks_hash`.
10. **Typing budget.** → Task 8a's six budgets; Task 20's Windows `typing` figure.

---

## Shared interfaces

### `org-store` (Tasks 1–2; no GPUI)

```rust
// crates/org-store/src/lib.rs
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Disk { pub len: u64, pub mtime: Option<std::time::SystemTime>, pub hash: [u8; 32] }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum Expect { File(Disk), Absent }      // what the buffer believes is on disk
#[derive(Debug, Clone, PartialEq, Eq)] pub struct Loaded { pub text: String, pub lossy: bool, pub disk: Disk }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum OnDisk { Same, Changed(Loaded), Missing }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct EmacsLock { pub lock_path: PathBuf, pub owner: Option<String> }  // owner "user@host.pid"
#[derive(Debug, Clone, PartialEq, Eq)] pub enum SaveError { Lossy, Protected(String), Locked(EmacsLock), Conflict(OnDisk), Io(String) }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum External { Ignore, Reload(Loaded), Conflict(OnDisk) }
pub struct SaveRequest<'a> { pub path: &'a Path, pub text: &'a str, pub expect: &'a Expect, pub lossy: bool, pub ignore_lock: bool }

pub fn hash(bytes: &[u8]) -> [u8; 32];                                  // blake3
pub fn load(path: &Path) -> std::io::Result<Loaded>;                    // bytes; from_utf8, else from_utf8_lossy + lossy
pub fn verify(path: &Path, known: &Expect) -> std::io::Result<OnDisk>;  // always reads and hashes
pub fn quick_check(path: &Path, known: &Expect) -> std::io::Result<OnDisk>; // stat; reads only if len or mtime moved
pub fn emacs_lock(path: &Path) -> Option<EmacsLock>;                    // Task 2
pub fn decide(on_disk: OnDisk, dirty: bool) -> External;                // Task 2
pub fn save(req: &SaveRequest) -> Result<Disk, SaveError>;
// crates/org-store/src/atomic.rs — the only file that writes a user file
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()>;
```

`save` does these steps in order, synchronously:

1. If `lossy`, return `Lossy`.
2. If `EMACSNEXT_WRITE_GUARD` is `"1"` and `check_not_protected(path, &[])` refuses, return `Protected`.
3. Unless `ignore_lock`, if `emacs_lock(path)` finds a lock, return `Locked`.
4. Call `verify(path, expect)`. Anything but `Same` returns `Conflict(that)`.
5. Call `write_atomic(path, text.as_bytes())`.
6. Return the new `Disk`: the hash of the bytes written, with `len` and `mtime` from a fresh stat.

For `Expect::Absent`, a missing file is `Same` and an existing one is `Changed`.

`decide` (ported from ezwrite's `decide_conflict`):

| `on_disk` | `dirty` | result |
|---|---|---|
| `Same` | any | `Ignore` (this is how our own write's watcher echo is ignored) |
| `Changed(l)` | false | `Reload(l)` |
| `Changed(l)` | true | `Conflict(Changed(l))` |
| `Missing` | any | `Conflict(Missing)` (a clean buffer is not permission to drop the document) |

### org-core editing (Task 3)

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reparse {
    pub old: Range<usize>,    // the re-scanned byte region in the old text
    pub new_len: usize,       // its length in the new text
    pub heads: Range<usize>,  // headline indices replaced
    pub new_heads: usize,     // how many replaced them
    pub full: bool,           // whole document re-parsed: callers rebuild everything
}
impl Document { pub fn edit(&mut self, splices: &[Splice], defaults: &Defaults) -> Reparse; }
pub fn scan_headlines(text: &str, settings: &FileSettings, range: Range<usize>) -> Vec<Headline>; // unlinked, absolute offsets
pub fn link_outline(headlines: &mut [Headline], text_len: usize);  // parent, children, siblings, subtree ends
```

`parse_outline` becomes `scan_headlines(whole) + link_outline` plus the preamble and file drawer. Its output must not change, and every plan 1 test stays green.

### org-core TODO (Tasks 5, 6a, 6b-2)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum LogWhat { None, Time, Note }   // none, '!', '@'
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum SeqKind { Sequence, Type }     // #+TODO/#+SEQ_TODO, #+TYP_TODO
#[derive(Debug, Clone, PartialEq, Eq)] pub struct TodoKeyword { pub name: String, pub key: Option<char>, pub enter: LogWhat, pub exit: LogWhat }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct TodoSeq { pub active: Vec<String>, pub done: Vec<String>, pub kind: SeqKind, pub keywords: Vec<TodoKeyword> } // keywords: active then done
impl TodoSeq { pub fn new(active: &[&str], done: &[&str]) -> TodoSeq; }  // Sequence, no keys, no logging
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum LogDone { None, Time, Note }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct LogSettings { pub done: LogDone, pub into_drawer: bool, pub reversed: bool } // Default: None, false, true (Org's)
pub struct Defaults { pub todo: Vec<TodoSeq>, pub log: LogSettings }            // Default: TODO | DONE, LogSettings::default()
// FileSettings gains `pub log: LogSettings`
impl FileSettings {
    pub fn keyword(&self, w: &str) -> Option<&TodoKeyword>;
    pub fn flat_keywords(&self) -> Vec<&str>;      // all sequences in order (Org's org-todo-keywords-1)
    pub fn has_fast_keys(&self) -> bool;
    pub fn logs_states(&self) -> bool;             // some keyword has enter or exit != None
}
pub fn parse_todo_spec(value: &str, kind: SeqKind) -> Result<TodoSeq, String>;      // Task 5
pub fn set_todo_line(doc: &Document, value: &str) -> Result<OpResult, OpError>;    // Task 5; OpError::InvalidTodoSpec added

#[derive(Debug, Clone, PartialEq, Eq)] pub enum TodoHow { Cycle { repeated: bool }, Right, Left, NextSet, PrevSet, To(Option<String>) }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Stamp { pub year: i32, pub month: u8, pub day: u8, pub weekday: u8, pub hour: u8, pub minute: u8 } // weekday 0 = Monday
impl Stamp { pub fn inactive(&self) -> String; }                                    // "[2026-11-19 Thu 14:03]", English day names
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Closed { Keep, Add, Remove }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum LogEntry { State, Done }      // "State …" line, "CLOSING NOTE …" line
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct LogPlan { pub closed: Closed, pub entry: Option<(LogEntry, LogWhat)> }
pub fn next_todo(doc: &Document, idx: usize, how: &TodoHow) -> Result<Option<String>, OpError>; // Task 6a
pub fn log_plan(doc: &Document, idx: usize, to: Option<&str>, how: &TodoHow) -> LogPlan;        // Task 6a
pub fn has_repeater(doc: &Document, idx: usize) -> bool;                                        // Task 6a
pub fn set_todo(doc: &Document, idx: usize, to: Option<&str>, how: &TodoHow, now: &Stamp, note: Option<&str>) -> Result<OpResult, OpError>; // 6a keyword + CLOSED, 6b-2 log entry
```

### org-view (Tasks 4a, 4b, 8a, 15a-1)

```rust
#[derive(Debug, Clone, PartialEq, Eq)] pub struct LinesChange { pub old: Range<usize>, pub new_len: usize } // line indices
impl Lines  { pub fn apply(&mut self, doc: &Document, r: &Reparse) -> LinesChange; }
impl View   { pub fn apply_edit(&mut self, doc: &Document, lines: &Lines, r: &Reparse, lc: &LinesChange) -> RowsChange;
              pub fn is_hidden(&self, lines: &Lines, offset: usize) -> bool;                  // Task 8a
              pub fn narrow_root(&self) -> Option<usize>; }                                  // Task 4b
impl Styler { pub fn apply_edit(&mut self, lc: &LinesChange, full: bool); }
pub fn carry_folds(old: &Document, old_view: &View, new: &Document, new_lines: &Lines) -> InitialFold; // Task 15a-1; by outline path
pub fn carry_point(old: &Document, point: usize, new: &Document) -> usize;                            // Task 15a-1; by outline path + offset in heading
```

### en-editor (Tasks 8a–13a)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum EditKind { Typing, DeleteBack, DeleteForward, Kill, Yank, Compose, Op, Undo, Redo }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum MarkKind { Command, Shift }   // Task 10a
// EditorEvent gains: Edited { version: u64 }, Message(String), Todo { heading: usize, how: org_core::TodoHow } (Task 18a)
impl OrgEditor {
    pub fn apply(&mut self, splices: Vec<Splice>, caret: usize, kind: EditKind, cx: &mut Context<Self>) -> bool; // false if refused
    pub fn insert_at_point(&mut self, text: &str, cx: &mut Context<Self>) -> bool;  // typing: guard, delete-selection, newline style
    pub fn set_read_only(&mut self, on: bool, cx: &mut Context<Self>); pub fn read_only(&self) -> bool;
    pub fn text(&self) -> &str; pub fn version(&self) -> u64;
    pub fn replace_document(&mut self, doc: Document, initial: InitialFold, point: usize, narrow: Option<usize>, cx: &mut Context<Self>); // reload only; clears undo and marks saved (Task 11)
    pub fn defaults(&self) -> &Defaults;                                                                  // Task 8a; passed to Document::edit
    pub fn set_defaults(&mut self, d: Defaults, cx: &mut Context<Self>); // Task 19b: re-parse the same text; keeps text, point, undo, saved id; folds by carry_folds
    pub fn selection(&self) -> Option<Range<usize>>; pub fn mark(&self) -> Option<(usize, MarkKind)>;     // Task 10a
    pub fn undo(&mut self, cx: &mut Context<Self>); pub fn redo(&mut self, cx: &mut Context<Self>);       // Task 11
    pub fn can_undo(&self) -> bool; pub fn can_redo(&self) -> bool; pub fn clear_undo(&mut self);
    pub fn state_id(&self) -> u64; pub fn mark_saved(&mut self, id: u64, cx: &mut Context<Self>); pub fn is_dirty(&self) -> bool;
    pub fn composing(&self) -> bool;                                                                      // Task 9
    pub fn kill_ring(&self) -> &KillRing;                                                                 // Task 12
    pub fn find_begin(&mut self, forward: bool, cx: &mut Context<Self>);                                 // Task 13a
    pub fn find_update(&mut self, query: &str, cx: &mut Context<Self>) -> FindStatus;
    pub fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) -> FindStatus;
    pub fn find_end(&mut self, accept: bool, cx: &mut Context<Self>);
}
#[derive(Debug, Clone, PartialEq, Eq)] pub struct FindStatus { pub current: Option<usize>, pub total: usize, pub wrapped: bool, pub failing: bool } // current is 1-based
```

### en-app saving (Tasks 14a–17b)

```rust
// crates/en-app/src/saving.rs
#[derive(Debug, Clone, PartialEq, Eq)] pub enum Why { Command, Autosave, Close, Blur, Quit, KeepMine, SaveAnyway }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum Pause { Conflict(org_store::OnDisk), Locked }
#[derive(Debug, Clone, PartialEq, Eq)] pub enum SaveResult { Saved, Clean, Paused, Refused(String), Failed(String) }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct FileState { pub expect: Expect, pub lossy: bool, pub pause: Option<Pause>, pub lock: Option<EmacsLock>, pub saving: bool, pub again: Option<Why> }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct FileAction { pub label: &'static str, pub command: &'static str }
#[derive(Debug, Clone, PartialEq, Eq)] pub struct FileBar { pub text: String, pub actions: Vec<FileAction> }
impl Workspace {
    pub fn save_file(&mut self, path: &Path, why: Why, cx: &mut Context<Self>) -> Task<SaveResult>;   // Task 14a
    pub fn file_state(&self, path: &Path) -> Option<&FileState>;                                      // Task 14a
    pub fn check_file(&mut self, path: &Path, cx: &mut Context<Self>) -> Task<()>;                    // Task 15a-2
    pub fn file_bar(&self, cx: &App) -> Option<FileBar>;                                              // active tab; Tasks 15b, 16
    pub fn set_clock(&mut self, f: Rc<dyn Fn() -> org_core::Stamp>);                                  // Task 18a (tests)
}
pub const AUTOSAVE_MS: u64 = 2000; pub const LOCK_POLL_MS: u64 = 2000;
// crates/org-index (Task 14b): org_index::file_entry (exists) is computed off the UI thread, then
impl Index { pub fn set_entry(&mut self, e: FileEntry); }   // replaces e.rel_path's entry, drops it from skipped, rebuilds ids
// (the existing `Index::update_file(&mut self, rel)` re-reads the disk and stays as it is)
```

### Messages (exact text)

| When | Echo / bar text |
|---|---|
| saved by command | `Wrote <name>` (autosave is silent) |
| save of a clean buffer | `(No changes need to be saved)` |
| lossy tab save | `<name> is not UTF-8 and is read-only; not saved` |
| I/O failure | `Could not save <name>: <error>` |
| read-only edit | `Buffer is read-only` |
| invisible edit | `Folded text revealed; repeat the edit to apply it` |
| silent reload | `Reloaded <name> from disk` |
| conflict bar | `<name> changed on disk since it was opened here.` — Keep mine · Take theirs · Show both |
| deleted bar | `<name> was deleted or moved on disk.` — Keep mine · Close tab |
| lock bar | `<name> is being edited in Emacs (<owner>). Saving waits until Emacs is done with it.` — Save anyway (without an owner: `… in Emacs. Saving …`) |
| show-both tab title | `<name> (on disk)` |
| repeater | `This entry repeats; repeaters are not applied yet (the date did not move)` |
| key set switch | `Keyword-Set <i>/<n>: <keywords of the set, space separated>` (Org's wording) |
| mark | `Mark set`, `Mark deactivated`, `Quit` (`C-g`), `The mark is not active` (cut/copy with no region) |
| yank-pop | `Previous command was not a yank` |

### The key tables (Task 7; "—" = no row in that preset; several keys = several rows, the first is the label)

**New editor commands (context `OrgEditor`, `in_mx: true`, `enabled: HasTab` for the menu ones, else `Always`):**

| id | name | Emacs | Windows | macOS | menu |
|---|---|---|---|---|---|
| `editor::newline` | `newline` | `enter` | `enter` | `enter` | — |
| `editor::delete_backward` | `delete-backward-char` | `backspace` | `backspace`, `shift-backspace` | `backspace` | — |
| `editor::delete_forward` | `delete-char` | `delete`, `ctrl-d` | `delete` | `delete`, `ctrl-d` | — |
| `editor::open_line` | `open-line` | `ctrl-o` | — | — | — |
| `editor::kill_line` | `kill-line` | `ctrl-k` | — | `ctrl-k` | — |
| `editor::kill_word` | `kill-word` | `alt-d` | `ctrl-delete` | `alt-delete` | — |
| `editor::backward_kill_word` | `backward-kill-word` | `alt-backspace`, `ctrl-backspace` | `ctrl-backspace` | `alt-backspace` | — |
| `editor::word_left` | `backward-word` | `alt-b`, `ctrl-left` | `ctrl-left` | `alt-left` | — |
| `editor::word_right` | `forward-word` | `alt-f`, `ctrl-right` | `ctrl-right` | `alt-right` | — |
| `editor::set_mark` | `set-mark-command` | `ctrl-space` | — | — | — |
| `editor::exchange_point_and_mark` | `exchange-point-and-mark` | `ctrl-x ctrl-x` | — | — | — |
| `editor::keyboard_quit` | `keyboard-quit` | `ctrl-g` | — | — | — |
| `editor::select_left` | `select-backward-char` | — | `shift-left` | `shift-left` | — |
| `editor::select_right` | `select-forward-char` | — | `shift-right` | `shift-right` | — |
| `editor::select_up` | `select-previous-line` | `shift-up` | `shift-up` | `shift-up` | — |
| `editor::select_down` | `select-next-line` | `shift-down` | `shift-down` | `shift-down` | — |
| `editor::select_line_start` | `select-beginning-of-line` | `shift-home` | `shift-home` | `shift-home`, `cmd-shift-left` | — |
| `editor::select_line_end` | `select-end-of-line` | `shift-end` | `shift-end` | `shift-end`, `cmd-shift-right` | — |
| `editor::select_word_left` | `select-backward-word` | `alt-shift-b` | `ctrl-shift-left` | `alt-shift-left` | — |
| `editor::select_word_right` | `select-forward-word` | `alt-shift-f` | `ctrl-shift-right` | `alt-shift-right` | — |
| `editor::select_doc_start` | `select-beginning-of-buffer` | `ctrl-shift-home` | `ctrl-shift-home` | `cmd-shift-up` | — |
| `editor::select_doc_end` | `select-end-of-buffer` | `ctrl-shift-end` | `ctrl-shift-end` | `cmd-shift-down` | — |
| `editor::shift_left` | `org-shiftleft` | `shift-left` | — | — | — |
| `editor::shift_right` | `org-shiftright` | `shift-right` | — | — | — |
| `editor::shift_control_left` | `org-shiftcontrolleft` | `ctrl-shift-left` | — | — | — |
| `editor::shift_control_right` | `org-shiftcontrolright` | `ctrl-shift-right` | — | — | — |
| `editor::todo` | `org-todo` | `ctrl-c ctrl-t` | `ctrl-shift-t` | `ctrl-c ctrl-t` | — |
| `editor::edit_todo_keywords` | `set-file-todo-keywords` | — | — | — | — |
| `editor::undo` | `undo` | `ctrl-/`, `ctrl-x u` | `ctrl-z` | `cmd-z` | Edit/10 `Undo` |
| `editor::redo` | `undo-redo` | `ctrl-?`, `ctrl-shift-/` | `ctrl-y`, `ctrl-shift-z` | `cmd-shift-z` | Edit/15 `Redo` |
| `editor::cut` | `kill-region` | `ctrl-w` | `ctrl-x`, `shift-delete` | `cmd-x` | Edit/20 `Cut` +sep |
| `editor::copy` | `kill-ring-save` | `alt-w` | `ctrl-c` | `cmd-c` | Edit/30 `Copy` |
| `editor::paste` | `yank` | `ctrl-y` | `ctrl-v` | `cmd-v` | Edit/40 `Paste` |
| `editor::yank_pop` | `yank-pop` | `alt-y` | — | — | — |
| `editor::select_all` | `mark-whole-buffer` | `ctrl-x h` | `ctrl-a` | `cmd-a` | Edit/50 `Select All` |
| `editor::find` | `isearch-forward` | `ctrl-s` | `ctrl-f` | `cmd-f` | Edit/55 `Find` +sep |
| `editor::find_backward` | `isearch-backward` | `ctrl-r` | — | — | — |

The `select_*`, `shift_*` and `shift_control_*` commands are `in_mx: false` except `org-shiftleft`, `org-shiftright`, `org-shiftcontrolleft` and `org-shiftcontrolright`. Those four are in M-x in every preset, which is how Windows and macOS reach them.

**Changed rows:**
- `editor::narrow_subtree`: Windows `ctrl-shift-n`; Emacs and macOS keep `ctrl-x n s`.
- `editor::widen`: Windows `ctrl-shift-w`; Emacs and macOS keep `ctrl-x n w`.
- `app::close_tab`: Emacs `ctrl-x k` only; menu File/30 with no separator.
- `app::open_file`: Emacs —.
- `mb::consult_line`: Windows — and macOS —; Emacs keeps `alt-g l`.

**Removed:** `app::undo`, `app::cut`, `app::copy`, `app::paste`, `app::select_all`. The `editor::` ids above replace them in the same menu places.

**New Workspace commands (context `Workspace`, `in_mx: true`, `enabled: HasTab`):**

| id | name | Emacs | Windows | macOS | menu |
|---|---|---|---|---|---|
| `app::save` | `save-buffer` | `alt-s`, `ctrl-x ctrl-s` | `ctrl-s` | `cmd-s` | File/25 `Save` +sep |
| `app::save_anyway` | `save-anyway` | — | — | — | — |
| `app::keep_mine` | `keep-mine` | — | — | — | — |
| `app::take_theirs` | `take-theirs` | — | — | — | — |
| `app::show_both` | `show-both` | — | — | — | — |

**Find bar (context `FindBar > Input`, `in_mx: false`)** — `find::next`: Emacs `ctrl-s` · Windows `enter`, `f3` · macOS `enter`, `cmd-g`. `find::prev`: Emacs `ctrl-r` · Windows `shift-enter`, `shift-f3` · macOS `shift-enter`, `cmd-shift-g`. `find::accept`: Emacs `enter`, `escape` · Windows `escape` · macOS `escape`. `find::cancel`: Emacs `ctrl-g` · Windows — · macOS —.

**TODO popup (context `TodoSelect`, `in_mx: false`, every preset):** `todo::clear` `space`; `todo::cancel` `escape`, `ctrl-g`.

Menus after Task 7:
- File: `Open File…` · `Open Folder…` · ─ `Save` · `Close Tab` · ─ `Settings` · ─ `Quit`.
- Edit: `Undo` · `Redo` · ─ `Cut` · `Copy` · `Paste` · `Select All` · ─ `Find` · `Find in Files`. `Find in Files` loses its separator.

---

## File map

| File | Role | Task |
|---|---|---|
| `crates/org-store/{Cargo.toml, src/lib.rs, src/atomic.rs, tests/store.rs, tests/lock.rs}` | the one door | 1, 2 |
| `.cargo/config.toml`, `tools/gate.sh`, `CLAUDE.md` | write guard, grep allow-list, writer list, plan 4 rules | 1 |
| `crates/org-core/src/{scan.rs, document.rs, ops/edit.rs}`, `tests/edit.rs`, `tests/perf.rs` | incremental reparse | 3 |
| `crates/org-view/src/{lines.rs, display.rs}`, `tests/edit.rs` | incremental lines and styler | 4a |
| `crates/org-view/src/{fold.rs, rows.rs}`, `tests/edit.rs`, `tests/perf.rs` | incremental rows, view state | 4b |
| `crates/org-view/src/carry.rs`, `tests/carry.rs` | carrying folds and the point across a reload | 15a-1 |
| `crates/org-core/src/settings.rs`, `src/ops/todo_line.rs`, `tests/todo_spec.rs` | keyword specs, logging options, `#+TODO` line | 5 |
| `crates/org-core/src/ops/{todo.rs, todo_log.rs, stamp.rs}`, `tests/todo.rs`, `tests/golden/todo/*`, `tools/org-golden.{sh,el}`, `.gitattributes` | TODO state, CLOSED, goldens, log entries | 6a, 6b-1, 6b-2 |
| `crates/en-ext/src/lib.rs`, `tests/keys.rs`; `crates/en-editor/src/actions.rs`; `crates/en-app/src/commands.rs`; tests listed in Task 7 | key tables, actions, menus | 7 |
| `crates/en-editor/src/{editor.rs, edit.rs, input.rs, ime.rs, select.rs, undo.rs, kill.rs, find.rs, row.rs, theme.rs}` | the editor | 8a–13a, 19b |
| `crates/en-editor/tests/{edit.rs, input.rs, ime.rs, select.rs, undo.rs, kill.rs, find.rs, perf.rs}` | editor tests | 8a–13a |
| `crates/en-app/src/{find_bar.rs, saving.rs, file_bar.rs, todo_select.rs, todo_ui.rs, timing.rs, workspace.rs, open.rs, settings.rs, settings_page.rs, theme.rs, tab_strip.rs}` | app wiring | 8b, 13b–19b |
| `crates/org-index/src/scan.rs` (`Index::set_entry`) | index refresh after save | 14b |
| `crates/en-app/tests/{find_bar.rs, save.rs, save_refresh.rs, external.rs, conflict.rs, lock.rs, autosave.rs, close_quit.rs, todo.rs, todo_select.rs, todo_faces.rs, todo_keywords.rs}` | app tests | 13b–19b |
| `docs/perf.md` | timings | 20 |

---

## Part A — files and text core (no GPUI)

### Task 1: org-store — load, the one write door, hash-checked save

**Files:**
- Create: `crates/org-store/Cargo.toml` (`publish = false`; deps `blake3 = "1"`, `org-index = { path = "../org-index" }`; dev `tempfile = "3"`), `crates/org-store/src/lib.rs`, `crates/org-store/src/atomic.rs`, `crates/org-store/tests/store.rs`, `.cargo/config.toml` (`[env] EMACSNEXT_WRITE_GUARD = "1"`)
- Modify:
  - `tools/gate.sh`: export `EMACSNEXT_WRITE_GUARD=1`, and add `grep -v "^crates/org-store/src/atomic.rs"` to the fs-write grep. No other file is added. The grep's pattern also gains `symlink\(|persist\(|set_permissions`, so a fake Emacs lock, a `tempfile` persist or a mode change outside the door is caught too (the two existing `symlink(` lines in `org-index/tests/index.rs` already end `// gate: allowed`; test lines that make lock symlinks or set modes get the same marker).
  - `CLAUDE.md`: the writer list names `crates/org-store/src/atomic.rs` (user files, only through `org_store::save`). Add a "Plan 4 (editing) rules" section, one line per Global Constraint above.
  - `crates/en-app/src/open.rs`: `read_document` reads through `org_store::load`, and `Opened` gains `disk: org_store::Disk`.
  - `crates/en-app/Cargo.toml`: depends on `org-store`.

**Interfaces:**
- Consumes: `org_index::protect::check_not_protected`.
- Produces: everything in the `org-store` block except `emacs_lock` and `decide` (Task 2). `save` skips its step 3 until Task 2. `write_atomic` is ported from `~/gitrepos/ezwrite/.worktrees/native-windows/native/crates/ezw-core/src/store/atomic.rs` (ezwrite's worktree named in the spec; read it, it is ours to port): canonicalize, temp file in the same directory, `sync_all`, Unix mode copied, rename, best-effort fsync of the directory, temp removed on failure. Only the temp name changes, to `.<name>.<pid>-<n>.emacsnext-tmp`.

- [ ] **Step 1: Write the failing tests** (`tests/store.rs`; every file is in a `tempfile::TempDir`, every writing line ends `// gate: allowed`):
  - `load_reads_bytes_and_hash`: write `"* A\r\nx\r\n"` and load it. `text` is the same, `lossy` is false, `disk.hash == hash(bytes)` and `disk.len == 9`.
  - `load_lossy_marks_non_utf8`: bytes `b"* A\n\xff\n"` give `lossy == true` and `text == "* A\n\u{FFFD}\n"`.
  - `save_round_trip_identical_bytes`: a BOM + CRLF text. Load, then `save` the same text with `Expect::File(disk)`. The bytes on disk equal the original, and the returned `Disk` equals a fresh `load(...).disk`.
  - `save_writes_new_text`: save `"* B\n"` over the loaded file; the bytes are `"* B\n"`.
  - `save_detects_conflict`: load, then rewrite the file behind its back with `"* THEIRS\n"`, then save `"* MINE\n"`. The result is `Err(Conflict(Changed(l)))` with `l.text == "* THEIRS\n"`, and the disk still holds `"* THEIRS\n"`.
  - `save_detects_missing`: load, delete, save. The result is `Err(Conflict(Missing))` and no file exists.
  - `save_absent_creates`: `Expect::Absent` for a path that does not exist writes it. With `Expect::Absent` and an existing file the result is `Conflict(Changed(_))`.
  - `save_refuses_lossy`: `lossy: true` gives `Err(Lossy)`; the bytes and mtime are unchanged.
  - `no_temp_left`: after a successful save the directory holds only the file. The failure half is a crate-internal test in `atomic.rs` (`save` would stop at `verify` before any temp file exists, so it cannot test this): call `write_atomic` on a target that is a directory, so the rename fails. The result is `Err(_)`, and the directory listing has no `.emacsnext-tmp` entry.
  - `keeps_symlink_and_mode` (unix): saving through a symlink keeps the link and writes the real file; a 0600 file stays 0600.
  - `concurrent_saves_never_mix`: 8 threads write 200 KB of `a` or `b` straight through `write_atomic` (a crate-internal test in `atomic.rs`). The final bytes are all `a` or all `b`.
  - `guard_refuses_protected_paths`: first assert `std::env::var("EMACSNEXT_WRITE_GUARD").as_deref() == Ok("1")`. Then `save` to `~/org/.emacsnext-guard-test/x.org` and to `/mnt/c/Users/<user>/Documents/org/.emacsnext-guard-test/x.org` with `Expect::Absent`. Each returns `Err(Protected(_))`. The directories do not exist and the store creates none, so even a broken guard cannot write.
- [ ] **Step 2:** Run `cargo test -p org-store`. Expected: FAIL (crate missing).
- [ ] **Step 3:** Implement `lib.rs` and `atomic.rs` as in Shared interfaces.
  - `quick_check` compares `len` and `mtime` from `std::fs::metadata` and calls `verify` only when either moved.
  - For a missing file, `verify` and `quick_check` return `Ok(Missing)`; other I/O errors are `Err`.
  - Switch `en-app/src/open.rs` to `org_store::load`. Its behaviour and tests are unchanged.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. Also run `grep -rn "fs::rename\|File::create" crates --include=*.rs | grep -v "gate: allowed"`. Expected: only `org-index/src/cache.rs`, `en-app/src/app_data.rs` and `org-store/src/atomic.rs`.
- [ ] **Step 5:** Commit `feat(store): org-store — atomic write door and hash-checked save`.

### Task 2: org-store — Emacs locks, disk checks, external-change decisions

**Files:**
- Modify: `crates/org-store/src/lib.rs`
- Create: `crates/org-store/tests/lock.rs`

**Interfaces:**
- Consumes: Task 1.
- Produces: `emacs_lock`, `decide`, and step 3 of `save`.
  - `emacs_lock(p)` looks at `p.with_file_name(format!(".#{name}"))` through `symlink_metadata`, and when `canonicalize(p)` differs from `p`, at the same name next to the canonical path too.
  - `owner` comes from the symlink target (`read_link`) or, for a regular file, from its text (at most 256 bytes read). It is the part before the last `:` with whitespace trimmed, or `None` when that part is empty.

- [ ] **Step 1: Write the failing tests** (`tests/lock.rs`, tempdir):
  - `lock_symlink_detected` (unix): make a dangling symlink `.#a.org` → `"user@host.4242:1700000000"`. `emacs_lock(a.org)` is `Some` with `owner == Some("user@host.4242")`, even though `Path::new(".#a.org").exists()` is false.
  - `lock_file_detected`: a regular file `.#a.org` containing `"user@WIN.77:1"` gives owner `"user@WIN.77"`.
  - `no_lock`: an empty directory gives `None`. A `#a.org#` autosave file is not a lock.
  - `lock_next_to_truename` (unix): `link.org` is a symlink to `real/a.org`, and `real/.#a.org` exists. `emacs_lock(link.org)` is `Some`.
  - `lock_blocks_save`: with a lock present, `save` returns `Err(Locked(_))`, the file bytes are unchanged, and the lock still exists with the same target.
  - `ignore_lock_saves_through_check`: `ignore_lock: true` saves when the disk is unchanged. When the disk changed it returns `Err(Conflict(Changed(_)))`.
  - `lossy_beats_lock`: `lossy: true` with a lock gives `Err(Lossy)`.
  - `quick_check_uses_stat`: rewrite the file with same-length content, then put its mtime back with `File::set_modified`. `quick_check` returns `Same` and `verify` returns `Changed(_)`. This documents the shortcut: the focus check uses `quick_check`, and writes use `verify`.
  - `decide_table`: the four rows of the `decide` table, with a clean and a dirty buffer each.
- [ ] **Step 2:** Run `cargo test -p org-store --test lock`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(store): Emacs lock detection and external-change decisions`.

### Task 3: org-core — incremental reparse (`Document::edit`) and its oracle

**Files:**
- Modify: `crates/org-core/src/{scan.rs, document.rs}`, `crates/org-fixtures/src/lib.rs` (`random_edit`)
- Create: `crates/org-core/tests/edit.rs`
- Modify: `crates/org-core/tests/perf.rs`

**Interfaces:**
- Consumes: `apply_splices`'s sort and overlap rule. `Document::edit` asserts the same rule, with the same panics.
- Produces: `Reparse`, `Document::edit`, `scan_headlines`, `link_outline` (Shared interfaces).

The algorithm of `edit` (the parts the tests do not determine):

1. Let `lo` be the smallest splice `from` and `hi` the largest `to`, in the old text.
2. The region starts at the `line_start` of the last headline with `line_start <= lo`, or at 0 when `lo` is before the first headline.
3. The region ends at the `line_start` of the first headline that starts after the end of the line holding `hi` (its `next_line`), or at the old text's length.
4. Apply the splices to `self.text` in descending order with `String::replace_range`.
5. If any *touched* line starts with `#+` after spaces and tabs (in any case), re-run `file_settings`. The touched lines are those from the line start of `lo` to the line end of `hi` in the old text, and from the line start of `lo` to the line end of `hi + delta` in the new text. Checking the whole section instead would run the O(file) `file_settings` on every keystroke in any section that holds a `#+begin_src` (journal sections do). A line that is not touched keeps its content, so it cannot change the settings or the block state that `file_settings` reads. If the new `todo` differs, re-parse the whole document and return `full: true`. Otherwise keep the new settings (`self.settings = new`).
6. If the region touches bytes before the end of the first line, re-check `bom` and `crlf`. A change there is `full: true` too.
7. Re-scan the new region with `scan_headlines`, splice the headlines into `heads`, shift the later ones by the byte delta, and run `link_outline` over all of them (one linear pass). Recompute `preamble_end`, and also `file_properties` when the region starts at 0.

- [ ] **Step 1: Write the failing tests** (`tests/edit.rs`). Every test asserts `doc.outline == parse_outline(&doc.text, &doc.settings)` and `doc.settings == file_settings(&doc.text, &d)` after each edit, and then its own fields:
  - `typing_in_body_shifts_offsets`: `"* A\nbody\n* B\n"`, insert `"x"` at 5. `Reparse { old: 0..9, new_len: 10, heads: 0..1, new_heads: 1, full: false }`; headline 1's `line_start` is 10.
  - `typing_star_space_makes_heading`: insert `"* "` at the start of `body`. `new_heads == 2`.
  - `deleting_heading_line_merges`: delete `"* B\n"` from `"* A\nx\n* B\ny\n* C\n"`. Headline count 2.
  - `deep_child_becomes_sibling`: in `"* A\n*** deep\n** mid\n"` delete one `*` of `*** deep`. Now `deep` and `mid` are siblings (`next_sibling == Some(2)`).
  - `edit_in_preamble_rescans_file_drawer`: insert `":PROPERTIES:\n:ID: f1\n:END:\n"` at 0 of `"* A\n"`. `doc.id(None) == Some("f1")`.
  - `todo_line_edit_is_full`: `"#+TODO: A | B\n* A x\n"`; replace `A | B` with `X | Y`. `full == true`, and headline 0 has no keyword.
  - `title_line_edit_not_full`: edit inside `#+TITLE: one` gives `full == false` and `settings.title == Some("ones")`.
  - `crlf_first_line_change_is_full`: `"* A\n* B\n"`, insert `"\r"` at 3. `full == true` and `outline.crlf == true`.
  - `bom_file_edit`: `"\u{FEFF}* A\nx\n"`, insert at 7. `outline.bom == true` and the offsets match the full parse.
  - `several_splices_one_edit`: two splices in different sections (one insert, one removal) give `heads` covering both.
  - `oracle_random_edits`: a deterministic LCG (seed 7; no `rand` dependency) makes 200 edits on each of `org_fixtures::edge_cases()` and `journal(60_000, 3)`. The generator lives in `org-fixtures` (`pub fn random_edit(text: &str, state: &mut u64) -> (std::ops::Range<usize>, String)`, no new dependency), because Tasks 4a, 4b and 11 reuse it and a crate cannot import another crate's test file.
    - An edit is an insert at a random char boundary of one of `"x"`, `"\n"`, `"* "`, `"** h\n"`, `":PROPERTIES:\n:ID: q\n:END:\n"`, `"#+begin_src\n"`, `"#+end_src\n"`, `":LOGBOOK:\n"`, `":END:\n"`, `"#+TODO: T | D\n"` (CRLF files get `\r\n` versions), or a removal of 1–200 bytes on char boundaries.
    - The BOM is never touched.
    - After each edit, the incremental `Document` equals `Document::parse(text.clone(), &d)` on `text`, `settings` and `outline`.
  - `#[ignore] oracle_random_edits_long`: the same with 5,000 edits on `journal(400_000, 11)`.
- [ ] **Step 2:** Run `cargo test -p org-core --test edit`. Expected: FAIL.
- [ ] **Step 3:** Implement. Split `parse_outline` first (its output unchanged), then add `edit`.
- [ ] **Step 4:** Add the budgets to `tests/perf.rs` (`#[ignore]`, release, `journal(3_500_000, 7)`, median of 50 runs, each starting from the same text):
  - `edit_body_char_budget`: one char into a body line in the middle, < 2 ms.
  - `edit_enter_budget`: `"\n"` there, < 3 ms.
  - `edit_at_start_budget`: one char into the first body line of the file (the most later offsets to shift), < 4 ms.
  - `edit_new_heading_budget`: `"* "` at a body line start, < 4 ms.

  Run `cargo test --release -p org-core -- --ignored`. Expected: PASS. Write the medians into the commit message.
- [ ] **Step 5:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 6:** Commit `feat(core): incremental reparse with Document::edit`.

### Task 4a: org-view — incremental line table and styler

**Files:**
- Modify: `crates/org-view/src/{lines.rs, display.rs, lib.rs}`
- Create: `crates/org-view/tests/edit.rs`

**Interfaces:**
- Consumes: Task 3's `Reparse`, `Document::edit` and `org_fixtures::random_edit`.
- Produces: `LinesChange`, `Lines::apply` and `Styler::apply_edit` (Shared interfaces).

Rules:
- **`Lines::apply`** re-classifies the lines of the new region. Refactor `classify` into a range form that starts at a headline (or at the file start) and owns a section's state; `classify(doc)` becomes that form over the whole file, its output unchanged. `apply` then shifts the `start`/`end`/`next` offsets of later lines by the byte delta, and every headline index after `heads` (`owner`, `Heading`, `Planning`, `PropertiesBegin(Some)`) by `new_heads - heads.len()`. A `full` Reparse re-classifies everything. `LinesChange.old` is the old line range of the region, `new_len` its new line count.
- **`Styler::apply_edit`** drops the cached lines with index `>= lc.old.start` and the chunks ending at or after it. With `full` it clears everything, including the orgize config.

- [ ] **Step 1: Write the failing tests** (`tests/edit.rs`). Each edit goes `Document::edit` → `Lines::apply` and then asserts `lines == classify(&doc)`, plus:
  - `char_in_body_changes_one_line`: `"* A\nbody\n* B\n"`, insert `"x"` at 5. `LinesChange { old: 0..2, new_len: 2 }` (the region is `* A`'s section), and line 2 starts at 10.
  - `new_heading_line_is_heading`: typing `"* "` at the start of `body` makes line 1 `Heading(1)`, and the old `* B` line is `Heading(2)`.
  - `block_opened_mid_section`: typing `"#+begin_src\n"` into a body line classifies only that section's lines as block lines (an unclosed block is plain text, as before).
  - `lines_oracle_random_edits`: `random_edit`, 200 edits on `edge_cases()` and `journal(60_000, 3)`. `#[ignore] lines_oracle_random_edits_long`: 5,000 edits on `journal(400_000, 11)`.
  - `styler_restyles_after_edit`: style line 0, edit line 0's text; the next `Styler::line` returns the new text.
- [ ] **Step 2:** Run `cargo test -p org-view --test edit`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`; plan 2's `tests/lines.rs` unchanged and green.
- [ ] **Step 5:** Commit `feat(view): incremental line table and styler after an edit`.

### Task 4b: org-view — incremental rows and view state

**Files:**
- Modify: `crates/org-view/src/{fold.rs, rows.rs}`, `crates/org-view/tests/edit.rs`, `crates/org-view/tests/perf.rs`

**Interfaces:**
- Consumes: Task 4a's `Lines::apply` and `LinesChange`.
- Produces: `View::apply_edit` and `View::narrow_root` (Shared interfaces).

Rules:
- **`View::apply_edit` — locals.** Region headline `i < heads.len()` keeps its old local by position; extra new ones get `Local::Subtree`. Later locals shift with their headlines.
- **`View::apply_edit` — drawers.** Open drawers inside `lc.old` close, and later ones shift by the line delta.
- **`View::apply_edit` — narrowing.** A narrowed root before `heads` stays and one after shifts. A root inside the region stays while its position is `< new_heads`; otherwise the view widens. The narrow range is then recomputed from the root's new `subtree_range`.
- **`View::apply_edit` — repeat state.** `prev` is cleared.
- **`View::apply_edit` — rows.**
  - If `!full`, `new_heads == heads.len()` and the region's headline levels are unchanged, the rows of `lc.old` are rebuilt, the later rows' `line` shifts, and the `RowsChange` covers only those rows.
  - Otherwise the accessible rows are rebuilt, and the `RowsChange` is the span left after the common prefix and suffix (old rows compared with their shifted lines).

- [ ] **Step 1: Write the failing tests** (append to `tests/edit.rs`). Each edit goes `Document::edit` → `Lines::apply` → `View::apply_edit`, and then asserts `view.rows() == View::new(&doc, &lines, InitialFold::Remembered(view.remember())).rows()` (not narrowed), plus:
  - `char_in_body_rebuilds_one_row`: in SHOW ALL, `RowsChange == { old: 1..2, new_len: 1 }`.
  - `new_heading_is_shown`: typing `"* "` in a body line under an expanded heading gives a new row of kind `Line` for the new heading, and no row disappears.
  - `folded_heading_keeps_fold_after_title_edit`: fold `* B`, edit its title; `* B` is still `FoldedHeading`.
  - `open_drawer_shifts`: open the drawer under `* B`, then insert a line above `* B`. The drawer stays open.
  - `narrow_follows_root`: narrow to `* B`, insert a line inside it. `narrowed()` grows by the inserted length. Then delete the `* B` heading line: the view widens.
  - `full_reparse_keeps_locals`: a `#+TODO` edit (`full`) with the same headline count keeps every local.
  - `view_oracle_random_edits`: `random_edit`, 200 edits on `edge_cases()` and `journal(60_000, 3)`. Before each edit, `cycle_local` at a random heading. `#[ignore] view_oracle_random_edits_long`: 5,000 edits.
- [ ] **Step 2:** Run `cargo test -p org-view --test edit`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Add the budgets (`tests/perf.rs`, `#[ignore]`, release, `journal(3_500_000, 7)`, SHOW ALL, median of 20; each covers `edit` + `apply` + `apply_edit`):
  - `apply_body_char_budget`: < 3 ms.
  - `apply_enter_budget`: < 5 ms.
  - `apply_new_heading_budget`: the full rows rebuild path, < 10 ms.

  Run `cargo test --release -p org-view -- --ignored`. Expected: PASS.
- [ ] **Step 5:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 6:** Commit `feat(view): incremental rows and view state after an edit`.

### Task 5: org-core — TODO keyword specs, logging options, the `#+TODO` line op

**Files:**
- Modify: `crates/org-core/src/{settings.rs, ops/splice.rs, ops/mod.rs}`
- Create: `crates/org-core/src/ops/todo_line.rs`, `crates/org-core/tests/todo_spec.rs`

**Interfaces:**
- Consumes: plan 1's `file_settings`.
- Produces: `LogWhat`, `SeqKind`, `TodoKeyword`, `TodoSeq { …, kind, keywords }`, `TodoSeq::new`, `LogDone`, `LogSettings`, `Defaults.log`, `FileSettings.log`, the four `FileSettings` helpers, `parse_todo_spec`, `set_todo_line`, and `OpError::InvalidTodoSpec` (message `"Invalid TODO keywords"`). Update every `TodoSeq { active, done }` literal to `TodoSeq::new` (only `settings.rs` has them today).

Rules:
- **A word inside parentheses** is `[key][log]['/' log]`: `key` is one char other than `!`, `@` and `/`; `log` is `!` (Time) or `@` (Note). The forms are `T(t)`, `T(t!)`, `T(t@/!)`, `T(@/!)`, `T(/!)` and `T(!)`. The name is the part before `(`.
- **`|` and `kind`.** Plan 1's rules stay: `|` splits active from done, and with no `|` the last word is done. `kind` is `Type` for `#+TYP_TODO`.
- **`parse_todo_spec` errors** (the `Err` text is the UI message):
  - an empty spec: `no keywords`;
  - more than one `|`: `more than one |`;
  - a keyword used twice: `<KW> appears twice`;
  - a fast key used twice: `key <c> is used by <A> and <B>`;
  - a name containing `*`, `"` or whitespace: `bad keyword <w>`.
- **`#+STARTUP` words** set `log`, and the last one wins:
  - `logdone` → `done: Time`;
  - `lognotedone` → `done: Note`;
  - `nologdone` → `done: None`;
  - `logdrawer` / `nologdrawer` → `into_drawer`;
  - `logstatesreversed` / `nologstatesreversed` → `reversed`.

  `Defaults.log` is the starting value.
- **`set_todo_line(doc, value)`** first validates with `parse_todo_spec(value, Sequence)`.
  - If an existing `#+TODO:`, `#+SEQ_TODO:` or `#+TYP_TODO:` line exists outside blocks (the first one), its value is replaced: from after the colon and its spaces to the line end. The key's spelling and the line ending are kept.
  - Otherwise the op inserts `#+TODO: <value><nl>` after the leading run of `#+` keyword lines at the top of the file (after the BOM), or at the file start (after the BOM) when there is none.
  - The value is trimmed. The caret stays where it was, shifted by the insert.

- [ ] **Step 1: Write the failing tests** (`tests/todo_spec.rs`):
  - `fast_keys_and_log_specs_kept`: `#+TODO: TODO(t) WAIT(w@/!) | DONE(d!) CANCELED(c@)`.
    - `WAIT` has key `w`, enter `Note`, exit `Time`.
    - `DONE` has enter `Time`; `CANCELED` has enter `Note`; `TODO` logs nothing.
    - `active == ["TODO","WAIT"]`, `has_fast_keys()`, `logs_states()`.
  - `log_without_key`: `T(@/!)` has key `None`, enter Note, exit Time; `T(/!)` has enter None, exit Time.
  - `typ_todo_kind`: `#+TYP_TODO: Fred Sara | DONE` has `kind == Type`.
  - `flat_keywords_in_order`: two lines `#+TODO: A B | C` and `#+SEQ_TODO: D | E` give `["A","B","C","D","E"]`.
  - `startup_logging_words`: `#+STARTUP: logdone logdrawer nologstatesreversed` gives `LogSettings { done: Time, into_drawer: true, reversed: false }`; a later `#+STARTUP: lognotedone` gives `done: Note`.
  - `log_defaults_are_orgs`: a file with no STARTUP has `LogSettings { done: None, into_drawer: false, reversed: true }`.
  - `spec_errors`: `""`, `"A | B | C"`, `"A A | B"`, `"A(a) B(a) | C"` and `"A* | B"` each give the error text listed above.
  - `set_line_replaces_value_keeps_key_spelling`: `"#+seq_todo: A | B\r\n* A x\r\n"` with `"X(x) | Y"` gives `"#+seq_todo: X(x) | Y\r\n* A x\r\n"`.
  - `set_line_inserts_after_top_keywords`: `"#+TITLE: t\n#+STARTUP: overview\n* A\n"` with `"NEW | OLD"` gives `"#+TITLE: t\n#+STARTUP: overview\n#+TODO: NEW | OLD\n* A\n"`.
  - `set_line_inserts_after_bom`: `"\u{FEFF}* A\n"` gives `"\u{FEFF}#+TODO: A | B\n* A\n"`.
  - `set_line_crlf_insert`: a CRLF file gets `"#+TODO: A | B\r\n"`.
  - `set_line_ignores_blocks`: a `#+TODO:` inside `#+begin_example … #+end_example` is not edited, and a new line is inserted.
  - `set_line_refuses_invalid`: `"A | B | C"` gives `Err(OpError::InvalidTodoSpec)`.
  - `apply_then_reparse`: apply `set_todo_line`'s splices with `Document::edit`. `full == true`, and the new keywords parse on headings.
- [ ] **Step 2:** Run `cargo test -p org-core --test todo_spec`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`; plan 1's settings tests unchanged.
- [ ] **Step 5:** Commit `feat(core): TODO keyword specs, logging options and the #+TODO line op (#73)`.

### Task 6a: org-core — choosing the next TODO state; keyword and CLOSED rewrite

**Files:**
- Modify: `crates/org-core/src/ops/todo.rs`
- Create: `crates/org-core/src/ops/stamp.rs`, `crates/org-core/tests/todo.rs`

**Interfaces:**
- Consumes: Task 5.
- Produces: `TodoHow`, `Stamp`, `Closed`, `LogEntry`, `LogPlan`, `next_todo`, `log_plan`, `has_repeater`, and `set_todo` with the keyword and CLOSED parts. `entry` is computed but ignored until Task 6b-2. `cycle_todo` stays and becomes `next_todo(Cycle { repeated: false })` plus the keyword rewrite, so plan 1's tests keep passing.

**`next_todo`** (`flat` = `flat_keywords()`; `this` = the heading's keyword; `seq` = its sequence):

| how | `this` is None | `this` is Some |
|---|---|---|
| `Right` | `flat[0]` | the next in `flat`; None after the last |
| `Left` | the last of `flat` | None if `this == flat[0]`, else the previous |
| `NextSet` | the head of the 2nd sequence (the 1st when there is one) | the head of the sequence after `seq`, wrapping |
| `PrevSet` | the head of the last sequence | the head of the sequence before `seq`, wrapping |
| `Cycle{..}`, `Sequence` kind | the first keyword of the first sequence | None if `this` is `seq`'s last done word; else the next in `flat` |
| `Cycle{repeated:false}`, `Type` kind | as above | None if `this` is `seq`'s last done word or the last of `flat`; else `seq.done[0]` |
| `Cycle{repeated:true}`, `Type` kind | as above | None if `this` is `seq`'s last done word or the last of `flat`; else the next in `flat` |

The `Cycle` rows follow `org-todo`'s order (`org.el`, the `org-state` `cond`): the last done word of `this`'s own sequence gives None before any other rule, then the last word of `flat` gives None.
| `To(x)` | `x` (Err `InvalidTarget` if `x` is not a keyword) | same |

**`log_plan`** (Org's `org-todo`, read in `reference/org-mode/lisp/org.el`):
1. `logging` = `settings.logs_states() || settings.log.done != LogDone::None`.
2. If not `logging`, or `how` is `NextSet` or `PrevSet`, return `{ closed: Keep, entry: None }`.
3. `dolog` = `to`'s `enter`, else `this`'s `exit`.
4. `closed` is `Remove` when `to` is None, or when `to` is an active word and `this` is not an active word (it is done or None).
5. `closed` is `Add` when `to` is done, `this` is not done and `log.done != None`. If also `dolog == None` and `log.done == Note`, the entry is `(Done, Note)`.
6. If `to` is Some and `dolog != None`, the entry is `(State, dolog)`.

**CLOSED rewrite** (`Add` first removes an existing `CLOSED:`):
- With a planning line: insert `CLOSED: <ts>` at the line's indentation, then a space unless that is the line end.
- Without one: insert `<nl>CLOSED: <ts>` at the heading's `line_end`.
- Remove: delete from `CLOSED:` to the next `SCHEDULED:`/`DEADLINE:` keyword, or to the line end. If only spaces and tabs remain, delete the line together with the newline before it. Otherwise trim trailing spaces and tabs.

**Keyword rewrite** is plan 1's: only the keyword bytes change, and removal also takes the following spaces. `set_todo` returns one `OpResult`; the caret stays on the heading's `line_start`.

- [ ] **Step 1: Write the failing tests** (`tests/todo.rs`; `now` = `Stamp { 2026, 11, 19, weekday 3, 14, 3 }`):
  - `stamp_format`: `now.inactive() == "[2026-11-19 Thu 14:03]"`; all seven weekdays map to `Mon` … `Sun`.
  - `next_todo_table`: one assertion per row of the table, on a file with `#+TODO: A B | C` and `#+TODO: D | E F`, and on `#+TYP_TODO: Fred Sara | DONE`. Also `#+TYP_TODO: P | Q` followed by `#+TODO: R | S`: `Cycle { repeated: false }` and `Cycle { repeated: true }` on `Q` both give None (the last done word of its own sequence), not `Q` or `R`.
  - `logdone_adds_closed_line_after_heading`: `#+STARTUP: logdone`. `"* TODO x\nbody\n"` → DONE gives `"* DONE x\nCLOSED: [2026-11-19 Thu 14:03]\nbody\n"`.
  - `closed_goes_before_scheduled`: `"* TODO x\nSCHEDULED: <2026-11-20 Fri>\n"` gives `"* DONE x\nCLOSED: [2026-11-19 Thu 14:03] SCHEDULED: <2026-11-20 Fri>\n"`.
  - `done_to_todo_removes_closed_and_empty_line`: the reverse of the first case gives back `"* TODO x\nbody\n"`.
  - `done_to_todo_keeps_scheduled`: the reverse of the second gives `"* TODO x\nSCHEDULED: <2026-11-20 Fri>\n"`.
  - `no_logging_no_closed_changes`: with no STARTUP and no `!`/`@`, DONE → TODO keeps an existing `CLOSED:` line.
  - `nextset_never_logs`: `logdone`, `NextSet` from `A` to `D` with an existing `CLOSED:` line: only the keyword changes.
  - `crlf_planning`: a CRLF file gets `"\r\nCLOSED: …"`.
  - `heading_at_eof_without_newline`: `"* TODO x"` with `logdone` gives `"* DONE x\nCLOSED: [2026-11-19 Thu 14:03]"`.
  - `has_repeater_detects_cookie`: `SCHEDULED: <2026-11-20 Fri +1w>` gives true; no cookie gives false.
- [ ] **Step 2:** Run `cargo test -p org-core --test todo`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(core): TODO state choice and the keyword/CLOSED rewrite (#73)`.

### Task 6b-1: Emacs goldens for TODO changes (driver and cases)

**Files:**
- Create: `tools/org-golden.sh`, `tools/org-golden.el`, `crates/org-core/tests/golden/todo/<case>.{before.org,cmd,after.org}`, `.gitattributes`
- Modify: `crates/org-core/tests/todo.rs`

**Interfaces:**
- Consumes: Task 6a's `next_todo` and `set_todo`.
- Produces: the committed golden cases, `.gitattributes`, and the test helper `fn golden_cases() -> Vec<(String, String, String, String)>` (name, before, cmd, after) in `tests/todo.rs`, which Task 6b-2 reuses. Emacs runs only here, when the goldens are made; the gate never needs it.

- [ ] **Step 1: Write the golden driver.** Emacs 30.2 (`/usr/bin/emacs`, Org 9.7.11, native-comp) is installed on this machine; the architect ran a prototype of the steps below and they work.
  - `tools/org-golden.sh` runs, for each `crates/org-core/tests/golden/todo/*.before.org`, `HOME=$tmp XDG_CACHE_HOME=$tmp LC_ALL=C TZ=UTC timeout 60 /usr/bin/emacs --batch -Q -l org -l tools/org-golden.el <case> </dev/null`, with `tmp=$(mktemp -d)` removed at the end. It writes `*.after.org` next to the input. The temp `HOME` keeps native-comp trampolines out of `~/.emacs.d` (a symlink into the user's Emacs config). `</dev/null` and `timeout` turn any prompt into a failure instead of a hang.
  - Each `.cmd` is one line: `heading=<0-based index> how=<cycle|cycle-again|right|left|nextset|prevset|to:<KW>|to:> note=<text, - for abort, or empty>`. In the note, `\n` stands for a newline (`note_two_lines`).
  - `tools/org-golden.el` (written fresh; copy no Org code):
    - binds `create-lockfiles`, `make-backup-files` and `auto-save-default` to nil before visiting, so no `.#case.before.org`, `~` or `#…#` file lands in the repo (`-Q` leaves lock files on);
    - visits the input with `find-file` (the file's own `#+STARTUP` and `#+TODO` lines set the options);
    - pins only `current-time` to 2026-11-19 14:03 UTC with `cl-letf` on its `symbol-function` (`(encode-time (list 0 3 14 19 11 2026 nil nil t))`). `org-log-note-effective-time` is a variable that `org-add-log-setup` sets from the pinned time, so it needs no pin;
    - moves to the heading and, inside one `let` that binds `this-command` to `'org-todo`, `last-command` to `'org-todo` for `cycle-again` and to `'ignore` otherwise, and `org-use-fast-todo-selection` to nil, calls `org-todo` with the mapped argument: `cycle`/`cycle-again` → nil, `right` → `'right`, `left` → `'left`, `nextset` → `'nextset`, `prevset` → `'previousset` (Org's name; `'prevset` does nothing), `to:KW` → `"KW"`, `to:` → `""`. In batch both commands are nil, so without the binding every TYP_TODO cycle would take Org's "repeated" branch; and without the fast-selection binding a file with fast keys blocks on a key read;
    - still inside that `let` (because `org-add-log-note` does nothing unless `this-command` equals the one `org-todo` saw), when `org-log-setup` is non-nil calls `(org-add-log-note)`. For a `!` (time) log that stores the entry at once. For a note it leaves `*Org Note*` current: insert the note text at the end and call `(org-store-log-note)`, or for `-` call it inside `(let ((org-note-abort t)) …)`;
    - writes the visited buffer with `write-region` to the `.after.org` path (the buffer's coding system keeps CRLF and the BOM).
  - Add `.gitattributes` with `crates/org-core/tests/golden/** -text`, so git never converts the CRLF goldens.
- [ ] **Step 2: Write the cases and generate them.**
  - CLOSED-only cases (no log entry):
    - `closed_add` (`logdone`, TODO → DONE);
    - `closed_before_scheduled`;
    - `closed_remove_line` (DONE → TODO);
    - `closed_remove_keeps_scheduled`;
    - `closed_heading_at_eof`;
    - `nextset_no_log`;
    - `typ_todo_cycle` (`#+TYP_TODO: Fred Sara | DONE`, `cycle` on `Fred`) and `typ_todo_cycle_again` (the same with `cycle-again`).
  - Log-entry cases:
    - `state_padding` (TODO → DONE with `DONE(d!)`);
    - `long_keyword_no_padding` (`NEEDSPOLISH(n!)`);
    - `from_none` (none → `TODO(t!)`);
    - `after_planning_and_properties`;
    - `reversed_newest_first` (a second change on an entry with one state line);
    - `nologstatesreversed_appends`;
    - `logdrawer_creates`;
    - `logdrawer_reuses`;
    - `logdrawer_folded_body_after`;
    - `note_two_lines` (`WAIT(w@)` with note `call back\nmonday`);
    - `note_aborted` (`-`);
    - `closing_note` (`lognotedone`);
    - `blank_line_after_heading`;
    - `indented_existing_list` (a 4-space-indented `- State` line exists);
    - `crlf_logdrawer`.

  Write the CRLF and BOM inputs with `printf` (an editor tool may drop the `\r`) and check them with `xxd`. Run `tools/org-golden.sh`. Expected: one `.after.org` per case, and `git status --short` lists only the new files under `tests/golden/todo/`, `tools/` and `.gitattributes`. Read each output and check that it differs from the input only where the change is, that every case with a `!` or `@` keyword (and `closing_note`) holds its `- State` or `- CLOSING NOTE` line, and with `cmp`/`xxd` that the CRLF outputs are CRLF throughout. When the entry lands at the end of a file, Emacs leaves no final newline after it (seen in the prototype); that is the golden, not a driver bug.
- [ ] **Step 3: Write the test** `goldens_match_emacs_closed`. For each CLOSED-only case, parse `before`, resolve `how` with `next_todo`, and run `set_todo` with `Stamp{2026,11,19,3,14,3}`. `apply_splices` must equal `after` exactly. This puts Emacs's check on Task 6a's hand-written CLOSED rules.
- [ ] **Step 4:** Run `cargo test -p org-core --test todo`. Expected: PASS. If a case fails, Emacs wins: fix `todo.rs` and list each difference in the commit message.
- [ ] **Step 5:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 6:** Commit `test(core): Emacs 30.2 goldens for TODO changes; CLOSED rules checked against them (#73)`.

### Task 6b-2: org-core — state-change log entries, LOGBOOK, notes

**Files:**
- Create: `crates/org-core/src/ops/todo_log.rs`
- Modify: `crates/org-core/src/ops/todo.rs`, `crates/org-core/tests/todo.rs`

**Interfaces:**
- Consumes: Task 6a's `log_plan`; Task 6b-1's `golden_cases`.
- Produces: `set_todo` with the log entry. The entry and the CLOSED splice come back in one `OpResult`, so they are one undo step.

The entry's text:

| Entry | Text |
|---|---|
| `(State, _)` | `- State <s> from <S> <ts>`. `<s>` is `"<to>"` padded with spaces to 12 characters (with the quotes; no padding when longer), and `<S>` is the same for the old keyword, or 12 spaces when there was none. |
| `(Done, _)` | `- CLOSING NOTE <ts>` |

With a note:
- The entry line ends with ` \\` (space, two backslashes).
- Each note line follows on its own line, indented to the item body (the entry's indentation + 2).
- The note is trimmed first; an empty note gives no note lines and no ` \\`.
- `note: None` with a `Note` entry means the note was aborted. Nothing is logged then, as Org's `org-note-abort` does, while CLOSED still follows the plan.

The place of the entry (Org's `org-log-beginning`):
- **`into_drawer`.** Search the entry, from after the planning line and property drawer to the next headline, for a `:LOGBOOK:` drawer line.
  - Found: the entry is the first line inside it when `reversed`, or the line before its `:END:` otherwise.
  - Not found: insert `:LOGBOOK:<nl><entry><nl>:END:<nl>` right after the planning and properties.
- **Not `into_drawer`.** After the planning and properties, skip blank lines.
  - `reversed`: the entry goes before the first non-blank line, which is pushed down.
  - Not `reversed`: the entry goes after the run of existing `- State`/`- CLOSING NOTE`/`- Note taken` items there.
- **Indentation.** The entry takes the indentation of the existing state item it is placed next to. Otherwise it gets the drawer's indentation inside a LOGBOOK, else 0.
- **At the end of the file.** When the entry goes at EOF, Org inserts a newline before it if the point is not at a line start, and none after it, so such a file ends without a final newline.
- **Emacs wins.** Where the goldens differ from any of this, follow the goldens.

- [ ] **Step 1: Write the failing tests** (`tests/todo.rs`):
  - `goldens_match_emacs`: every case of `golden_cases()`, run as in 6b-1, with `note` `-` → `None` and anything else → `Some(text)`.
  - `state_entry_format`: unit checks of the entry text for `"DONE"`/`"TODO"`, for `"NEEDSPOLISH"`/`"WIP"`, and for none → `"TODO"` (`from` followed by 14 spaces, then `[`).
- [ ] **Step 2:** Run `cargo test -p org-core --test todo`. Expected: FAIL.
- [ ] **Step 3:** Implement. Where the goldens disagree with the rules above, change the code to match the goldens and list each difference in the commit message.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`. It does not need Emacs.
- [ ] **Step 5:** Commit `feat(core): Org-exact state logging, LOGBOOK and notes (#73)`.

## Part B — editing

### Task 7: en-ext — editing, saving, find and TODO keys in all three presets; menus

**Files:**
- Modify: `crates/en-ext/src/lib.rs`, `crates/en-ext/tests/keys.rs`; `crates/en-editor/src/actions.rs` (declare every new `editor::` action); `crates/en-app/src/commands.rs` (declare `app::save`, `app::save_anyway`, `app::keep_mine`, `app::take_theirs`, `app::show_both`, `find::{next,prev,accept,cancel}`, `todo::{clear,cancel}`; drop `app::undo`…`app::select_all`); `crates/en-app/src/workspace.rs` and `menu_bar.rs` where they name the removed `app::` edit ids.
- Update these tests, which press keys that this task moves:
  - `crates/en-app/tests/tabs.rs` (lines 107 and 205 press `ctrl-x k` instead of `ctrl-w`, and line 113's `ctrl-w ctrl-w` becomes `ctrl-x k ctrl-x k`);
  - `crates/en-app/tests/embark.rs:176` (the same);
  - `crates/en-app/tests/open_dialogs.rs` (lines 69, 86 and 100: the Emacs `ctrl-o` row is gone, so the tests use the Windows preset's `ctrl-o` or `run_command("app::open_file")`);
  - `crates/en-ext/tests/keys.rs` (`m_s_is_free` becomes `alt_s_is_save`: the Emacs `alt-s` row is `app::save`, and `meta_command(Emacs,"s") == Some("app::save")`; the old `starts_with("alt-s")` check would also trip on the new `alt-shift-b`/`alt-shift-f` rows);
  - `crates/en-app/tests/mb_commands.rs` (`consult_line_starts_at_point`'s Windows `ctrl-f` check becomes `M-x consult-line` in the Windows preset);
  - `crates/en-app/tests/menu_bar.rs` (`disabled_edit_items_do_nothing` becomes `edit_items_enabled_with_a_tab`).

**Interfaces:**
- Consumes: plan 3's registry.
- Produces: "The key tables" above, exactly. New contexts `FindBar > Input` and `TodoSelect` (constants in `en-ext`). `check_keys` already accepts `ctrl-?` and `ctrl-shift-/` (a single graphic char is a key); keep a test that says so.
  - `en_app::commands::bind_all` also binds the `FindBar > Input` and `TodoSelect` rows after `gpui_kit::init`, as it does the Minibuffer rows.
  - Placeholder handlers: the five `app::` commands call `message("<name> is not available yet")`, which Tasks 14a–16 replace. The `editor::`, `find::` and `todo::` actions have no handler until their task, so pressing them does nothing.

- [ ] **Step 1: Write the failing tests** (`en-ext/tests/keys.rs`):
  - Extend `every_binding_names_a_command`'s context list with `FindBar > Input` and `TodoSelect`.
  - `menus_follow_the_design`:
    - File labels `["Open File…","Open Folder…","Save","Close Tab","Settings","Quit"]`;
    - Edit labels `["Undo","Redo","Cut","Copy","Paste","Select All","Find","Find in Files"]`, every Edit item `When::HasTab` except `Find in Files` (`Always`);
    - separators before `Save`, `Settings`, `Quit`, `Cut` and `Find`.
  - `edit_menu_labels_per_preset`:
    - Emacs: `key_label` of `editor::undo`, `editor::cut`, `editor::copy`, `editor::paste`, `editor::select_all` and `app::save` is `C-/`, `C-w`, `M-w`, `C-y`, `C-x h`, `M-s`.
    - Windows: `Ctrl+Z`, `Ctrl+X`, `Ctrl+C`, `Ctrl+V`, `Ctrl+A`, `Ctrl+S`.
    - macOS: `⌘Z`, `⌘X`, `⌘C`, `⌘V`, `⌘A`, `⌘S`.
  - `windows_has_no_ctrl_x_or_ctrl_c_prefix`: no Windows row's keys start with `"ctrl-x "` or `"ctrl-c "`, and the Windows table has `ctrl-x` → `editor::cut` and `ctrl-c` → `editor::copy`.
  - `narrow_keys_per_preset`:
    - `key_label(Windows,"editor::narrow_subtree") == Some("Ctrl+Shift+N")`, and `editor::widen` is `Ctrl+Shift+W`;
    - Emacs `C-x n s`;
    - macOS `⌃X N S`.
  - `emacs_edit_keys`: the Emacs table has `ctrl-w` → `editor::cut`, `ctrl-o` → `editor::open_line`, `ctrl-x k` → `app::close_tab`, and no `ctrl-w` row for `app::close_tab`. `meta_command(Emacs,"w") == Some("editor::copy")` and `meta_command(Emacs,"y") == Some("editor::yank_pop")`.
  - `find_moved_from_consult_line`: the Windows `ctrl-f` row is `editor::find`, and `key_label(Windows,"mb::consult_line") == None`.
  - Update `emacs_keeps_plan2_keys`: remove the `("ctrl-w","app::close_tab")` and `("ctrl-o","app::open_file")` literals.
  - Update `windows_drops_emacs_motions`: Windows and macOS `OrgEditor` rows on `ctrl-f`, `ctrl-a` and `ctrl-v` (and `cmd-` keys) are only `editor::find`, `editor::select_all` and `editor::paste`; `ctrl-p`, `ctrl-n`, `ctrl-b`, `ctrl-e`, `alt-v`, `alt-<` and `alt->` have no Windows or macOS `OrgEditor` row.
  - `no_conflicts`, `no_shadowing` and `no_prefix_clash` stay as they are and must pass on the new tables.
- [ ] **Step 2:** In en-app's `tests/keys.rs`, `every_preset_row_loads` (plan 3) now covers the new rows. Add `new_contexts_bind`: building every `FindBar > Input` and `TodoSelect` row succeeds.
- [ ] **Step 3:** Run `cargo test -p en-ext -p en-app --test keys`. Expected: FAIL.
- [ ] **Step 4:** Implement the tables and the declarations; update the tests listed under Files.
- [ ] **Step 5:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 6:** Commit `feat(ext): editing, save, find and TODO keys for all presets; Windows narrow keys move off ctrl-x`.

### Task 8a: en-editor — the edit pipeline, read-only, invisible-edit guard, typing budgets

**Files:**
- Create: `crates/en-editor/src/edit.rs`, `crates/en-editor/tests/edit.rs`
- Modify: `crates/en-editor/src/editor.rs`, `crates/org-view/src/fold.rs` (`View::is_hidden`), `crates/en-editor/tests/perf.rs`, `crates/en-app/src/workspace.rs` (a lossy tab opens with `set_read_only(true)`)

**Interfaces:**
- Consumes: Tasks 3, 4a and 4b.
- Produces: `EditKind`, `OrgEditor::apply`, `insert_at_point`, `set_read_only`, `read_only`, `text`, `version`, `replace_document` (the undo clearing comes in Task 11), `defaults`, `EditorEvent::Edited` and `EditorEvent::Message`, and `View::is_hidden`.
  - `OrgEditor` gains a `defaults: Defaults` field (`Defaults::default()` until Task 19b sets it), passed to every `Document::edit`. `OrgEditor::new` keeps its signature.

`apply` steps:
1. If read-only, emit `Message("Buffer is read-only")` and return false.
2. `Document::edit`, then `Lines::apply`, `View::apply_edit`, `Styler::apply_edit` and `list.splice(rows_change)`. With `full`, also `list.reset`.
3. Set the point to `caret` through `clamp`.
4. Bump `version` and emit `Edited`.

`is_hidden(offset)` is true when the byte at `offset` is on a line that has no row, or is the newline that ends a row whose next line is hidden (a `FoldedHeading` or `FoldedDrawer` row).

The guard, in `insert_at_point` and in the delete actions from Task 8b: if `is_hidden(point)` or `is_hidden(point - 1)`, reveal both places, emit `Message("Folded text revealed; repeat the edit to apply it")` and edit nothing. `apply` itself has no guard; callers decide.

- [ ] **Step 1: Write the failing tests** (`tests/edit.rs`, headless, the plan 2 `open` harness):
  - `insert_at_point_types`: `"* A\nbody\n"`, point at 8 (the end of `body`), `insert_at_point("!")`. The text is `"* A\nbody!\n"`, the point is 9, `version() == 1`, and one `Edited` is emitted.
  - `rows_follow_edit`: insert `"\n* B"` at the end of `body`. `view().rows().len()` grows by one, and the drawn rows after the next frame include `"B"`.
  - `read_only_refuses`: `set_read_only(true)`, then `insert_at_point("x")` returns false, the text is unchanged and `Message("Buffer is read-only")` is emitted.
  - `typing_at_folded_heading_end_reveals_and_aborts`: `"* A\nbody\n* B\n"` with `* A` folded and the point at 3 (the end of `* A`). `insert_at_point("x")` returns false, the text is unchanged, `* A` is no longer folded (the `body` row is drawn), and the message text is as above. A second `insert_at_point("x")` inserts.
  - `typing_after_folded_subtree_reveals_and_aborts`: the point at the start of `* B` (the byte before is hidden) gives the same.
  - `apply_op_edits_hidden_bytes`: `apply` with a splice inside the folded body succeeds, the text changes, and `* A` stays folded.
  - `replace_document_resets`: `replace_document` with new text gives `text()` equal to it, and the rows are rebuilt.
- [ ] **Step 2:** Run `cargo test -p en-editor --test edit`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Add the budgets to `tests/perf.rs` (`#[ignore]`, release; each is `insert_at_point` plus the frame it causes, median of 20):
  - `typing_body_frame_budget`: `journal(3_500_000, 7)`, a body line in the middle, < 16 ms.
  - `typing_title_frame_budget`: a heading title, < 16 ms.
  - `enter_frame_budget`: `"\n"`, < 16 ms.
  - `typing_at_start_frame_budget`: the first body line, < 16 ms.
  - `big_section_typing_budget`: `big_section(655_000, 1)`, < 16 ms.
  - `long_line_typing_budget`: `long_line(80_000)`, typing inside the long line, < 16 ms.

  Each budget opens with `Startup::ShowAll` (in a folded file the guard would refuse and the figure would time a reveal), and asserts that `version()` rose by one on every insert, so it times typing.

  Run `cargo test --release -p en-editor -- --ignored`. Expected: PASS. Record the medians in the commit message.
- [ ] **Step 5:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 6:** Commit `feat(editor): one edit pipeline, read-only tabs, invisible-edit guard, typing budgets`.

### Task 8b: en-editor — text input, Enter/Backspace/Delete, line endings and BOM; timing

**Files:**
- Create: `crates/en-editor/src/input.rs`, `crates/en-editor/tests/input.rs`
- Modify: `crates/en-editor/src/editor.rs` (register the input handler in the paint closure of the existing `canvas` child: `window.handle_input(&self.focus, ElementInputHandler::new(bounds, cx.entity()), cx)`), `crates/en-app/src/timing.rs` (a `typing` figure), `crates/en-app/tests/timing.rs`

**Interfaces:**
- Consumes: Task 8a.
- Produces:
  - `impl EntityInputHandler for OrgEditor`. The window is the raw line holding the point: UTF-16 offsets count from that line's start.
    - `text_for_range`, `selected_text_range` (the point, or the selection clipped to the line, from Task 10a on), `replace_text_in_range` and `unmark_text` are real.
    - `marked_text_range`, `replace_and_mark_text_in_range`, `bounds_for_range` and `character_index_for_point` return `None` or do the plain replace until Task 9.
  - Handlers for `editor::newline` (`doc.newline()`, through `insert_at_point`), `editor::delete_backward` and `editor::delete_forward`. Each deletes one char, or a whole `"\r\n"`, never a byte of the BOM, and runs the guard.
  - `pub fn normalize_newlines(text: &str, nl: &str) -> String`, used by `insert_at_point`.
  - `clamp` also moves a point that falls between `\r` and `\n` back to the `\r`, and a point before the BOM to just after it.
  - The reference for the handler is `gpui-pre-0.3.11/examples/input.rs` (GPUI's own example; port its UTF-16 conversion).

- [ ] **Step 1: Write the failing tests** (`tests/input.rs`):
  - `simulate_input_reaches_editor`: focus the editor and `cx.simulate_input(win, "héllo")`. The text has `"héllo"` at the point and the point moved by 6 bytes.
  - `enter_backspace_delete_keys`: `simulate_keystrokes("enter")` splits the line; `backspace` joins it again; `delete` removes the next char. The text after the three keys is shown in each step.
  - `crlf_enter_and_paste`: a CRLF file. `enter` inserts `"\r\n"`, and `insert_at_point("a\nb\r\nc")` inserts `"a\r\nb\r\nc"`.
  - `backspace_takes_whole_crlf`: at the start of line 2 of a CRLF file, `backspace` removes 2 bytes.
  - `bom_never_moves`: `"\u{FEFF}* A\n"`. `set_point(0)` gives point 3; `backspace` at 3 changes nothing; `doc_start` then typing `"x"` gives `"\u{FEFF}x* A\n"`.
  - `utf16_window_is_the_line`: the line `"a😀b"` with the point at its end. `selected_text_range` is `4..4`, and `text_for_range(1..3)` is `"😀"`.
  - `delete_backward_respects_guard`: Task 8a's folded fixture; `backspace` at the start of `* B` reveals and aborts.
- [ ] **Step 2:** Run `cargo test -p en-editor --test input`. Expected: FAIL.
- [ ] **Step 3:** Implement. In `timing.rs`, after the caret figures, add `typing <ms> ms (median of 20)`: insert `"x"` at a body line in the middle of the file, then draw the frame with the existing `Window::draw` method, 20 times. The timing editor is built from the text already read, in SHOW ALL, with `path: None` and outside any Workspace, so nothing can ever save it (the user times real files such as the big journal with the Windows exe, which has no write guard). Assert that `version()` rose on each insert.
- [ ] **Step 4:** Add `timing_leaves_file_untouched` to `crates/en-app/tests/timing.rs`: after a timing run on a tempdir file, its bytes and mtime are unchanged. Run `tools/gate.sh`. Expected: `gate: passed`. Also run `cargo test -p en-app --test timing` (plan 2's timing test). Expected: PASS, with the new figure in its output line.
- [ ] **Step 5:** Commit `feat(editor): text input handler, Enter/Backspace/Delete, file line endings, BOM safety`.

### Task 9: en-editor — IME composition

**Files:**
- Create: `crates/en-editor/src/ime.rs`, `crates/en-editor/tests/ime.rs`
- Modify: `crates/en-editor/src/{input.rs, editor.rs, row.rs}` (row: an underline under the marked range)

**Interfaces:**
- Consumes: Task 8b.
- Produces: `marked_text_range`, `replace_and_mark_text_in_range`, `bounds_for_range` (from the caret's row: the drawn row's origin plus the shaped line's x for the range start; plan 2's `drawn_carets` already gives the caret box) and `character_index_for_point`. Also `OrgEditor::composing() -> bool`.
- Rules:
  - The marked text is inserted into the document as it is typed, with `EditKind::Compose`. Commit and cancel close it.
  - Task 11 makes a whole composition one undo step.
  - The invisible-edit guard runs only when a composition starts.
  - While `composing()` is true, `Edited` events carry the version but `save_file` does not autosave (Task 14a).

- [ ] **Step 1: Write the failing tests** (`tests/ime.rs`; call the handler methods through `editor.update_in`):
  - `compose_then_commit`: `replace_and_mark_text_in_range(None, "に", Some(1..1))`. The text has `"に"` at the point, `marked_text_range == Some(0..1)` (line-relative) and `composing()`. Then `replace_text_in_range(None, "日本")`: the text has `"日本"`, nothing is marked and `!composing()`.
  - `dead_key_compose`: mark `"´"`, then replace with `"é"`. The text has `"é"` once, with no `"´"` left.
  - `cancel_composition`: mark `"k"`, then `unmark_text` after `replace_and_mark_text_in_range(Some(marked), "", None)`. The text is back to the original.
  - `bounds_for_range_on_caret_row`: after a frame, `bounds_for_range(0..1)` is `Some(b)` with `b.origin.y == drawn_carets()[0].1.origin.y`.
  - `marked_text_is_underlined`: after a frame while composing, the drawn row reports an underline run over the marked display range. Add a `DrawnRow.underlines: Vec<Range<usize>>` test accessor.
- [ ] **Step 2:** Run `cargo test -p en-editor --test ime`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): IME composition with marked text`.

### Task 10a: en-editor — mark, keyboard selection, word motion, delete-selection

**Files:**
- Create: `crates/en-editor/src/select.rs`, `crates/en-editor/tests/select.rs`
- Modify: `crates/en-editor/src/editor.rs`

**Interfaces:**
- Consumes: Task 7's actions.
- Produces:
  - `MarkKind`, `selection()`, `mark()`.
  - Handlers for `set_mark`, `exchange_point_and_mark`, `keyboard_quit`, `select_all`, every `select_*`, `word_left`, `word_right`, and for `shift_left`, `shift_right`, `shift_control_left` and `shift_control_right` (their non-heading branch here: select by char or by word; Task 18a adds the heading branch).
  - Delete-selection in `insert_at_point` and in the delete actions.
- Rules:
  - `set_mark` sets a `Command` mark at the point (`Mark set`). Pressed again at the mark with the region active, it deactivates the region (`Mark deactivated`).
  - A shifted motion with no mark sets a `Shift` mark at the old point.
  - An unshifted motion clears a `Shift` mark and extends a `Command` one.
  - `keyboard_quit` clears the mark (`Quit`).
  - Any edit clears the mark.
  - `select_all` puts a `Shift` mark at the text start (after the BOM) and the point at the end.
  - Words are runs of `char::is_alphanumeric`. `word_right` skips non-word characters, then the word; `word_left` mirrors it.
  - Copying is Task 12; mouse selection and painting are Task 10b.

- [ ] **Step 1: Write the failing tests** (`tests/select.rs`, Emacs preset unless stated):
  - `ctrl_space_then_motion_extends`: `ctrl-space` and then `ctrl-f` three times give a selection of 3 bytes; `ctrl-g` clears it.
  - `shift_select_and_unshifted_clear`: Windows preset, `shift-right` twice gives a selection of 2; `right` clears it.
  - `emacs_shift_right_off_heading_selects`: on a body line, `shift-right` selects one char.
  - `typing_replaces_selection`: select `"body"`, then `simulate_input("X")`; the line is `"X"`.
  - `backspace_deletes_selection`.
  - `select_all_delete_keeps_bom`: `"\u{FEFF}* A\nx\n"`, `ctrl-x h`, `backspace`; the text is `"\u{FEFF}"`.
  - `word_motion`: `"one two-three"`, `alt-f` from 0 to 3, then 7, then 13; `alt-b` back to 8.
  - `exchange_point_and_mark`.
  - `selection_spans_fold`: select from `* A`'s line into `* B` with `* A` folded. `selection()` covers the hidden body bytes.
- [ ] **Step 2:** Run `cargo test -p en-editor --test select`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): Emacs mark, shift selection, word motion, delete-selection`.

### Task 10b: en-editor — mouse selection and selection painting

**Files:**
- Modify: `crates/en-editor/src/{editor.rs, select.rs, row.rs, theme.rs}`, `crates/en-editor/tests/select.rs`, `crates/en-app/src/theme.rs` (`EditorTheme.selection` from the doom `region` colour), and every `EditorTheme { .. }` literal in tests (add `selection`)

**Interfaces:**
- Consumes: Task 10a.
- Produces: `EditorTheme.selection`; mouse press, drag, Shift+press and double click; the selection painted with `EditorTheme.selection` on drawn rows only (the existing marks painter).
- Rules (mouse):
  - a press clears the mark and places the point;
  - a drag (mouse move with the left button down after a press on a row) sets a `Shift` mark at the press place and moves the point;
  - Shift+press extends;
  - a double click selects the word.

- [ ] **Step 1: Write the failing tests** (append to `tests/select.rs`):
  - `drag_selects`: mouse down on row 1 at display 0, move to display 4, up. `selection() == Some(<raw 0..4 of row 1>)`.
  - `shift_press_extends`.
  - `double_click_selects_word`.
  - `selection_painted_on_drawn_rows`: after a frame, `drawn_quads()` holds a quad of the `selection` colour on each drawn row the selection covers, and none for rows outside the viewport.
- [ ] **Step 2:** Run `cargo test -p en-editor --test select`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): mouse selection and selection painting`.

### Task 11: en-editor — undo/redo, grouping, saved point

**Files:**
- Create: `crates/en-editor/src/undo.rs`, `crates/en-editor/tests/undo.rs`
- Modify: `crates/en-editor/src/editor.rs`

**Interfaces:**
- Consumes: Task 8a's `apply` (every edit records here), Task 9's `Compose`.
- Produces: `undo`, `redo`, `can_undo`, `can_redo`, `clear_undo`, `state_id`, `mark_saved` and `is_dirty`, with the `editor::undo` and `editor::redo` handlers. `replace_document` now clears undo and marks the new text saved.
- Rules:
  - An entry is the applied splices, their inverse, the point before and after, the kind and a fresh `u64` id.
  - **Grouping.**
    - `Typing` merges into the previous entry while it is `Typing` and open, the new insert starts at the previous insert's end, the group stays at 20 chars or fewer, and the new text has no newline.
    - `DeleteBack` and `DeleteForward` merge the same way with contiguous ranges, up to 20 chars.
    - `Compose` merges until the commit.
    - Any other action (motion, fold, op, save) closes the open group, and so does `mark_saved`.
    - A merge gives the entry a new id.
  - `state_id()` is the top entry's id, or 0. `is_dirty() == (state_id() != saved_id)`.
  - Undo applies the inverse through `apply(kind: Undo)`, which records nothing, sets the point before, and reveals the first splice's place (`reveal_point`, fraction 0.3). Redo mirrors it.
  - A new edit clears redo.
  - `UNDO_LIMIT_BYTES = 2_080_000`: drop the oldest entries while the stored splice text exceeds it, always keeping the newest.

- [ ] **Step 1: Write the failing tests** (`tests/undo.rs`):
  - `typing_groups_up_to_20`: type 25 chars without moving. After one `ctrl-/` the text has the first 20 typed chars; after a second it has none.
  - `newline_breaks_group`.
  - `motion_breaks_group`.
  - `undo_restores_text_and_point`.
  - `redo_after_undo`: Emacs `ctrl-?`; Windows preset `ctrl-y` and `ctrl-shift-z`; macOS `cmd-shift-z`.
  - `new_edit_clears_redo`.
  - `undo_reveals_folded_edit`: `apply` an `Op` splice inside `* A`'s folded body, fold `* A` again and undo. The edited line has a drawn row, and the text is the original.
  - `undo_does_not_restore_folds`: fold a heading after typing; undo leaves it folded unless the undone splice is inside it.
  - `dirty_tracks_saved_point`: `mark_saved(state_id())`, then type → dirty, undo → clean, redo → dirty.
  - `save_closes_group`: type `"ab"`, `mark_saved`, type `"c"` → dirty; undo removes only `"c"` and is clean.
  - `compose_is_one_step`: one composition, committed as `"日本"`, is undone by one undo.
  - `limit_drops_oldest`: 3 edits of 1,000,000 bytes each leave `can_undo` true twice.
  - `undo_all_restores_bytes`: 100 `org_fixtures::random_edit` edits on a CRLF + BOM fixture (never touching the BOM), then undo until `!can_undo()`; the text equals the original bytes.
  - `replace_document_clears_undo`.
- [ ] **Step 2:** Run `cargo test -p en-editor --test undo`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): undo and redo with grouping and a saved point`.

### Task 12: en-editor — kill ring, clipboard, kill/yank/open-line

**Files:**
- Create: `crates/en-editor/src/kill.rs`, `crates/en-editor/tests/kill.rs`
- Modify: `crates/en-editor/src/editor.rs`

**Interfaces:**
- Consumes: Tasks 10a, 10b and 11.
- Produces: `pub struct KillRing` (at most 120 entries; `pub fn entries(&self) -> Vec<&str>`, newest first) and handlers for `cut`, `copy`, `paste`, `yank_pop`, `kill_line`, `kill_word`, `backward_kill_word` and `open_line`.
- Rules:
  - `cut` and `copy` work only with an active region; with none they say `The mark is not active`.
  - A kill or copy puts the raw bytes in the ring and on the system clipboard (`cx.write_to_clipboard(ClipboardItem::new_string(..))`). Raw means every byte, including folded and concealed text. Copy also clears the mark.
  - Consecutive kill commands append to the ring head: forward kills append, `backward_kill_word` prepends. The clipboard gets the joined text.
  - `paste` (yank) first reads the clipboard. If its text is `Some` and differs from the ring head, it is pushed. Then the ring head is inserted at the point, replacing an active region, with its newlines converted to the file's.
  - `yank_pop` works only right after `paste` or `yank_pop`: it replaces the yanked range with the next older entry, wrapping. Otherwise it says `Previous command was not a yank`.
  - `kill_line` kills to the end of the line, or the line ending itself when the point is already there (`\r\n` whole).
  - `kill_line`, `kill_word` and `backward_kill_word` run the invisible-edit guard on their range. `cut` of an explicit region does not.
  - `open_line` inserts the newline and keeps the point.
  - Each kill and yank is one undo step (`EditKind::Kill`, `Yank`).

- [ ] **Step 1: Write the failing tests** (`tests/kill.rs`, using `cx.read_from_clipboard` and `write_to_clipboard`):
  - `ctrl_k_twice_appends`: `"ab\ncd\n"` at 0. `ctrl-k`, `ctrl-k` give the text `"cd\n"`, the ring head `"ab\n"` and the clipboard `"ab\n"`.
  - `ctrl_y_yanks_last_kill`.
  - `alt_y_cycles`: kill `"one"` and then `"two"`; `ctrl-y` inserts `"two"`; `alt-y` replaces it with `"one"`.
  - `alt_y_not_after_yank`: the message is as above.
  - `yank_takes_external_clipboard`: `write_to_clipboard("ext")`, `ctrl-y` inserts `"ext"`, and the ring head is `"ext"`.
  - `kill_region_across_fold_takes_hidden_bytes`: select from `* A` (folded) to `* B`, `ctrl-w`. The clipboard holds `"* A\nbody\n"`, and the text starts with `"* B"`.
  - `copy_of_concealed_link_is_raw`: select a whole `[[https://x.org][X]]` row (shown as `X`), `alt-w`. The clipboard holds the raw link.
  - `paste_converts_newlines_crlf`.
  - `windows_cut_copy_paste`: Windows preset `ctrl-c`, `ctrl-x`, `ctrl-v` on a selection give the clipboard and text as expected.
  - `kill_ring_keeps_120`: 130 kills leave 120 entries, the newest first.
  - `open_line_keeps_point`.
  - `kill_line_on_folded_heading_end_reveals`: the guard applies.
- [ ] **Step 2:** Run `cargo test -p en-editor --test kill`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): kill ring, system clipboard, kill and yank commands`.

### Task 13a: en-editor — find core

**Files:**
- Create: `crates/en-editor/src/find.rs`, `crates/en-editor/tests/find.rs`
- Modify: `crates/en-editor/src/editor.rs`

**Interfaces:**
- Consumes: Task 10a (`mark`), plan 3's `view_state` and `restore_view_state`.
- Produces:
  - `pub fn case_sensitive(query: &str) -> bool`: true when the query has an uppercase char.
  - `pub fn find_in(text: &str, query: &str, from: usize, forward: bool) -> Option<Range<usize>>`: ASCII case folding by bytes when the query is ASCII and not case-sensitive, otherwise per-char lowercase; char boundaries are respected.
  - `pub fn count(text: &str, query: &str, at: usize) -> (Option<usize>, usize)`.
  - `FindStatus`; `find_begin`, `find_update`, `find_step` and `find_end` (Shared interfaces).
- Rules:
  - `find_begin` saves `view_state()` and the point.
  - `find_update` searches from the start point: forward, the match nearest at or after it; backward, at or before it. It reveals the match (`reveal_point`) and puts the point after the match (forward) or at its start (backward).
  - With no match: `failing: true`, and the point stays.
  - `find_step` moves to the next or previous match. After a failing step, the next step wraps to the first or last match (`wrapped: true`).
  - Only matches on drawn rows are painted (marks): every match with the mark colour, the current one with `selection`.
  - `find_end(accept: true)` keeps the point and folds and sets a `Command` mark at the start point without activating it (Emacs's "Mark saved where search started"). `find_end(false)` puts back the saved view state and point.

- [ ] **Step 1: Write the failing tests** (`tests/find.rs`):
  - `smart_case`: `case_sensitive("abc") == false` and `case_sensitive("aBc") == true`; `find_in("x ROOF roof", "roof", 0, true) == Some(2..6)`, and with `"Roof"` it is `None`.
  - `find_update_moves_and_counts`: three `"roof"`s; `find_update("roof")` gives `{ current: Some(1), total: 3 }`, with the point at the end of the first.
  - `step_and_wrap`: after `find_update` (`Some(1)`), two steps forward give `Some(3)`, the third step fails (`failing: true`, point unchanged), and the fourth gives `Some(1)` with `wrapped: true`.
  - `backward`: from the end, `find_begin(false)` and `"roof"` put the point at the start of the third.
  - `reveals_folded_match`: a match inside a folded body has a drawn row after `find_update`.
  - `cancel_restores`: after the reveal, `find_end(false)` gives back the old point and the fold.
  - `accept_keeps_place_and_mark`.
  - `utf8_boundaries`: a query `"é"` in `"café é"` matches only on char boundaries.
- [ ] **Step 2:** Run `cargo test -p en-editor --test find`. Expected: FAIL.
- [ ] **Step 3:** Implement. Add `find_budget` to `tests/perf.rs` (`#[ignore]`): `find_update("meeting")` with its count on `journal(3_500_000, 7)`, < 16 ms.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(editor): incremental find core with smart case, count and reveal`.

### Task 13b: en-app — the find bar (isearch)

**Files:**
- Create: `crates/en-app/src/find_bar.rs`, `crates/en-app/tests/find_bar.rs`
- Modify: `crates/en-app/src/{workspace.rs, commands.rs, lib.rs}`

**Interfaces:**
- Consumes: Task 13a; Task 7's `editor::find`, `editor::find_backward` and `find::*`.
- Produces: `pub struct FindBar` (a gpui-kit `Input` in `div().key_context("FindBar")`, drawn at the bottom of the active editor's pane), and `Workspace::find_bar(&self) -> Option<&Entity<FindBar>>`. The bar's element is a sibling of the `OrgEditor` element, never inside its `key_context("OrgEditor")` div: otherwise every editor row the `Input` does not bind (Emacs `ctrl-w`, `ctrl-k`, `ctrl-y`, `alt-d`) would edit the document while the user types a query, and autosave would write it. Port `count_label` and `seed` from ezwrite's `crates/ezw-desktop/src/find_bar.rs`, with the count written `3/17` as `isearch-lazy-count` shows it.
- Rules:
  - The prompt is `I-search: `, or `I-search backward: `, with `Failing ` in front while failing and `Wrapped ` after a wrap.
  - Each change of the text calls `find_update`.
  - `find::next` and `find::prev` call `find_step`. With an empty query, `find::next` first fills in the last query (Emacs `C-s C-s`).
  - `find::accept` and `find::cancel` call `find_end` and close the bar, and focus goes back to the editor.
  - On Windows, `ctrl-f` opens the bar seeded with a one-line selection.

- [ ] **Step 1: Write the failing tests** (`tests/find_bar.rs`):
  - `ctrl_s_finds_incrementally`: type `r`, `o`, `o`; the editor point moves each time, and the bar shows `1/3`.
  - `ctrl_s_again_steps_and_wraps`.
  - `empty_ctrl_s_repeats_last`.
  - `ctrl_g_restores_point_and_folds`.
  - `enter_accepts`.
  - `ctrl_r_backward`.
  - `windows_ctrl_f_enter_f3_shift_f3`.
  - `failing_prompt`: the label starts `Failing I-search`.
  - `consult_line_via_mx_on_windows`: M-x `consult-line` still opens it.
  - `find_bar_keys_never_edit`: with the bar open, press `ctrl-w`, `ctrl-k`, `ctrl-y`, `alt-d` and `ctrl-o` (Emacs preset). The editor's `text()` and `version()` are unchanged.
- [ ] **Step 2:** Run `cargo test -p en-app --test find_bar`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): isearch find bar`.

## Part C — saving

### Task 14a: en-app — save through the door, dirty marker

**Files:**
- Create: `crates/en-app/src/saving.rs`, `crates/en-app/tests/save.rs`
- Modify: `crates/en-app/src/{workspace.rs, commands.rs, open.rs, dock.rs or tab_strip.rs (tab label)}`

**Interfaces:**
- Consumes: Tasks 1, 11.
- Produces:
  - `Why`, `Pause`, `SaveResult` and `FileState`; `save_file`, `file_state`; the `app::save` handler (the active tab, `Why::Command`).
  - The tab label is today's label plus ` •` while `is_dirty()`.
  - A `FileState` is made at open from `Opened.disk`, keyed by the tab's path (one editor per path; an editor with `path() == None` has none).
- **`save_file` flow:**
  1. A clean editor returns `Clean`, touches nothing, and says `(No changes need to be saved)` for `Command` only. `KeepMine` skips this step: it writes the buffer even when clean (a clean tab whose file was deleted is recreated), still through steps 4–5.
  2. A paused file returns `Paused` (except for `KeepMine` and `SaveAnyway`). `Autosave` and `Blur` also return `Paused` while the editor is `composing()`.
  3. If a save is in flight, set `again` and return `Paused` when it lands.
  4. Otherwise take the snapshot (text, `state_id`, `lossy`, `expect`) and call `org_store::save` on `background_spawn`.
  5. Back on the main thread:
     - `Ok(disk)`: `expect = File(disk)`, `editor.mark_saved(snapshot id)`, `Wrote <name>` (`Command` only). Task 14b adds the index and corpus refresh here.
     - `Locked` and `Conflict` set `pause` (the bars come in Tasks 15b and 16).
     - `Lossy` and `Io` produce the messages listed above.
  6. If `again` is set, run once more.

- [ ] **Step 1: Write the failing tests** (`tests/save.rs`; the root is a tempdir whose files are written by the test, `// gate: allowed`):
  - `save_writes_and_marks_clean`: open `a.org`, type `x`, `alt-s`. The disk has the new text, the tab label has no ` •`, and the echo is `Wrote a.org`.
  - `keys_save_per_preset`: `ctrl-x ctrl-s` (Emacs), `ctrl-s` (Windows), `cmd-s` (macOS).
  - `unedited_save_touches_nothing`: open, `alt-s`. The echo is `(No changes need to be saved)`, and the file's mtime and the directory listing are unchanged.
  - `crlf_bom_round_trip_bytes`: a BOM + CRLF file; type `x`, then `backspace`, then save. The bytes equal the original.
  - `lossy_tab_never_saves`: a file with `\xff`. Typing is refused (read-only) and `run_command("app::save")` leaves the bytes unchanged.
  - `edits_during_save_stay_dirty`: type `a`, start `save_file(Command)`, type `b` before `run_until_parked`, then park. The disk has `a` but not `b`, `is_dirty()` is true, and the label has ` •`.
  - `second_save_queued_not_parallel`: type `a`, call `save_file`, type `b`, call `save_file` again, all before parking. After parking the disk holds the text with `ab`, and it was written exactly twice (count with a test hook `saving::writes()`), never two at once.
  - `keep_mine_kind_writes_clean_buffer`: open, delete the file behind the tab's back, `save_file(KeepMine)` with `expect = Absent` set by hand. The file exists again with the buffer text.
- [ ] **Step 2:** Run `cargo test -p en-app --test save`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): save through org-store, dirty marker`.

### Task 14b: en-app — index and corpus refresh after save, live heading resolve

**Files:**
- Create: `crates/en-app/tests/save_refresh.rs`
- Modify: `crates/en-app/src/{saving.rs, workspace.rs}`, `crates/org-index/src/scan.rs` (`Index::set_entry`), `crates/org-index/tests/index.rs`

**Interfaces:**
- Consumes: Task 14a.
- Produces:
  - `Index::set_entry(&mut self, e: FileEntry)`: replaces the entry at `e.rel_path`, removes the path from `skipped`, and rebuilds the `:ID:` locations. The existing `Index::update_file(&mut self, rel)` (it re-reads the disk, for watcher hints) keeps its name and behaviour; Rust has no overloading, so the new method needs its own name.
  - After a successful save: on the background executor, `org_index::file_entry(rel, &snapshot, len, mtime, &defaults)` (the existing pub fn); then on the main thread `set_entry`, the corpus `set_file` with the snapshot text (as `file_changed` does today), and the sidebar rows rebuilt.
  - **Heading clicks.** `open_heading` and `click_row` on a heading of a file that is open in a tab find the heading by its `olpath` (`HeadingEntry::olpath`) in the editor's live outline (the first equal `outline_path`). Only when that fails do they use the index offset, clamped.

- [ ] **Step 1: Write the failing tests:**
  - `save_refreshes_index_and_corpus` (`tests/save_refresh.rs`): add `"\n* NEW\n"`, save; the sidebar rows include `NEW`, and a text search for `NEW` finds it.
  - `heading_click_in_dirty_buffer_lands_on_heading`: open `"* A\n* B\n"`, insert `"* Z\n"` at the top (not saved), click the sidebar row of `B`. The point is at the live `* B`'s `line_start`.
  - `index_set_entry` (`org-index/tests/index.rs`): `set_entry(file_entry(..))` with new text changes `headings` and `resolve_id`, and `update_file(rel)` still re-reads the disk.
- [ ] **Step 2:** Run `cargo test -p en-app --test save_refresh -p org-index`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): index and search follow saved text; heading clicks resolve in the live outline`.

### Task 15a-1: org-view — carrying folds and the point across a reload

**Files:**
- Create: `crates/org-view/src/carry.rs`, `crates/org-view/tests/carry.rs`
- Modify: `crates/org-view/src/lib.rs`

**Interfaces:**
- Consumes: Task 4b's `View::narrow_root`.
- Produces:
  - `org_view::carry_folds` maps each new headline's outline path (`outline_path`) to the first old headline with that path and takes its local; an unknown path is `Folded`. Drawers close.
  - `org_view::carry_point` takes the outline path of the heading owning `point` and the offset from that heading's `line_start`. If the path exists in `new`, the result is that heading's `line_start` plus the offset, clamped to its subtree end. Otherwise it is `point` clamped to the new text, always on a char boundary.

- [ ] **Step 1: Write the failing tests** (`tests/carry.rs`):
  - `carry_folds_by_path`: old `"* A\n** A1\n* B\n"` with `B` folded and `A` showing all; new text `"* Z\n* A\n** A1\n* B\n"`. `B` is folded, `A` keeps `Subtree`, and `Z` is `Folded`.
  - `carry_point_by_heading`: the point 2 bytes into `* B`'s line; the new text inserts `"* Z\n"` at the top. The point is 2 bytes into the new `* B`. When `* B` is gone, the point is clamped.
  - `carry_point_char_boundary`: a clamped point inside a multi-byte char moves back to its start.
- [ ] **Step 2:** Run `cargo test -p org-view --test carry`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(view): carry folds and the point across a reload by outline path`.

### Task 15a-2: en-app — external changes: watcher, focus check, silent reload

**Files:**
- Create: `crates/en-app/tests/external.rs`
- Modify: `crates/en-app/src/{saving.rs, workspace.rs}`

**Interfaces:**
- Consumes: Task 2's `decide`; Task 11's `replace_document`; Task 15a-1.
- Produces:
  - `check_file`.
  - The watcher: start `org_index::Watcher::start(&root)` once the index has loaded, and forward its events to `file_changed(rel)` on the main thread. Its receiver is a blocking `std::sync::mpsc::Receiver`, so a small thread (or `background_spawn` with a blocking `recv`) bridges it into an async channel that a foreground task drains. `Args` gains `pub watch: bool`: `parse_args` sets it to true, and tests, which build `Args { .., ..Default::default() }`, get false. Tests call `file_changed` by hand, so OS events never race a test.
  - `file_changed` also calls `check_file` for a file that is open.
  - Window activation: `cx.observe_window_activation`. When the window becomes active, call `check_file` for every open tab (`quick_check`). Task 17a adds the blur half. In tests, `VisualTestContext::deactivate_window()` blurs and `cx.update_window(win, |_, w, _| w.activate_window())` focuses again.
- **`check_file` flow:**
  - It skips a file whose save is in flight and runs once after the save lands.
  - It calls `verify` (watcher) or `quick_check` (focus) on the background executor, then `decide(on_disk, editor.is_dirty())`.
  - `Ignore` does nothing.
  - `Reload(l)` reloads the tab, as described next.
  - `Conflict(x)` sets `pause = Conflict(x)` (Task 15b draws it).
  - **A `Conflict(Changed(_))` pause is kept as it is.** It records the version the bar was raised for, and "keep mine" adopts exactly that version (Task 15b); a newer change is caught by keep mine's own check. A `Conflict(Missing)` pause is decided again on each check, so a file that comes back (Emacs saves by renaming the old file away first) reloads a clean tab or becomes a `Changed` conflict for a dirty one.
- **Reloading a tab:**
  - `carry_folds` and `carry_point` give the folds and the point; the narrowing is kept when its root's outline path exists.
  - `replace_document` clears undo.
  - `expect = File(l.disk)`.
  - If `l.lossy` changed, the read-only state and the Not UTF-8 bar follow.
  - The echo says `Reloaded <name> from disk`.

- [ ] **Step 1: Write the failing tests** (`tests/external.rs`):
  - `clean_tab_reloads_on_focus`: open, rewrite the file externally, deactivate the window, then activate it again. The text equals the new disk text, `!can_undo()`, and the echo is the reload message.
  - `reload_keeps_folds_by_path`: fold `* B`; externally insert `"* Z\n"` at the top; focus. `* B` is still a `FoldedHeading` row.
  - `reload_keeps_point_in_heading`.
  - `reload_keeps_narrowing`: narrow to `* B`, then an external edit inside `* B` keeps the view narrowed to `* B`.
  - `own_save_echo_ignored`: save, then call `file_changed(rel)` as the watcher would. There is no reload message, and `can_undo()` is still true.
  - `watcher_event_reloads`: an external write plus `file_changed(rel)` reloads without a focus change.
  - `dirty_tab_conflicts_instead_of_reloading`: type `x` (dirty), rewrite externally, focus. The editor text still has `x`, `file_state(path).pause` is `Some(Conflict(Changed(_)))`, and the disk still has the external text.
  - `conflict_pause_keeps_its_version`: after that conflict, a second external write and `file_changed(rel)`. The pause still holds the first external version's `Disk`.
  - `deleted_file_is_a_conflict`: a clean tab whose file was deleted gives `pause == Some(Conflict(Missing))`, and the tab stays open.
  - `deleted_then_back_reloads_clean_tab`: then the file is written again and `file_changed(rel)` runs. The pause is gone and the tab shows the new text.
  - `external_non_utf8_becomes_read_only`.
- [ ] **Step 2:** Run `cargo test -p en-app --test external`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): external changes — watcher, focus check, silent reload keeping folds`.

### Task 15b: en-app — the conflict bar and its three choices; deleted files

**Files:**
- Create: `crates/en-app/src/file_bar.rs`, `crates/en-app/tests/conflict.rs`
- Modify: `crates/en-app/src/{saving.rs, workspace.rs, commands.rs, dock.rs}` (the bar drawn above the editor, like the lossy bar), and the tab panel (`TabPanel` gains a title override for the show-both tab)

**Interfaces:**
- Consumes: Task 15a-2's pauses.
- Produces: `FileBar`, `FileAction`, `file_bar()`, and handlers for `app::keep_mine`, `app::take_theirs` and `app::show_both`. The bar's buttons call `run_command`. While a save of the file is in flight, the three actions do nothing (they act on the state that save leaves).
- **Keep mine** takes the version recorded in the pause, with no new read:
  - `Conflict(Changed(l))`: `expect = File(l.disk)`;
  - `Conflict(Missing)`: `expect = Absent`;
  - then clear the pause and call `save_file(KeepMine)`, which writes even a clean buffer. That save still runs the full check, so a change made after the bar appeared conflicts again.
- **Take theirs** re-loads, reloads the tab as in Task 15a-2 and clears the pause. For `Missing` the bar shows `Close tab` (`app::close_tab`) instead.
- **Show both** re-loads and opens the disk text in a new read-only editor, split to the right, titled `<name> (on disk)`. That editor has `path() == None`, so nothing ever saves or checks it. The bar stays.

- [ ] **Step 1: Write the failing tests** (`tests/conflict.rs`):
  - `conflict_bar_text_and_actions`: the text, and the action labels and commands in order.
  - `keep_mine_writes_buffer`.
  - `keep_mine_overwrites_observed_version_only`: after the conflict, a second external write, then `keep_mine`. The pause is a conflict again, and the disk keeps the second external text.
  - `take_theirs_reloads_and_clears_undo`.
  - `show_both_opens_read_only_split`: two editor panels; the new one is `read_only()` with `path() == None`, its text equals the disk, it is titled as above; the original is still dirty and its bar stays.
  - `deleted_file_bar`: the actions are `Keep mine` and `Close tab`. Keep mine recreates the file with the buffer text (also when the buffer is clean); Close tab closes the tab.
  - `paused_file_refuses_autosave_kind`: `save_file(Autosave)` returns `Paused` and the disk is untouched.
  - `bar_commands_in_mx`: `command_by_name("keep-mine")`, `"take-theirs"` and `"show-both"` exist.
- [ ] **Step 2:** Run `cargo test -p en-app --test conflict`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): conflict bar — keep mine, take theirs, show both; deleted files`.

### Task 16: en-app — Emacs lock banner, Save anyway, lock polling

**Files:**
- Create: `crates/en-app/tests/lock.rs`
- Modify: `crates/en-app/src/{saving.rs, file_bar.rs, workspace.rs, commands.rs}`

**Interfaces:**
- Consumes: Task 2's `emacs_lock`; Task 14a's `save_file`.
- Produces:
  - Lock checks at open, on window activation and in each `save_file` (through the store's `Locked`).
  - While any tab is lock-paused, a timer re-checks its lock every `LOCK_POLL_MS`.
  - A lock found sets `lock` and `pause = Locked`, unless a conflict is already paused, which takes precedence. The bar is listed under Messages.
  - A lock gone clears both. If the buffer is dirty, the file is saved (`Autosave`). The `autosave` setting does not exist yet; Task 17a makes this save depend on it.
  - The `app::save_anyway` handler calls `save_file(SaveAnyway)` with `ignore_lock: true`; the hash check still runs.

- [ ] **Step 1: Write the failing tests** (`tests/lock.rs`, unix symlinks and a regular-file lock; every line that makes or removes a lock ends `// gate: allowed`):
  - `lock_banner_on_open`: `.#a.org` exists before the open; the bar text names the owner.
  - `lock_blocks_command_save`: `alt-s` leaves the bytes unchanged and the bar stays.
  - `save_anyway_still_checks_hash`: with an unchanged disk it saves. With the disk also changed it gives the conflict bar and leaves the disk unchanged.
  - `lock_gone_clears_banner_and_resumes`: dirty buffer. Remove the lock, `advance_clock(LOCK_POLL_MS)`; the bar is gone and the disk has the buffer text.
  - `lock_regular_file_windows_style`.
  - `lock_untouched_by_app`: after open, typing, a refused save, Save anyway and close, `.#a.org` still exists with the same target.
- [ ] **Step 2:** Run `cargo test -p en-app --test lock`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): Emacs lock banner, Save anyway, lock polling`.

### Task 17a: en-app — autosave after idle and on blur; the setting

**Files:**
- Create: `crates/en-app/tests/autosave.rs`
- Modify: `crates/en-app/src/{saving.rs, workspace.rs, settings.rs, settings_page.rs}`; the settings-page field-count tests (`tests/settings_page.rs`) and the settings round-trip tests (`tests/settings.rs`)

**Interfaces:**
- Consumes: Tasks 14a–16.
- Produces:
  - `Settings.autosave: bool` (default `true`; a settings-page toggle `Autosave`; `customize-variable autosave`).
  - **Idle tick.** On `Edited`, restart the file's timer. When it fires after `AUTOSAVE_MS`: if `autosave` is on, `save_file(Autosave)` (which pauses itself while `composing()`). If `autosave` is off, refresh the index entry and the corpus from the buffer text instead (background, as in Task 14b), so dirty tabs search right.
  - **Blur.** When the window deactivates, `save_file(Blur)` for every dirty tab while autosave is on.
  - **Lock gone.** Task 16's resume save now runs only while `autosave` is on.

- [ ] **Step 1: Write the failing tests** (`tests/autosave.rs`; `cx.executor().advance_clock`):
  - `autosave_after_two_seconds`: type, `advance_clock(1999 ms)`, park; the disk is unchanged. Then `+1 ms`; the disk has the edit.
  - `typing_restarts_timer`.
  - `autosave_off_never_writes`: the setting is false; type, advance 10 s; the disk is unchanged, and a text search finds the typed word (corpus refresh).
  - `no_autosave_while_composing`: also a blur while composing writes nothing.
  - `blur_saves`: `cx.deactivate_window()` saves.
  - `lock_gone_autosave_off_stays_dirty`: Task 16's case with the setting off; the bar clears and the disk is unchanged.
  - `autosave_setting_on_page`: the settings page lists `Autosave`, and the field-count tests are updated.
- [ ] **Step 2:** Run `cargo test -p en-app --test autosave`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): autosave after 2 s idle and on blur, paused when it must`.

### Task 17b: en-app — saving on tab close and quit; unsaved-changes prompts

**Files:**
- Create: `crates/en-app/tests/close_quit.rs`
- Modify: `crates/en-app/src/{saving.rs, workspace.rs}`

**Interfaces:**
- Consumes: Task 17a.
- Produces:
  - **Close.**
    - A dirty tab with autosave on is saved (`Close`) and then closed.
    - When that save does not give `Saved`, or when autosave is off, `window.prompt` asks first. The text is `<name> has unsaved changes.`, with buttons `["Save", "Don't Save", "Cancel"]` when autosave is off, or `["Close without saving", "Cancel"]` when the file is paused or the save failed. `Save` goes through `save_file(Close)` and closes only on `Saved`.
  - **Quit** (`app::quit` and the window close).
    - `on_window_should_close` cannot wait, so with dirty tabs it returns false, runs the saves below and closes the window itself when they are done (and the answer allows it).
    - With autosave on, save every dirty tab (`Quit`) and await them all.
    - Any tab left unsaved prompts `<n> files have unsaved changes.` with `["Quit without saving", "Cancel"]`.
    - With autosave off and dirty tabs, the buttons are `["Save all", "Quit without saving", "Cancel"]`. `Save all` runs `save_file(Quit)` for each and quits only when all give `Saved`; otherwise the second prompt follows.
    - `Cancel` keeps the app open.

- [ ] **Step 1: Write the failing tests** (`tests/close_quit.rs`; `cx.simulate_prompt_answer`):
  - `close_tab_saves`: `ctrl-x k` saves and closes.
  - `close_tab_paused_prompts`: with a conflict pause, `ctrl-x k` prompts; `Cancel` keeps the tab, and `Close without saving` closes it and leaves the disk unchanged.
  - `close_tab_autosave_off_prompts_save`: `Save` writes and closes.
  - `quit_saves_all`: two dirty tabs; `run_command("app::quit")` writes both before quitting.
  - `quit_prompt_when_conflict`: `Cancel` keeps the app running.
  - `clean_buffer_close_blur_quit_write_nothing`: open two files without editing; blur, close one, quit. The mtimes are unchanged and the directory has no `.emacsnext-tmp` file.
- [ ] **Step 2:** Run `cargo test -p en-app --test close_quit`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): save on tab close and quit, unsaved-changes prompts`.

## Part D — TODO states (#73)

### Task 18a: en-app — TODO commands: cycle, Shift-arrows, Ctrl+Shift-arrows, CLOSED and logging

**Files:**
- Create: `crates/en-app/src/todo_ui.rs`, `crates/en-app/tests/todo.rs`
- Modify: `crates/en-editor/src/editor.rs` (the heading branch of `shift_*`/`shift_control_*`; the `editor::todo` handler emits `EditorEvent::Todo`), `crates/en-app/src/{workspace.rs, commands.rs, lib.rs}`, `crates/en-app/Cargo.toml` (chrono)

**Interfaces:**
- Consumes: Tasks 6a and 6b-2, Task 7's actions.
- Produces:
  - `EditorEvent::Todo { heading, how }`. It is emitted by `editor::todo` (`Cycle { repeated }`, where `repeated` means the last command was `editor::todo` on the same heading). `shift_right` and `shift_left` emit `Right` and `Left`, and `shift_control_right` and `shift_control_left` emit `NextSet` and `PrevSet`. The `shift_*` ones do so only when the point is on a heading line and no region is active; otherwise they keep Task 10a's selection behaviour.
  - `editor::todo` works anywhere in an entry (the heading owning the point). With no heading the echo says `Not on a heading`.
  - `Workspace::set_clock`; the default clock is `chrono::Local::now()` mapped to `Stamp`.
  - `todo_ui::run(ws, editor, heading, how)`:
    1. (Task 18b opens the fast-selection popup here when `how` is `Cycle` and the file `has_fast_keys()`; until then `Cycle` always cycles.)
    2. Resolve `to` with `next_todo`.
    3. (Task 18b asks for a note here; until then a `Note` entry is applied as aborted, `note: None`.)
    4. `set_todo(..)` → `editor.apply(splices, caret, EditKind::Op)`.
    5. When the new state is done and `has_repeater`, show the repeater message.
    6. For `NextSet` and `PrevSet`, show the `Keyword-Set` message.

- [ ] **Step 1: Write the failing tests** (`tests/todo.rs`; the clock is fixed at 2026-11-19 14:03, Thursday):
  - `ctrl_c_ctrl_t_cycles_without_fast_keys`: `* x`, then `C-c C-t` three times give `* TODO x`, `* DONE x`, `* x`.
  - `shift_right_left_on_heading`: Emacs `shift-right` on the heading line goes from none to `TODO`; `shift-left` goes back.
  - `shift_right_off_heading_selects`.
  - `ctrl_shift_right_switches_set`: two sequences; the echo starts with `Keyword-Set 2/2:`.
  - `logdone_adds_closed_with_clock`.
  - `state_log_with_clock`: `DONE(d!)`; the entry is `- State "DONE"       from "TODO"       [2026-11-19 Thu 14:03]`.
  - `todo_change_is_one_undo_step`: `ctrl-/` removes both the keyword change and the CLOSED line.
  - `typ_todo_repeat_semantics`: `#+TYP_TODO: Fred Sara | DONE`. On `Fred`, `C-c C-t` gives `DONE`; on `Fred` again, `C-c C-t` twice in a row gives `DONE` and then `Sara`.
  - `repeater_message`.
  - `windows_mx_org_shiftright`: Windows preset, M-x `org-shiftright` on a heading sets `TODO`.
- [ ] **Step 2:** Run `cargo test -p en-app --test todo`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): org-todo cycling, Shift and Ctrl+Shift arrows, CLOSED and state logging (#73)`.

### Task 18b: en-app — TODO fast selection popup and state notes

**Files:**
- Create: `crates/en-app/src/todo_select.rs`, `crates/en-app/tests/todo_select.rs`
- Modify: `crates/en-app/src/{todo_ui.rs, workspace.rs, commands.rs}`

**Interfaces:**
- Consumes: Task 18a, plan 3's `completing_read` (`require_match: false`, `Accepted::Input`).
- Produces:
  - Step 1 of `todo_ui::run`: when `how` is `Cycle` and the file `has_fast_keys()`, open the `TodoSelect` popup instead; its pick continues as `To(..)`.
  - Step 3: if `log_plan(..).entry` needs a `Note`, ask in the minibuffer before anything changes: prompt `Note: `, history `"todo-note"`. Enter gives `Some(text)`; `C-g` gives `None`, which applies the change without the entry.
  - `TodoSelect` popup (`Workspace::todo_select()` for tests):
    - lines `[t] TODO  [d] DOING  [w] WAITING` for the active keywords, `[x] DONE  [c] CANCELED` for the done ones (a keyword without a key shows `[ ]`), then `[SPC] none`;
    - a typed key char picks its keyword;
    - `todo::clear` (Space) clears the keyword; `todo::cancel` closes it; any other key does nothing.

- [ ] **Step 1: Write the failing tests** (`tests/todo_select.rs`; the clock fixed as in 18a):
  - `fast_selection_picks_by_key`: `#+TODO: TODO(t) DOING(d) | DONE(x)`. `C-c C-t` opens the popup (`todo_select()` is `Some`), and typing `d` gives `* DOING x` and closes it.
  - `fast_selection_space_clears`.
  - `fast_selection_escape_cancels`: the text is unchanged.
  - `note_prompt_for_at_keyword`: `WAIT(w@)` with fast keys, `C-c C-t`, `w`, type `call back`, Enter. The entry ends with `[2026-11-19 Thu 14:03] \\`, and the next line is `  call back`.
  - `note_abort_skips_entry`: `C-g` at the prompt gives the keyword change with no `- State` line.
  - `windows_ctrl_shift_t_opens_selection`.
- [ ] **Step 2:** Run `cargo test -p en-app --test todo_select`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): org-todo fast selection and state notes (#73)`.

### Task 19a: en-app — per-state TODO colours

**Files:**
- Create: `crates/en-app/tests/todo_faces.rs`
- Modify: `crates/en-app/src/{settings.rs, settings_page.rs, theme.rs, sidebar.rs or filter.rs (chips)}`, `crates/en-editor/src/{theme.rs, row.rs}` (`EditorTheme.keyword_colors: Rc<BTreeMap<String, Hsla>>`; every test literal updated), the settings field-count tests

**Interfaces:**
- Consumes: plan 2's theme and chips.
- Produces:
  - `Settings.todo_faces: BTreeMap<String, String>` (default `{"TODO":"red","SELECT":"yellow","WAITING":"magenta","DONE":"gray","CANCELED":"dark gray"}`, the user's `org-todo-keyword-faces`; unknown keys survive, as before).
  - **Colours.** A colour is `#rrggbb`, or an X11 name with these exact values:

    | name | hex |
    |---|---|
    | `red` | `ff0000` |
    | `yellow` | `ffff00` |
    | `magenta` | `ff00ff` |
    | `gray` / `grey` | `bebebe` |
    | `dark gray` / `dark grey` / `darkgray` / `darkgrey` | `a9a9a9` |
    | `green` | `00ff00` |
    | `blue` | `0000ff` |
    | `cyan` | `00ffff` |
    | `orange` | `ffa500` |
    | `white` | `ffffff` |
    | `black` | `000000` |

    An unknown name is skipped. A keyword in `keyword_colors` draws in that colour, bold, on a chip `blend(colour, bg, 0.2)`, in the editor and on the sidebar chips. Other keywords keep the theme's `todo`/`done` faces.

- [ ] **Step 1: Write the failing tests** (`tests/todo_faces.rs`):
  - `todo_faces_default_colours`: the editor theme's `keyword_colors["WAITING"]` is `rgb(0xff00ff)`, `["DONE"]` is `rgb(0xbebebe)` and `["CANCELED"]` is `rgb(0xa9a9a9)`; the drawn `WAITING` chip run has that colour.
  - `custom_face_from_settings`: `"NEXT": "#00aa00"`.
  - `unknown_colour_skipped`.
  - `sidebar_chip_uses_face`.
- [ ] **Step 2:** Run `cargo test -p en-app --test todo_faces`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): per-state TODO colours (#73)`.

### Task 19b: en-app — default keywords and logging settings, editing the `#+TODO` line

**Files:**
- Create: `crates/en-app/tests/todo_keywords.rs`
- Modify: `crates/en-app/src/{settings.rs, settings_page.rs, workspace.rs, todo_ui.rs}`, `crates/en-editor/src/editor.rs` (`set_defaults`), the settings field-count tests

**Interfaces:**
- Consumes: Task 5's `parse_todo_spec` and `set_todo_line`; Task 15a-1's `carry_folds`; Task 18b's minibuffer use.
- Produces:
  - **New settings** (unknown keys survive, as before):
    - `Settings.todo_keywords: String` (default `"TODO | DONE"`);
    - `Settings.todo_log_done: String` (`"none"`, `"time"`, `"note"`; default `"none"`);
    - `Settings.todo_log_into_drawer: bool` (default false).
  - **`Workspace::defaults(&self) -> Defaults`** is built from them. An invalid `todo_keywords` falls back to `TODO | DONE`, and the status says `todo_keywords: <error>`. It is used by `open_file` (replacing `Defaults::default()` at the `read_document` call), by `IndexOptions.defaults`, by `filter::chips`, and by every new editor (`set_defaults` right after `OrgEditor::new`).
  - **`OrgEditor::set_defaults(d, cx)`** stores `d` and re-parses the editor's own current text with it (`Document::parse(text.clone(), &d)`, then `classify`, a `View` from `carry_folds`, the point kept). Text, undo history, `saved_id` and dirty state stay exactly as they were. Changing either setting rebuilds the index and calls `set_defaults` on every open editor. It never goes through `replace_document`: that marks the text saved, so a dirty buffer's unsaved edits would never be autosaved and its close would not prompt.
  - **The `editor::edit_todo_keywords` handler** (M-x `set-file-todo-keywords`) opens the minibuffer with prompt `File TODO keywords: `. The initial value is the first TODO line's value, or `todo_keywords`. Accepting runs `set_todo_line` and then `apply(EditKind::Op)`; an error says `Invalid TODO keywords: <reason from parse_todo_spec>`. The new keywords take effect immediately through the `full` reparse (#73 gap 7).
  - The settings page gains `TODO keywords` (text), `Log when done` (choice: none, time, note) and `Log into drawer` (toggle).

- [ ] **Step 1: Write the failing tests** (`tests/todo_keywords.rs`):
  - `default_keywords_setting_applies`: `todo_keywords = "TODO NEXT | DONE"`. In a file without a `#+TODO` line, `* NEXT x` has the keyword `NEXT`, and the sidebar chip `NEXT` counts it.
  - `defaults_change_keeps_dirty_buffer`: type in an open file (dirty), then change `todo_keywords`. The editor text is unchanged, `is_dirty()` and `can_undo()` are still true, the new keyword parses, and an autosave tick then writes the buffer.
  - `log_settings_apply`: `todo_log_done = "time"`, then `C-c C-t` to DONE adds `CLOSED:`.
  - `edit_todo_line_inserts_and_reparses`: M-x `set-file-todo-keywords`, type `TODO WAIT | DONE`, Enter. The file text has the `#+TODO:` line, and `* WAIT x` now parses as a keyword.
  - `edit_todo_line_keeps_key_case`.
  - `invalid_spec_message`.
  - `settings_page_lists_todo_fields`: the field-count tests are updated.
- [ ] **Step 2:** Run `cargo test -p en-app --test todo_keywords`. Expected: FAIL.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run `tools/gate.sh`. Expected: `gate: passed`.
- [ ] **Step 5:** Commit `feat(app): default keywords and logging settings, editing the #+TODO line (#73)`.

### Task 20: full gate, Windows timings and the user's visual check

**Files:**
- Modify: `docs/perf.md` (an "Editing" section), `CLAUDE.md` (plan 4's keys in one line: `M-s`/`C-x C-s` save, `C-w` `M-w` `C-y` `M-y` `C-k` `C-o`, `C-/` undo, `C-s` find, `C-c C-t`; Windows `Ctrl+Shift+N/W` narrow and widen; the gate exports `EMACSNEXT_WRITE_GUARD`)

- [ ] **Step 1:** Run `tools/gate.sh --full`. That adds every `#[ignore]` budget and oracle in release, the corpus check and the Windows build. Expected: `gate: passed`.
- [ ] **Step 2:** Make scratch roots outside `~/org` and outside the Windows org folder. Reading those folders is fine; their content is never committed.
  - `~/emacsnext-scratch/check/` holds copies of `~/org/tasks.org`, the largest corpus file (1,870,261 bytes), one CRLF file, one BOM file, a file with `#+TODO: TODO(t) DOING(d) WAITING(w) | DONE(x) CANCELED(c)` and `#+STARTUP: logdone logdrawer`, and `en-cli gen-fixtures`'s `journal.org`.
  - `C:\Users\<user>\emacsnext-scratch\check\` holds the same.
- [ ] **Step 3:** Run `tools/run-windows.sh --build`. Then run `tools/run-windows.sh app --timing <file>` three times each for the scratch copy of the largest corpus file and for `journal.org`, on both scratch roots. Record the lines, `typing` included, in `docs/perf.md`. A `typing` median over 16 ms is written up with where the time goes, and the issue waits on the user with the numbers (`tools/board.sh wait`).
- [ ] **Step 4:** Commit `docs: editing timings on Windows`.
- [ ] **Step 5:** Ask the Opus branch review (Review Focus above). Then ask for the visual check with `tools/board.sh wait <#this issue> "Visual check on Windows: run tools/run-windows.sh app --root '\\wsl.localhost\<distro>\home\<user>\emacsnext-scratch\check' (and again with --root 'C:\Users\<user>\emacsnext-scratch\check') and try …"`, with this checklist:
  - **Typing:** typing feels instant in `journal.org` and in the largest file, with all styling on, also in a folded overview after `Tab`.
  - **IME:** Spanish dead keys (`´`+`e` → `é`, `¨`+`u` → `ü`, `~`+`n` → `ñ`), the emoji panel (`Win+.`), and the candidate window near the caret. `C-SPC` does not toggle a Windows IME.
  - **Emacs keys:**
    - mark and region: `C-SPC`, `C-g`, `C-x h`, `C-x C-x`, `M-f`, `M-b`, Shift-selection, mouse drag and double click;
    - kill and yank: `C-w`, `M-w`, `C-y`, `M-y`, `C-k` twice, `M-d`, `M-DEL`, `C-o`, `C-d`;
    - undo: `C-/` and `C-?` (redo).
  - **Windows preset:** `Ctrl+X/C/V/Z/Y/A/S/F`, `F3`/`Shift+F3`, `Shift+arrows`, `Ctrl+Shift+N` and `W`, `Ctrl+Shift+T`; Edit menu key labels per preset; File ▸ Save.
  - **Find:** `C-s`/`C-r`; the `3/17` count; wrap; `C-g` restores the folds; a folded match opens.
  - **Saving:**
    - on both roots, a CRLF file and a BOM file;
    - open each saved file in Emacs and check that only the edit changed (`git diff --no-index` against a pristine copy);
    - the tab's `•` marker comes and goes, also back to clean after undo.
  - **Conflicts:** edit in the app, then edit and save the same scratch file in Emacs, then focus the app. Check the bar and each of Keep mine, Take theirs and Show both. Change the file in Emacs while the app's buffer is clean: it reloads silently with the folds kept. Delete the file: check the deleted bar.
  - **Lock:** run `emacs -Q` on the scratch file (`create-lockfiles` is on under `-Q`), modify without saving, then focus the app. The banner shows, autosave waits, and Save anyway works. After saving in Emacs, the banner clears within 2 s.
  - **Autosave:** 2 s after typing; on `Alt+Tab` away; on tab close; on quit; the `Autosave` setting off.
  - **TODO:**
    - `C-c C-t` fast selection; `S-right`/`S-left`; `C-S-right`;
    - `CLOSED:` and the LOGBOOK entry in the `logdone logdrawer` file, compared with what Emacs writes on a second copy;
    - a `WAIT(w@)` note;
    - colours: TODO red, WAITING magenta, DONE gray, CANCELED dark gray;
    - `M-x set-file-todo-keywords`.

  The user's notes become follow-up issues. The plan is done when the user resumes the issue.

## Notes for later plans

- **Plan 5:**
  - `M-RET` insert heading (org-core's `insert_heading` exists).
  - The `M-S-←/→` promote/demote keys. macOS `alt-shift-left/right` are now word selection, so plan 5 picks other macOS keys.
  - Sidebar drag and refile, through `org_store::save` for files that are not open (the target first, then the source, each through the check).
- `#+SETUPFILE:` (#73 gap 6): a read-only include for shared `#+TODO` lines.
- Org repeaters (`+1w`, `++1w`, `.+1w`) with `LAST_REPEAT` and `logrepeat`.
- The `LOGGING` and `LOG_INTO_DRAWER` properties, `org-log-note-clock-out`, and `org-adapt-indentation t` users.
- `org-special-ctrl-a/e` (the user has it on), priority `S-↑/↓`, timestamp `S-arrows`, and Tab inserting a literal tab in body text.
- Query-replace (`M-%`) and find-in-file replace.
- Hard links are replaced by the atomic rename, and Windows ACLs are not copied. There is a small TOCTOU window between the hash re-read and the rename (same call, no await).
- The sidebar's outline and the text corpus follow a dirty buffer only after a save or a 2 s idle tick.
- Escape-as-Meta covers one stroke only, so `Esc g l` is not `M-g l` (from plan 3).
- `Insert`-key rows (`Ctrl+Insert`, `Shift+Insert`) need `insert` in `check_keys`.
