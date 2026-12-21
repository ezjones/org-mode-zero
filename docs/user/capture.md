# Capture and Quick Capture

Org Mode Zero has two ways to capture notes into your Org folder:

- **In-app capture panel** (`C-c c` in Emacs, `Ctrl+Shift+C` in Windows, `Ctrl+Cmd+C` in macOS, or
  **File › Capture…**): opens an Org editor panel under the current tab.
- **Global Quick Capture** (`Ctrl+Alt+Space` on Linux and Windows, `Cmd+Shift+Space` on macOS):
  opens a small always-on-top window from any application without raising the main window.

Both share the same `capture_templates` from `settings.json`, the same safe filing engine, and
crash-safe draft storage.

## Capturing inside the app

Press `C-c c` (`M-x org-capture`). If `capture_default` is set in `settings.json` (default `"t"`,
Todo), that template opens right away; if `capture_default` is `""`, the template picker opens
first. You can also run `M-x org-capture-select` at any time to choose a template.

If the template contains interactive prompts (`%^{...}`, `%^g`), Org Mode Zero asks them in the
minibuffer first, then opens the capture panel with the expanded text.

Inside the capture panel (a full Org editor):

| Action | Emacs | Windows | macOS | Button |
|---|---|---|---|---|
| File to template target | `C-c C-c` | `Ctrl+Alt+C` | `C-c C-c` | **File it** |
| Refile to any heading | `C-c C-w` | `Ctrl+Shift+R` | `C-c C-w` | **Refile…** |
| Cancel (discard draft) | `C-c C-k` | `Escape` | `Escape` or `C-c C-k` | **Cancel** |

(Cancelling asks `Discard this capture?` if you changed the expanded text.)

## Configuring `capture_templates` in `settings.json`

Capture templates are shown read-only on the Settings page. To add or change templates, edit
`capture_templates` in `settings.json` (see [settings.md](settings.md) for where the file lives).

Every template object has these ten fields:

| Field | Type | Meaning |
|---|---|---|
| `key` | string | Short key used by `capture_default`, the picker, and `Alt+T <key>` in Quick Capture. |
| `name` | string | Display name shown in pickers and the panel header. |
| `entry` | string | Entry kind: `"entry"` (Org heading, re-leveled to fit under the target), `"item"` (list item, added to the first list in the target section), `"checkitem"` (checkbox list item, same placement), or `"plain"` (plain text at the start or end of the section body). |
| `target` | object | Where the entry is filed (see [Target types](#target-types) below). |
| `text` | string | Template text, with `%` escapes (see [Template escapes](#template-escapes)). |
| `prepend` | boolean | Insert at the beginning of the target instead of the end. |
| `empty_lines_before` | integer | Blank lines ensured before the entry (for `"entry"` and `"plain"`). |
| `empty_lines_after` | integer | Blank lines ensured after the entry (for `"entry"` and `"plain"`). |
| `immediate_finish` | boolean | File automatically right after expanding (and answering prompts) without keeping the panel open (ignored if the template contains an unsupported escape). |
| `jump_to_captured` | boolean | Open the target file and jump to the new entry after filing. |

### Built-in default templates

Out of the box, `capture_templates` defines `t` (Todo) and `d` (Daily):

```json
{
  "capture_default": "t",
  "capture_templates": [
    {
      "key": "t",
      "name": "Todo",
      "entry": "entry",
      "target": {
        "Headline": {
          "file": "tasks.org",
          "headline": "INBOX"
        }
      },
      "text": "* %?%i\n",
      "prepend": false,
      "empty_lines_before": 1,
      "empty_lines_after": 1,
      "immediate_finish": false,
      "jump_to_captured": false
    },
    {
      "key": "d",
      "name": "Daily",
      "entry": "entry",
      "target": {
        "Head": {
          "pattern": "dailies/%<%Y-%m-%d>.org",
          "head": ":PROPERTIES:\n:ID:       ${id}\n:END:\n#+title: %<%Y-%m-%d>\n\n"
        }
      },
      "text": "* %<%H:%M> %?\n",
      "prepend": false,
      "empty_lines_before": 0,
      "empty_lines_after": 0,
      "immediate_finish": false,
      "jump_to_captured": false
    }
  ]
}
```

### Target types

All target file paths must be relative `.org` paths inside your Org root (no `..`, no absolute
paths, no dot-folders). Capture never creates missing folders.

| Target JSON | Behaviour |
|---|---|
| `{"File": {"file": "inbox.org"}}` | Appends at the end of `inbox.org` (or before the first heading when `"prepend": true`). File must already exist. |
| `{"Headline": {"file": "tasks.org", "headline": "INBOX"}}` | Files under the first heading at any level matching `headline` (case-insensitive, ignoring `[n/m]` / `[n%]` cookies). Creates `* INBOX` at the end of the file if no matching heading exists. File must already exist. |
| `{"Olp": {"file": "projects.org", "path": ["Work", "Inbox"]}}` | Walks a nested outline path (`* Work` → `** Inbox`, case-insensitive). Refuses if any heading in the path is missing. File must already exist. |
| `{"Datetree": {"file": "journal.org"}}` | Files under today's `YYYY` / `YYYY-MM Month` / `YYYY-MM-DD Day` date tree, creating any missing headings in chronological order. File must already exist. |
| `{"Head": {"pattern": "dailies/%<%Y-%m-%d>.org", "head": "..."}}` | Expands date escapes and `${id}` in `pattern` and `head`. If the file does not exist yet, creates it with `head` followed by the entry (its parent folder, such as `dailies/`, must already exist). If the file already exists, appends or prepends to it like `File`. |

Example of a journal date-tree template and a meeting note template with prompts:

```json
{
  "key": "j",
  "name": "Journal",
  "entry": "entry",
  "target": { "Datetree": { "file": "journal.org" } },
  "text": "* %<%H:%M> %^{Title}\n%?\n",
  "prepend": false,
  "empty_lines_before": 0,
  "empty_lines_after": 0,
  "immediate_finish": false,
  "jump_to_captured": false
},
{
  "key": "n",
  "name": "Note",
  "entry": "entry",
  "target": { "Olp": { "file": "notes.org", "path": ["Inbox", "Quick"] } },
  "text": "* %^{Topic} %^g\nCreated: %U\nFrom: %a\n%?\n",
  "prepend": true,
  "empty_lines_before": 1,
  "empty_lines_after": 0,
  "immediate_finish": false,
  "jump_to_captured": false
}
```

## Template escapes

Values inserted by escapes or prompt answers are inserted literally and never re-expanded.

### Cursor, context, and timestamps

| Escape | Expands to |
|---|---|
| `%?` | Initial cursor position after expansion (defaults to the end of the text). |
| `%%` | Literal `%`. |
| `%i` | Currently selected text in the active editor (empty if nothing is selected, or in Quick Capture). |
| `%a` | Org link (`[[file:...]]` or `[[file:...::*Heading]]`) to the active editor's file and heading (in Quick Capture, the last focused file/heading in the main window). |
| `%c`, `%x` | Current clipboard text. |
| `%f` | Active file's basename (e.g. `notes.org`). |
| `%F` | Active file's full path. |
| `%n` | Current OS user name (`USER` or `USERNAME` environment variable). |
| `%t` | Active date stamp: `<YYYY-MM-DD Day>`. |
| `%T` | Active date+time stamp: `<YYYY-MM-DD Day HH:MM>`. |
| `%u` | Inactive date stamp: `[YYYY-MM-DD Day]`. |
| `%U` | Inactive date+time stamp: `[YYYY-MM-DD Day HH:MM]`. |
| `%<fmt>` | Custom date/time formatted with a `strftime` subset (English names): `%Y`, `%y`, `%m`, `%d`, `%e`, `%H`, `%M`, `%S` (always `00`), `%a`, `%A`, `%b`, `%B`, `%j`, `%F`, `%T` (`HH:MM:00`), `%R`, `%%`. Unknown specifiers stay literal. |
| `${id}` | Generated v4-style UUID. Supported in `Head` target `pattern` and `head` strings only. |

### Prompts and back-references

| Escape | Behaviour |
|---|---|
| `%^{Label}` | Prompts for text before opening the panel (or shows a text field in Quick Capture). |
| `%^{Label\|default}` | Same, pre-filled with `default` (used if left empty). |
| `%^{Label\|a\|b\|c}` | Picker with two or more choices (`a` is the default; free text is still accepted). |
| `%\1` .. `%\9` | Repeats the answer to the Nth `%^{...}` prompt (`%^g`/`%^G` are not counted). Unmatched references stay literal. |
| `%^g`, `%^G` | Prompts for colon-separated tags (formatted as `:tag1:tag2:` if non-empty; shown as clickable tag chips in Quick Capture). |

### Date prompts (`%^t`, `%^T`, `%^u`, `%^U`)

- **In Quick Capture:** supported as interactive Date fields with live Org date parsing (e.g.
  `tomorrow`, `+3d`, `2026-12-25`, or blank for today), producing `<...>` for `%^t`/`%^T` and
  `[...]` for `%^u`/`%^U`.
- **In the in-app capture panel (`C-c c`):** not yet supported; they stay literal and the panel
  reports `Not supported: %^t` until replaced.

### Never supported (by design)

Org Mode Zero never runs Lisp or reads arbitrary files during capture:

- `%(sexp)` (Emacs Lisp evaluation)
- `%[file]` (inserting a file's contents)
- `%^C`, `%^L` (kill-ring/link prompts)

If a template contains any of these, they stay literal, the panel header reports
`Not supported: ...`, and filing is refused.

## How filing protects your files

- **Target open in a tab:** the entry is inserted into the live buffer as a single undo step (a new
  heading arrives folded). If the buffer was clean, it is saved automatically; if the buffer already
  had unsaved edits, Org Mode Zero leaves it unsaved (`Captured to <file> (unsaved: the file has
  other changes)`) so unrelated edits are never flushed silently. Filing refuses if the target is
  narrowed outside the insertion point, read-only, locked, or conflicted.
- **Target closed on disk:** Org Mode Zero reads the file once off the UI thread, checks for Emacs
  `.#` locks and UTF-8 validity, and writes atomically through `org_store::save` with a BLAKE3 hash
  check. If anything changed on disk or a lock is present, filing refuses and keeps the capture
  panel open with your text untouched.

## Refiling from the capture panel

Press `C-c C-w` (Emacs/macOS), `Ctrl+Shift+R` (Windows), or click **Refile…** in the panel header to
file the capture under any file or heading in your Org folder instead of the template's default
target.

- Works for `"entry"` templates only (matching Org).
- Lists destinations across **every indexed file** in the root folder.
- Uses the same safety checks as `C-c C-c`. Cancelling the picker leaves the panel open as it was.

## Crash-safe drafts

While you type in the capture panel, Org Mode Zero writes your draft atomically to
`capture-draft.json` in the app data folder 500 ms after your last edit.

- When you press `C-c C-c`, the draft is written synchronously with the target file recorded before
  filing starts.
- If filing is refused or fails, the draft stays on disk and the panel stays open.
- Once filing succeeds (or you cancel), `capture-draft.json` is deleted.
- If Org Mode Zero crashes or exits while a panel capture is open, the next startup asks
  `Resume the unfinished capture?` (or `Resume the unfinished capture? It may already be in <file>`
  if the crash happened mid-filing). Answering `yes` restores the panel with your text and cursor;
  `no` discards the draft.

Quick Capture shares the same `capture-draft.json` slot with an owner flag so an active panel
capture and a waiting Quick Capture draft never overwrite each other. When a Quick Capture draft is
interrupted right after a write, reopening checks the target file's BLAKE3 hash to detect whether
the entry already landed.

## Global Quick Capture

Press the global hotkey from any app while Org Mode Zero is running to pop up a small always-on-top
capture window. The main Org Mode Zero window stays where it is and is never raised unless you click
**Open** on the confirmation toast.

- **Default hotkey:** `Ctrl+Alt+Space` on Linux and Windows, `Cmd+Shift+Space` on macOS.
- **Changing or disabling it:** set `quick_capture_key` on the Settings page or in `settings.json`
  (e.g. `"ctrl-alt-space"`, `"cmd-shift-space"`). It must be a single key stroke with at least one
  modifier (`ctrl`, `alt`, `shift`, `cmd`); set it to `""` to disable the global hotkey.
- **Linux Wayland note:** system-wide global hotkeys require X11. On a Wayland session
  (`WAYLAND_DISPLAY` set), Org Mode Zero does not register the global key and capture stays inside
  the app (`C-c c`).

### Using the Quick Capture window

1. **One-line mode (default):** opens on `capture_default` (or the first template). Type your note
   and press `Enter` to file immediately.
2. **Full form (`Tab`):** expands the window to show:
   - Template tabs along the top.
   - A **Target** search box that filters files and headings across your Org folder so you can
     override the template's target for this entry.
   - **State** (TODO keyword chips) and **Priority** fields automatically when an `"entry"`
     template's heading line starts with a TODO keyword.
   - Fields for every `%^{...}` prompt, `%^g` tag chips, and `%^t`/`%^u` date prompt (with live
     parsed date preview).
   - An **Org text** fold-out showing the exact Org markup that will be filed.
   - A **File** button (or press `Enter` in the Body field).
3. **Switching templates:** press `Alt+T` followed by a template's `key` (or click a tab in full
   mode). Switching drops text typed in the previous template.
4. **Hiding without losing text:** press `Esc`, press the global hotkey again, or switch focus to
   another window. Any edits are saved to `capture-draft.json` and restored the next time you open
   Quick Capture.
5. **Confirmation toast:** after filing, a brief popup confirms the target file with two buttons:
   - **Open:** raises the main window and jumps straight to the new entry.
   - **Undo:** removes the captured entry (one undo step if the file is open and unchanged since
     capture, or restores the previous bytes through `org_store::save` if the file is closed and
     unchanged on disk).
