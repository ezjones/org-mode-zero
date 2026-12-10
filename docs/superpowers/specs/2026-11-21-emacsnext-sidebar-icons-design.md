# Coloured sidebar icons — design (short)

User request, 2026-11-21 (requests file, section 5): Ulysses-style coloured icons for sidebar folders and files.

## Intent

Let the user give a file or folder its own icon and colour so the sidebar reads at a glance, like Ulysses' groups
(a red scroll for "Manuscript", a purple magnifier for "In Review"). Part of showing what emacsnext does that Emacs
cannot.

## Goals

- A file or folder can have one icon (from a fixed set) and one colour; the sidebar row and the file's tab show them.
- Choosing is a right-click on the sidebar row: "Icon and Colour…" opens a small picker (icon grid, colour swatches,
  "Default"). Also an M-x command for the current file.
- Unset items look as today (default folder / file glyph in the muted text colour).

## Non-goals

Icons per heading or per tag; uploading custom SVGs; icons in Emacs.

## Anti-goals

- Setting an icon must never risk a note's text: the only change to a file is its file-level property drawer, through
  the one save door (`org_store::save`), as one undoable edit when the file is open.
- No new kind of file written into the user's org folders.

## Approaches considered

1. **In the file's own property drawer** (`:ICON:`, `:COLOR:` in the file-level `:PROPERTIES:` drawer). Picked by the
   user: travels with the file through any move or sync, Emacs ignores unknown properties, org-roam files already have
   this drawer for `:ID:`. Cost: setting an icon edits the note.
2. One `.emacsnext.json` per folder: a move writes two files, which cannot be atomic together. Dropped (user).
3. One JSON at the root keyed by relative path: one write per change, syncs, but a move outside the app loses the
   icon and it is a new kind of file in the user's folder. Not picked.
4. emacsnext's own settings keyed by path: never touches notes, but does not sync. Used only for folders (below).

## Design

- **Files:** `:ICON:` holds an icon id from the fixed set (e.g. `scroll`, `search`, `feather`); `:COLOR:` holds a
  swatch name (`red`, `orange`, `yellow`, `green`, `teal`, `blue`, `purple`, `pink`, `gray`) or `#rrggbb`. An unknown
  id or colour is ignored (default look), never an error.
- **Folders** (they have no file): stored in emacsnext's app data (`AppData::write`, the existing writer), keyed by
  the folder's path relative to the index root; the app's own folder renames and moves carry the entry. *(Coordinator's
  call: keeps every write out of the user's folders; folders rarely move outside the app. Correct me if folder icons
  should sync too.)*
- **org-core:** a pure op that sets or removes a key in the file-level drawer: creates the drawer at the top when it
  is missing (after a BOM, keeping the file's line endings), replaces an existing value, removes the drawer when its
  last property goes. Checked against Emacs 30.2 goldens (`org-set-property` / `org-delete-property` with point
  before the first heading).
- **Writing:** an open file gets the splices through `Document::edit` (one undo step, autosave as usual); a closed file
  is read, changed and written through `org_store::save` with the hash check, as plan 5 does for closed files.
  Locked, lossy or protected files refuse with the usual message.
- **Index:** the file entry carries the two values from the file-level drawer so the sidebar draws without opening
  the file; a change re-indexes that one file.
- **Icon set:** a curated grid (about 40) from gpui-kit's built-in `IconName` set; colours from the theme's palette so
  they suit light and dark themes (a hex value is used as written).

## Left to the builder

Picker layout, the exact icon list, where the tab shows the icon.

## Size and risk

Small feature, but it writes user files and adds an org-core op, so: a short plan (about 3 tasks: core op with
goldens; index + sidebar + tab display; picker + writing + folder store), test-first, one Opus review before it lands.
Runs as its own loop beside plan 6.

## Addendum, 2026-11-22: heading icons (user: "each heading should have icon")

This lifts the first non-goal ("icons per heading"): the user asked for it.

- **Stored** in the heading's own property drawer as `:ICON:` and `:COLOR:`, same ids and swatches as files. Emacs
  ignores unknown properties. Writing a heading's drawer is plan 9 Task 2a's `set_property` / `remove_property`
  (Emacs goldens); this work builds that op first and plan 9 reuses it.
- **Shown** on the heading's sidebar row and as the heading's bullet in the editor, drawn in its colour (the bullet
  still narrows on click). A heading with no icon looks as today. *(Coordinator's call: the bullet is where a heading's
  mark already sits; say if the editor should keep the plain bullet.)*
- **Chosen** from the heading row's right-click menu and an M-x command for the heading at the caret, with the same
  picker; each click shows at once (#254's rule). An open file changes through `Document::edit` (one undo step); a
  closed file through the closed-file path and `org_store::save` with the hash check. A narrowed tab may change a
  heading inside the narrowed part; outside it refuses.
- **Not inherited:** a child heading does not take its parent's icon; files and headings are separate.
- **Row colours from the menu** (user, 2026-11-22 10:02: "right click menu should show you colors which would let you change row colors"): the sidebar right-click menu of a file, folder or heading shows the nine swatches and a "no colour" dot above "Icon and Colour…"; a click sets that item's colour through the same writes, shows at once and closes the menu. *(Coordinator's call: a coloured row tints its name as well as its icon, which changes the landed file and folder rows; say if only the icon should take the colour.)*
