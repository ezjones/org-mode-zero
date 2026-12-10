# Review: loop/sidebar-icons (Tasks 2 and 3), round 1

Scope: `git diff main...HEAD` except Task 1's org-core op (reviewed in 247-review-1.md). Read against CLAUDE.md and
the plan's Global Constraints, Messages, Review Focus 1-5 and Task 3. No cargo run (the full gate is reported passed).

Bar: blocking = breaks behaviour, tests, or the one-door / drawer-only boundary. Everything else is a minor.

## Verdict: CHANGES REQUIRED

## Blocking

1. **Embark "Icon and Colour…" writes a drawer into any file on disk, not only notes under the root.**
   `embark::actions(Payload::Path)` now offers `i` for every path payload (`embark.rs`), and the minibuffer's Embark
   (`minibuffer.rs` `embark_act`) uses it on C-x C-f candidates. `dir_sources` / `paths::list_dir` list every file
   in any directory: `~/.bashrc`, `notes.md`, `config.json`, a file outside the root, a file under `~/org` while
   another root is indexed. `open_style_picker_for_path` makes any non-directory a `StyleTarget::File`, and one click
   runs `style_closed`. That parses the file as Org, inserts `:PROPERTIES:\n:ICON: …\n:END:\n` at offset 0 and saves
   it through `org_store::save`. Only lossy (non-UTF-8) files are refused. So a valid-UTF-8 config file or script
   gets three new lines at the top. The plan's write scope is notes in the index (a row, or the current tab). This is
   a door write outside it.
   Fix: in `set_item_style` itself (the guard holds for every caller) and in `open_style_picker_for_path`, require
   `path.strip_prefix(&self.root)` to succeed and `org_index::is_indexed_path(rel)` to hold. Otherwise refuse with an
   echo. Either drop `IconAndColour` from the generic `Payload::Path` action list (add it only in `open_row_menu`),
   or keep it and let the check refuse. Add a test: a `.txt` file and a `.org` file outside the root are refused and
   their bytes are unchanged.

2. **For an open file, the picker starts from the stale index entry, so a pick can undo the previous pick or
   overwrite a hand edit in the buffer.**
   `current_style_choice(File)` reads `index.files[rel]`. For an open tab, that entry is refreshed only after a save
   (`saving.rs`, after `save_file`). Each click then sends both halves (`style_changes` gives ICON and COLOR), taken
   from the picker's snapshot.
   - Sequence: pick `scroll` (only the buffer changes), Escape, keep typing (autosave waits 2 s after the last edit),
     M-x set-icon-and-colour, pick Red. The choice is `{icon: None, color: red}`, so the `:ICON:` line just added is
     removed. With `autosave: false` this happens every time until a manual save.
   - The same applies to an `:ICON:`/`:COLOR:` line the user typed into the buffer: the next pick replaces it with
     the old on-disk value, or deletes it.
   - The picker also marks the wrong current icon or swatch, which breaks Review Focus 4.

   Fix: when the target has an open tab, take the starting choice from the editor's live document
   (`doc.property(None, "ICON"/"COLOR")`). Better still, have each pick send only the half it changes
   (`pick_icon` gives `[("ICON", Some(id))]`, `pick_default` removes both). That also fixes minor 4. Add a test: an
   open tab, pick an icon, reopen the picker, pick a swatch. Both lines are in the buffer.

## Checked and fine

- RF1, drawer only. Both paths change bytes only through `update_file_properties` splices. The closed path applies
  them to the loaded text. The open path calls `OrgEditor::apply` on the live text in the same main-thread turn.
  `closed_crlf_bom_file_kept` and `default_removes_drawer` match the plan's bytes.
- RF2, hash check and door.
  - Closed path: `pending` is inserted before the load (`open_file` and moves then back off), and `load` runs on
    `background_spawn`. It refuses lossy, then lock, then guard; then the hook runs; then a re-check that no tab is
    open. `save` runs on `background_spawn` with `Expect::File(loaded.disk)` and `ignore_lock: false`. `pending` is
    cleared on every exit through `finish_style`.
  - Open path: refusals run in the plan's order (lossy, Conflict, Locked or `emacs_lock`, narrowed, guard), with
    read-only last. The open path never calls the door. `open_file_never_door_written` checks the bytes and the
    mtime.
  - Opening a tab mid-write is blocked by `pending`. A style write while an open is in flight says "busy".
- RF3, undo. One `apply(EditKind::Op)` per click; the undo tests cover one and two steps.
- RF4. The cache goes to v3 with no `serde(default)` (`cache_v2_discarded`). `every_icon_loads` covers 40 ids
  through `AppAssets`. Unknown values fall back. Swatches come from `Pal`.
- RF5. Folder styles are written only through `AppData::write("folder-styles.json")`, keyed by root and then
  `rel_str`. `retarget` matches on `old` and `old/`, so `notesy` is untouched. The test compares the root's listing
  before and after.
- Folder-row deviation: rows have no root row (top-level folders are `top: true`). The item is on every folder row,
  and the empty-rel guard in `open_style_picker_for_path` covers Embark's "./". This is acceptable.

## Minors (ledger)

1. `plan_style_closed` runs `Document::parse` and `apply_splices` on the whole file, the `emacs_lock` stat and the
   guard's `check_not_protected` on the main thread. Moving them into the load's background job keeps the UI free on
   big files. `save` re-checks the lock and the guard anyway.
2. `SaveRequest.lossy` is `false`, not `loaded.lossy`. The result is the same, because lossy is refused first, but it
   differs from the plan's wording.
3. The picker updates its local `choice` before the write's outcome is known. After a refusal (busy, conflict,
   lock), the marks show a choice that is not on disk, and the next click writes it. A second quick click on a
   closed file gets "a.org is busy; try again".
4. Closed-file lost update: the picker's snapshot is taken when it opens. A `:COLOR:` changed in Emacs after that is
   written back by the next icon pick. The hash check can't see it, because the load happens after the change.
   Sending only the changed key (blocking 2's fix) removes this.
5. After a pick in an open tab, the row and tab glyph change only after autosave re-indexes. That is per the plan;
   with autosave off it waits for a manual save.
6. `file_style::map_caret` duplicates en-editor's `map_offset`.
7. `open_style_picker_for_path` silently ignores a folder outside the root (no echo).
8. `FolderStyles` keys are the root's lossy string, so `~/org`, `~/org/` and a symlinked spelling are different keys
   unless `Workspace.root` is canonical.
9. `style_folder` writes `folder-styles.json` synchronously on the main thread. It is small and consistent with the
   other app-data writes.
10. `retarget` does not handle a target inside the source, or collisions at the target. It has no caller yet.
11. While `pending` holds a path, a click to open that file is dropped silently (`open_file` returns). This is the
    behaviour plan 5 established.

## Fix check (commits 9dab64b, f93b880)

Verdict: **APPROVED**.

1. Fixed. `set_item_style` now runs `note_check` (the path must be under the root and pass `org_index::is_indexed_path`,
   which requires `.org` and rejects dot components such as `..`) before it picks the open or the closed path. Every
   caller is covered. `open_style_picker_for_path` refuses with an echo before opening the picker. Embark still lists
   `i` for any path, but the check refuses it. `non_note_files_refused_and_unchanged` covers a `.txt` file and an
   out-of-root `.org` file. Their bytes are unchanged and the picker does not open for either.
2. Fixed. `current_style_choice` reads an open tab's live document. Each pick re-reads that live choice and then
   changes only its own half. `open_picker_reads_live_buffer_and_sends_one_half` covers a stale picker, a colour
   typed by hand, and a new picker that shows the buffer's values.

Remaining minor (ledger): for a closed file, `live()` reads the index entry, and that entry lags until
`entry_after_write` or the watcher refreshes it. A `:COLOR:` changed in Emacs moments before a pick can still be
written back (minor 4, narrowed). The fix commit also reformats long lines with rustfmt, so the diff is noisy.
