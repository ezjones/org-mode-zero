# Syncing and working alongside other tools

Your `.org` files are the only source of truth. Org Mode Zero keeps no database and never rewrites a
file from a parsed model: every edit is a list of byte splices on the file's own text. Bytes you did
not touch stay identical, which keeps Git diffs small and reduces merge noise when you share a
folder with Emacs, mobile apps, or file syncers.

## Atomic saves

Every write to a user `.org` file goes through a single path (`org_store::save`):

1. Checks that the file is valid UTF-8, not locked by Emacs (unless you chose **Save anyway**), and
   still matches the last known BLAKE3 hash on disk.
2. Writes the new bytes to a hidden temporary file in the same directory
   (`.<name>.<pid>-<n>.emacsnext-tmp`), created with `O_EXCL` so an existing file or planted symlink
   is never followed.
3. Flushes the temporary file to disk (`fsync`) and copies the original Unix file permissions (so a
   `0600` file stays `0600`).
4. Resolves symlinks on the target and atomically renames the temporary file over the real file (so a
   symlink to an `.org` file survives intact), then flushes the parent directory where the OS allows
   it.

Because the rename is atomic within the same directory, a sync client or another editor never sees a
half-written file.

Autosave is on by default (`"autosave": true` in [settings.md](settings.md)). It saves dirty tabs
2 seconds after your last edit, when the window loses focus, when closing the last tab of a file,
and on quit—always through the same checks above.

## Conflict detection and the conflict bar

When Org Mode Zero opens or saves a file, it records the file's byte length, modification time, and
BLAKE3 content hash. Before every save, it re-reads the file on disk and checks the hash.

What happens when another program changes a file open in Org Mode Zero depends on whether you have
unsaved edits:

- **Clean buffer (no unsaved edits):** Org Mode Zero reloads the file from disk automatically,
  preserving your folds, cursor position, and narrowing by outline path, and shows
  `Reloaded <name> from disk`.
- **Dirty buffer (unsaved edits):** Saving pauses and a bar appears above the editor:
  `<name> changed on disk since you opened it, and you have unsaved changes`, with three choices
  (also available from `M-x`):
  - **Keep mine** (`keep-mine`): writes your buffer over the on-disk version that raised the bar.
    The hash check still runs against that version, so if the file changes *again* before your write
    lands, Org Mode Zero stops and raises a fresh conflict instead of blindly overwriting.
  - **Take theirs** (`take-theirs`): discards your unsaved edits and reloads the file from disk.
  - **Show both** (`show-both`): opens the on-disk copy in a read-only split pane to the right
    (`<name> (on disk)`). The conflict bar stays open so you can compare, copy any lines you want
    into your buffer, and then choose **Keep mine** or **Take theirs**.
- **File deleted on disk:** If an open file disappears on disk, the bar shows
  `<name> was deleted on disk` with **Keep mine** (writes your buffer back as a new file, refusing
  if another file has appeared at that path in the meantime) and **Close tab**
  (`close-deleted-file`).

## Emacs `.#` lock files

When Emacs has unsaved edits to `tasks.org`, it places a lock entry named `.#tasks.org` beside the
file (usually a symlink whose target names `user@host.pid`).

- Org Mode Zero checks for `.#<name>` (both next to the path and next to its canonical target if
  symlinked) on window focus and before every save, capture, move, or refile.
- When a lock is found, saving pauses and a bar shows
  `<name> is locked by <owner>; it may be open in Emacs` with a **Save anyway** (`save-anyway`)
  button. Choosing **Save anyway** skips the lock check, but the BLAKE3 hash conflict check still
  runs.
- While a tab is paused on a lock, Org Mode Zero re-checks every 2 seconds. As soon as Emacs saves
  and clears its lock, the bar disappears and autosave resumes automatically.
- Org Mode Zero **never** creates, edits, or removes `.#` lock files.
- The folder index ignores `.#*` locks, `#*#` Emacs autosaves, `*~` backups, dot-folders, and
  `*.emacsnext-tmp` files.

## Line endings, UTF-8 BOM, and non-UTF-8 files

- **LF and CRLF:** Org Mode Zero detects each file's line ending on open. Newlines inserted by
  editing, capture, or refiling match that file's convention (`\n` or `\r\n`), and untouched lines
  are never converted.
- **UTF-8 BOM:** If a file begins with a UTF-8 byte order mark (`U+FEFF`), it is preserved across
  edits and saves.
- **Non-UTF-8 files:** A file that is not valid UTF-8 opens read-only (with `U+FFFD` replacement
  characters marking invalid bytes and a warning bar) and is never saved, so legacy encodings are not
  silently corrupted.

## File watching, reloading, and manual refresh

Org Mode Zero combines automatic change detection with explicit refresh when you need it:

1. **Background file watcher:** While a folder is open, a recursive OS watcher listens for changes
   to indexed `.org` files (debounced at 100 ms). When a watched file is added, edited, or deleted
   on disk, open tabs run a full hash check (reloading clean tabs or raising the conflict bar on
   dirty ones) and the folder index, sidebar tree, agenda, and search corpus all refresh off the UI
   thread. If the OS watcher cannot start (for example due to Linux `inotify` watch limits), the
   status bar tells you to use **Refresh Folder**.
2. **Window-focus check:** The watcher is treated as a hint, not a guarantee. Every time the window
   regains focus, Org Mode Zero stats every open tab (reading and hashing if the size or mtime
   moved), re-checks Emacs locks, and runs a debounced background stale-file scan of the folder so
   externally added, removed, or edited closed files are picked up even if the watcher missed them.
3. **Pre-save hash check:** Even if neither the watcher nor focus noticed a change, `org_store::save`
   always re-reads and hashes the file before writing.
4. **Manual reload and folder refresh:** Network shares, WSL mounts, and bulk sync bursts (such as
   `git pull`, branch switches, or a large Syncthing/cloud sync) can occasionally drop or coalesce
   OS watcher events.
   - **File > Reload File** (`revert-buffer`: `C-c r` in Emacs, `Ctrl+R` on Windows, `Cmd+R` on
     macOS) re-reads the active file from disk on demand. Clean buffers reload immediately while
     preserving folds and cursor position; dirty buffers are protected and raise the conflict bar if
     the file also changed on disk.
   - **File > Refresh Folder** (`refresh-folder`: `F5` in Emacs/Windows, `Cmd+Shift+R` or `F5` on
     macOS) re-scans the root folder for added, removed, or externally modified `.org` files, checks
     all open tabs, and refreshes the sidebar, index, agenda, and search corpus. (In the agenda tab,
     `r` also rebuilds the view.)

## Coexisting with specific tools

### Emacs

You can keep Emacs and Org Mode Zero open on the same folder at the same time. Save in Emacs before
editing the same file in Org Mode Zero so Emacs removes its `.#` lock file and writes its changes to
disk; Org Mode Zero will pick them up automatically on focus or via the watcher.

### Mobile Org apps (Orgzly Revived, Beorg, Plain Org)

Mobile Org apps read and write plain `.org` files, so no export or conversion step is needed. Leave
`autosave` enabled (the default) so desktop edits reach disk promptly before your sync tool runs. If
you edit the same file on your phone and desktop before a sync completes, Org Mode Zero catches the
hash mismatch on save and lets you resolve it with **Show both**.

### Syncthing

Syncthing works well with Org Mode Zero's atomic saves. Optional tips:

- Add `.*.emacsnext-tmp` to `.stignore` if you want to keep fleeting atomic-save temp files out of
  Syncthing's event log.
- Enable Syncthing's file versioning (for example, *Simple* or *Staggered*) as an extra backup
  layer.
- Ignore Syncthing's `.stfolder` and `.stversions`? Org Mode Zero already skips all dot-folders, so
  they never appear in the sidebar or index.

### Dropbox, iCloud Drive, Nextcloud, and OneDrive

Standard desktop sync folders work out of the box. Because Org Mode Zero writes atomically and
keeps its caches in the app data folder (not inside your Org folder), sync clients only see clean
`.org` updates.

If your sync client supports on-demand / cloud-only placeholders (iCloud Drive's *Optimise Mac
Storage*, OneDrive *Files On-Demand*, Dropbox online-only files), mark your Org folder to stay
downloaded locally so indexing and full-text search do not trigger slow cloud fetches.

### Git

Because untouched bytes, LF/CRLF line endings, and UTF-8 BOMs are preserved, Git diffs show only the
lines you actually changed.

- Version only your Org folder—never check the app data folder (`~/.local/share/orgzero/`, etc.)
  into your notes repository.
- After `git pull`, `git rebase`, or `git checkout`, run **Refresh Folder** (and **Reload File** if
  needed) so new or switched files appear right away.
- You can run `orgzero-cli check ~/notes` in a pre-commit hook or script to verify your files before
  pushing (see [cli.md](cli.md)).
