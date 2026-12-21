# Settings and `settings.json`

Most settings can be changed live on the Settings page (**File › Settings**, or `M-x settings`, or
`M-x customize-variable`). Every setting is stored in `settings.json` inside the app data folder,
which you can also edit by hand (restart the app to pick up manual edits).

## Where `settings.json` lives

| System | Default app data folder |
|---|---|
| **Linux** | `~/.local/share/orgzero/` (or `$XDG_DATA_HOME/orgzero/`) |
| **Windows** | `%LOCALAPPDATA%\orgzero\` |
| **macOS** | `~/Library/Application Support/orgzero/` |

Pass `--data-dir <folder>` to `orgzero` to use a different app data folder for a run. Org Mode Zero
refuses a data folder placed inside (or equal to) your Org root or a protected Org folder (`~/org`,
`~/Documents/org`, etc.).

### How `settings.json` is saved

- **Unknown keys survive:** keys Org Mode Zero does not recognise are kept across saves.
- **Invalid JSON is never clobbered:** before saving from the UI, Org Mode Zero re-reads
  `settings.json`. If the file exists and has a JSON syntax error, the save is refused and your file
  is left untouched.
- **Missing keys take defaults:** a partial `settings.json` only needs the keys you want to
  override.

### Other files in the app data folder

Everything in the app data folder besides `settings.json` and any custom export templates in
`templates/` (see [templates.md](templates.md)) is cache or UI state and can be deleted safely:

- `index-<hash>.json` — folder index cache (rebuilt automatically on launch).
- `view-state.json` — remembered folds and open tabs per file.
- `minibuffer-history.json` — minibuffer and file prompt history.
- `folder-styles.json` — sidebar folder icons and colours.
- `export-dirs.json`, `export-templates.json`, `reader-places.json` — remembered export folders,
  per-file template choices, and reader scroll positions.
- `capture-draft.json` — active or interrupted capture draft (see [capture.md](capture.md)).

## Key presets

Set `"preset"` to `"emacs"` (default), `"windows"`, or `"macos"`. All three presets come from one
binding table (`crates/en-ext/src/lib.rs`) and can be switched live on the Settings page.

- Open **Help › Keyboard Shortcuts** (`M-x describe-bindings`) or scroll the **Keys** section of the
  Settings page to see every binding for your active preset.
- `M-x describe-key` shows which command a key sequence runs; `M-x describe-command` shows a command's
  keys.

## Themes and motion

### Themes

`"theme"` accepts `"system"` (default) or any of the ten built-in Doom theme IDs:

| Theme ID | Display name | Mode |
|---|---|---|
| `doom-molokai` | Doom Molokai | Dark (default dark) |
| `doom-one` | Doom One | Dark |
| `doom-one-light` | Doom One Light | Light (default light) |
| `doom-vibrant` | Doom Vibrant | Dark |
| `doom-nord` | Doom Nord | Dark |
| `doom-gruvbox` | Doom Gruvbox | Dark |
| `doom-dracula` | Doom Dracula | Dark |
| `doom-solarized-dark` | Doom Solarized Dark | Dark |
| `doom-solarized-light` | Doom Solarized Light | Light |
| `doom-tokyo-night` | Doom Tokyo Night | Dark |

When `"theme"` is `"system"`, Org Mode Zero follows the OS appearance and picks `"theme_dark"` in
dark mode or `"theme_light"` in light mode. An unknown theme ID falls back to `doom-molokai` (dark)
or `doom-one-light` (light) while staying in `settings.json`. (Legacy `"scheme"` values `"system"`,
`"dark"`, and `"light"` migrate automatically when `"theme"` is absent.)

### Motion

Animations are paint-only (they never delay input or layout). `"motion"` accepts:

| Value | Behaviour |
|---|---|
| `"system"` | Default. Follows the OS reduce-motion preference (reduced if enabled, full otherwise). |
| `"full"` | All fold, move, sidebar, tab, and pane animations enabled. |
| `"reduced"` | Short fades only; no sliding or spatial motion. |
| `"off"` | No animations. |

**File › Reduce Motion** (`M-x motion-reduce-toggle`) switches quickly between full and reduced
motion.

## Complete reference of `settings.json` keys

### Appearance

| Key | Type | Valid values / range | Default | Notes |
|---|---|---|---|---|
| `theme` | string | `"system"` or a Doom theme ID above | `"system"` | Can also be changed with `M-x load-theme`. |
| `theme_dark` | string | Any Doom theme ID | `"doom-molokai"` | Used when `theme` is `"system"` and the OS is dark. |
| `theme_light` | string | Any Doom theme ID | `"doom-one-light"` | Used when `theme` is `"system"` and the OS is light. |
| `text_size` | number | `12.0`–`28.0` (px, clamped) | `16.0` | Editor text size. |
| `measure_px` | number | Positive number in px (UI stepper: `480`–`1200`) | `667.0` | Maximum width of the editor text column. |
| `font_text` | string | Installed font family name, or `""` | `""` | Prose and headings in a file; `""` uses the theme's default. |
| `font_mono` | string | Installed font family name, or `""` | `""` | Code, blocks, tables, and drawers; `""` uses the theme's default. |
| `font_ui` | string | Installed font family name, or `""` | `""` | Menus, sidebar, tabs, agenda, and quick capture; `""` uses the theme's default. |
| `show_markup` | boolean | `true` / `false` | `false` | Show raw Org stars and unscaled headings. |
| `show_menu_bar` | boolean | `true` / `false` | `true` | Show menu titles in the title bar (`F10` / `Alt` still opens them when hidden). |
| `dim_inactive_panes` | boolean | `true` / `false` | `true` | Dim split panes that are not focused. |
| `fade` | boolean | `true` / `false` | `false` | In zen mode, dim paragraphs outside the caret's paragraph. |
| `minibuffer_rows` | integer | `5`–`30` (clamped) | `15` | Maximum candidate rows shown in the minibuffer. |
| `minibuffer_reverse` | boolean | `true` / `false` | `true` | List candidates above the prompt with the best match nearest it. |
| `cursor_style` | string | `"bar"`, `"block"`, `"hollow"`, `"underline"` | `"bar"` | Focused caret shape (unfocused editors always show a hollow box). |
| `cursor_blink` | string | `"off"`, `"blink"`, `"smooth"`, `"phase"`, `"expand"` | `"off"` | Stored in settings; has no runtime effect yet. |
| `cursor_smooth` | boolean | `true` / `false` | `false` | Stored in settings; has no runtime effect yet. |

### Keys

| Key | Type | Valid values / range | Default | Notes |
|---|---|---|---|---|
| `preset` | string | `"emacs"`, `"windows"`, `"macos"` | `"emacs"` | Active key-binding preset. Unknown values fall back to `"emacs"`. |
| `which_key` | boolean | `true` / `false` | `true` | Show available follow-up keys after a prefix key (such as `C-c`). |
| `which_key_delay_ms` | integer | Milliseconds (UI stepper: `200`–`900`) | `800` | Wait time after a prefix key before hints appear. |

### Files, links, and TODOs

| Key | Type | Valid values / range | Default | Notes |
|---|---|---|---|---|
| `root` | string | Folder path | `<home>/org` | Default Org folder. Overridden for one session by `--root <dir>`. |
| `autosave` | boolean | `true` / `false` | `true` | Save dirty buffers 2 s after the last edit, on window blur, tab close, and quit. |
| `follow_link_narrows` | boolean | `true` / `false` | `false` | Narrow the tab to the heading a followed link lands on. |
| `link_previews` | boolean | `true` / `false` | `true` | Show a preview card when hovering over a link. |
| `link_preview_delay_ms` | integer | Milliseconds (`0` = immediate; UI stepper: `0`–`2000`) | `400` | Hover delay before the link preview card opens. |
| `todo_keywords` | string | Org `#+TODO:` sequence syntax (e.g. `"TODO(t) NEXT(n) \| DONE(d!)"`) | `"TODO \| DONE"` | Default TODO keywords for files without a `#+TODO:` line. |
| `todo_log_done` | string | `"none"`, `"time"`, `"note"` | `"none"` | What to record when an entry moves to a DONE state (`org-log-done`). Per-file `#+STARTUP:` (`logdone`, `lognotedone`, `nologdone`) overrides this. |
| `todo_log_into_drawer` | boolean | `true` / `false` | `false` | Put state-change log entries into a `:LOGBOOK:` drawer (`org-log-into-drawer`). |
| `todo_faces` | object | Map of keyword string to `#rrggbb` hex or named colour (`red`, `yellow`, `magenta`, `gray`/`grey`, `dark gray`/`dark grey`/`darkgray`/`darkgrey`, `green`, `blue`, `cyan`, `orange`, `white`, `black`; case-insensitive) | `{"TODO": "red", "SELECT": "yellow", "WAITING": "magenta", "DONE": "gray", "CANCELED": "dark gray"}` | Edit in `settings.json`. Entries with unknown colour names are skipped. |

### Agenda

| Key | Type | Valid values / range | Default | Notes |
|---|---|---|---|---|
| `agenda_plain_timestamps` | boolean | `true` / `false` | `true` | Include plain active `<...>` timestamps inside heading bodies in the agenda. Changing it re-indexes the folder. |
| `agenda_default` | string | `"a"` (week agenda), `"t"` (TODO list), `"m"` (tags/property match), or `""` (dispatcher) | `"a"` | What `C-c a` (`org-agenda`) opens immediately. Edit in `settings.json`. |
| `agenda_files` | array of strings | Paths relative to `root` (files or folders) | `[]` | Empty includes every indexed `.org` file. Edit in `settings.json`. |
| `agenda_exclude` | array of strings | Folder paths relative to `root` | `[]` | Folders skipped by the agenda. Edit in `settings.json`. |
| `todo_saved_views` | array of objects | Saved filter presets for the TODOs view | `[]` | Managed from the TODOs view or edited in `settings.json`. Each object supports `name` (string), `keywords` (array), `priorities` (`"A"`, `"B"`, `"C"`, `"none"`), `when` (`"any"`, `"overdue"`, `"today"`, `"this-week"`, `"no-date"`), `files` (array), `all_tags` (array), `text` (string), `show_done` (bool), `group` (`"priority"`, `"file"`, `"state"`, `"tag"`, `"none"`). |

### Behaviour and capture

| Key | Type | Valid values / range | Default | Notes |
|---|---|---|---|---|
| `tab_fold` | string | `"toggle"`, `"org"` | `"toggle"` | `"toggle"` opens/closes only that heading level; `"org"` cycles folded → children → subtree. |
| `motion` | string | `"system"`, `"full"`, `"reduced"`, `"off"` | `"system"` | Animation level (see [Motion](#motion)). |
| `stats_panel` | boolean | `true` / `false` | `true` | Show the Writing Stats section inside the right-hand properties panel. |
| `refile_scope` | string | `"file"`, `"folder"` | `"file"` | Whether `org-refile` lists headings from the current file only or from every indexed file. |
| `capture_templates` | array of objects | Capture template objects (see [capture.md](capture.md)) | Todo (`t`) and Daily (`d`) | Read-only on the Settings page; edit in `settings.json`. |
| `capture_default` | string | A template's `key`, or `""` | `"t"` | Template `C-c c` opens immediately; `""` shows the template picker. Edit in `settings.json`. |
| `quick_capture_key` | string | Single modified stroke (e.g. `"ctrl-alt-space"`, `"cmd-shift-space"`), or `""` to disable | `"ctrl-alt-space"` (Linux/Windows), `"cmd-shift-space"` (macOS) | System-wide Quick Capture hotkey. Requires X11 on Linux (unavailable on Wayland). |

### Sidebar, panels, and startup

| Key | Type | Valid values / range | Default | Notes |
|---|---|---|---|---|
| `default_fold` | string | `"overview"`, `"content"`, `"showall"`, `"showeverything"`, or `"show<N>levels"` (e.g. `"show2levels"`) | `"overview"` | How a file opens when it has neither a remembered fold state nor a `#+STARTUP:` keyword. |
| `sidebar_visible` | boolean | `true` / `false` | `true` | Whether the left sidebar is shown. |
| `sidebar_w` | number | `160.0`–`480.0` (px, clamped) | `260.0` | Sidebar tree width. |
| `sidebar_counts` | string | `"off"`, `"headings"`, `"words"` | `"off"` | Count shown beside files and folders in the sidebar. |
| `sidebar_open` | array of strings | Row keys | `[]` | Expanded sidebar rows, saved automatically when the window closes. |
| `panel_open` | boolean | `true` / `false` | `false` | Whether the right-hand properties panel is open. |
| `sidebar_view` | string | `"tree"`, `"cards"` | `"tree"` | The cards/library view is currently hidden in the UI, so saved `"cards"` loads as `"tree"`. |
| `library_w` | number | `140.0`–`360.0` (px, clamped) | `200.0` | Library column width when using cards view. |
| `cards_w` | number | `180.0`–`560.0` (px, clamped) | `280.0` | Files column width when using cards view. |

## Example `settings.json`

```json
{
  "root": "/home/alice/notes",
  "preset": "emacs",
  "theme": "system",
  "theme_dark": "doom-tokyo-night",
  "theme_light": "doom-one-light",
  "text_size": 16.0,
  "tab_fold": "org",
  "refile_scope": "folder",
  "autosave": true,
  "motion": "system",
  "todo_keywords": "TODO(t) NEXT(n) WAITING(w) | DONE(d!) CANCELED(c@)",
  "todo_log_done": "time",
  "todo_log_into_drawer": true,
  "agenda_files": ["tasks.org", "projects"],
  "agenda_exclude": ["archive"],
  "capture_default": ""
}
```
