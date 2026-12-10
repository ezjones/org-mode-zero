# #358 review 1: Plan 11 Task 10h, sample documents and "New from Template" (high-risk)

Diff: `c4e9ff6..HEAD` (`0eaa841`, `91c547e`, `7f48ddc`, `6efeb70`). Read against CLAUDE.md, the plan's
Global Constraints and Task 10h, and architect-2 edit 6 and minors 8, 9, 18 and 19. The quick gate had
passed. I did not run it again and changed no source.

Bar: a finding blocks only if it breaks behaviour or tests, or breaks the safety boundary. The boundary:
no user file is replaced or written except the one new `.org` file, through `org_store::save` with
`Expect::Absent`, inside the Org root. A sample tab (a buffer with no path) never reaches a write path or
a save dialog for itself.

**Verdict: APPROVE.** I found nothing blocking. The minors below go to the ledger.

## What I checked (all holds)

- **`create`'s containment.**
  - It needs an absolute picked path. Then it canonicalises the parent and the root and runs
    `strip_prefix` against the canonical root.
  - So a symlinked folder inside the root that points out is refused ("New files go inside your Org
    folder"), and so is a relative path.
  - A missing folder is refused, and no folder is created. The write target is `real_root.join(rel)`.
- **Name refusal.** The typed name is tested for a leading `.`, `#…#`, a trailing `~` and
  `.emacsnext-tmp` before `.org` is appended. Then `org_index::is_indexed_path(rel)` tests every
  component, so a folder starting with `.` is also refused. This covers minor 18.
- **The write.** There is one `org_store::save` call with `Expect::Absent`, `lossy: false` and
  `ignore_lock: false`. So the no-replace publish (10g), the Emacs-lock refusal and the
  `EMACSNEXT_WRITE_GUARD` check all apply. `Conflict` becomes "`x.org` exists; nothing was written".
  No new writer appears, and `write_new(`/`write_export(` appear nowhere new.
- **Paths that handle a tab with no path.**
  - Save and save anyway: `save_active` → `refuse_sample_save`. It covers the sample and its reader.
    Every other `Why` goes through `active_path`, which is `None`.
  - Autosave and idle: `watch_view` restarts them only when there is a path, and `files` has no entry
    for a sample.
  - Close and quit: `remember` skips a panel with no path, and `place_entry` is `None` for a sample.
  - Typing and edits: `apply_carrying`, `insert_at_point`, kill and IME all honour the buffer's
    `read_only`.
  - Refile: "Not a file". A pane drag from or to a sample: `pane_drag_start` and `pane_dest` need a path.
  - Splitting a pane: `split_pane`'s `file` needs a path. Pin: "No file to pin a template in" (minor 9).
  - Capture only reads the selection.
  - The tab already in the code base for a disk copy (`file_bar.rs::open_disk_copy`) is the same kind
    of read-only tab with no path.
- **App data keyed under the stand-in.**
  - The reader: when it is a sample's, `remembered_template` and `places_of` are not read, no template
    pick is remembered, and no place is written.
  - `export_run::done` does not `remember_dir` for a sample.
  - So a real `<root>/<id>.org`, which New from Template suggests making, gets nothing recorded for it
    by its sample.
- **A sample's export.** `source` is `<root>/untitled.org` (from `snapshot_of`). The door uses `source`
  only in `is_source`, which compares (dev, ino) against an existing target.
  - If no such file exists, `is_source` is false.
  - If one exists, only a hard link to it could match, and the result is a refusal. That direction is
    safe.
  - Every target still goes through all of the door's refusals and the confirmed-replace path. Images
    come from `sample_assets`, and no user file is read (edit 6).
- **`remember_template` after `6efeb70`.** It runs for user templates only, keyed under the path
  `opened` gives the tab. So it is the key a later export and the reader look up.
- **A new tab that fails to open.** `opened` sets the file note "Cannot open …", and the reader opens
  only if the active editor's path is the new file. So no reader of an unrelated tab appears.
- **The pick list** is the built-ins plus loaded user templates, keeping only those that have a sample
  (minor 19). Help › Sample Documents and File › New from Template… are in the registry, so
  `menu_bar.rs` needs no change.
- **The tests** cover the plan's two names and their bullets: `.org` appended, the conflict leaves the
  bytes alone, outside the root, four ignored names, the image echo and missing list, a sample's
  missing list empty, and save/save-anyway echoes with nothing written after 10 s.

## Minors (ledger)

1. **`export_run::start` still reads `remembered_dir(<root>/untitled.org)` for a sample.**
   - The comment says "its stand-in source name has nothing remembered".
   - If a real `<root>/untitled.org` has been exported, a sample's save dialog opens in that file's
     export folder. Only the start folder is affected.
   - Filter it the way `done` does.
2. **Two different stand-ins.** The reader uses `<root>/<id>.org`, and the export flow uses
   `<root>/untitled.org`. For a user template the reader's stand-in is `<root>/user:x.org`, and that
   stem feeds `org_to_ir`. Both are harmless, but one stand-in would be easier to reason about.
3. **A user template's sample with images.**
   - `sample_assets("user:x")` is empty.
   - `assets_of` reports no missing images for a sample, so such a sample's reader and export say
     nothing about the images they lack.
   - Return the export's image links as not found when `sample_assets` lacks them.
4. **`create` does not refuse `:` in the name.**
   - A picker that returns `book.org:x` on Windows would aim at an NTFS stream.
   - The native dialog refuses this, and `save`'s rename would fail. But the temp file could leave an
     empty `.book.org`.
   - The export door already refuses `:`. The same one-line check in `create` would close this.
5. **Upper-case extension.** A typed `Book.ORG` becomes `Book.ORG.org`, because the check is
   case-sensitive. This is cosmetic.
6. **Opening the same sample twice** makes two separate buffers and tabs, both titled `Sample: <label>`.
   Revealing the existing one would be tidier.
7. **Splitting a pane with a sample focused** shows the most recently focused real file, with no echo.
8. **`created` calls `remember_template` on the UI thread.** This matches the reader's deferred call,
   so it is only noted.
