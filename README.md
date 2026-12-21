<p align="center"><img src="website/brand/org-mode-zero-readme.jpg" alt="Org Mode Zero" width="580"></p>

<h1 align="center">Org Mode Zero</h1>

<p align="center"><b>Same taste. Zero Emacs.</b></p>

<p align="center">
Org mode without Emacs: a fast, GPU-drawn desktop editor and organiser for your plain <code>.org</code> files,<br>
written in Rust on <a href="https://www.gpui.rs">GPUI</a>. Free for Windows, Linux and macOS.
</p>

<p align="center">
<a href="https://ezjones.github.io/org-mode-zero/"><b>Website</b></a> ·
<a href="https://github.com/ezjones/org-mode-zero/releases"><b>Download</b></a> ·
<a href="#build-from-source">Build from source</a>
</p>

![The editor: the folder sidebar on the left, an Org outline with TODO headings on the right](website/screenshots/editor-light.png)

> **Pre-release.** Org Mode Zero is young. Back up your notes before you point it at them.

## All of the Org, none of the Emacs

| What is in the can | What we left out |
|---|---|
| Plain `.org` files on disk: no lock-in, no hidden database. | No Emacs to install, no packages to manage, no `init.el` to maintain. |
| Outlines, folding, narrowing, refiling, TODO logging, dates, priorities and tables, checked against Emacs 30.2. | No dropped frames on multi-megabyte files: a scroll or caret frame takes about 1 ms of a 16 ms budget. |
| An Emacs key preset for every command, beside Windows and macOS presets. | No setup before the first line: unpack one app, open your folder, write. |

## Read the label

Every can of Org Mode Zero lists what is inside. The numbers are measured, not rounded for taste: they are
release-build medians, and the method is in [`docs/perf.md`](docs/perf.md).

<table>
<tr>
<td width="40%"><img src="website/brand/ad-beach.jpg" alt="A black soda can labelled Org Mode Zero standing in the surf on a beach"></td>
<td>

| Org Facts: 1 folder of `.org` files | |
|---|---:|
| **Emacs** | **0 g** |
| &nbsp;&nbsp;Emacs Lisp | 0 lines |
| &nbsp;&nbsp;`init.el` | 0 |
| **Database** | **0** |
| &nbsp;&nbsp;Import step | 0 |
| **Bytes rewritten that you did not touch** | **0** |
| **Plain `.org` files** | **100 %** |
| Parse a 1.87 MB file | 3.7 ms |
| Scroll frame, 3.5 MB journal | 0.8–1.2 ms |
| Cold index, 537 files | 34 ms |

**Ingredients:** Rust, GPUI, your own `.org` files, Emacs key bindings (optional), Windows and macOS key
bindings, ten Doom themes, GPL-3.0-or-later.

**Contains no:** Emacs, Lisp, database. May contain traces of `C-c C-c`. Please recycle your `init.el`.

</td>
</tr>
</table>

## Look inside the can

| The week agenda | The reader and export |
|---|---|
| ![The week agenda: a card per day, with deadlines and overdue items](website/screenshots/agenda-week-light.png) | ![The reader: the exported document beside its source](website/screenshots/reader-export.png) |
| **The same week, dark** | **The editor, dark** |
| ![The week agenda in a dark theme](website/screenshots/agenda-week-dark.png) | ![The editor in a dark theme](website/screenshots/editor-dark.png) |

## Find anything in the folder as you type

One search window covers every file. Type a few letters and the matches narrow with each key; the note
itself is shown beside the list before you open it.

![A short clip: text search opens, the word garden is typed, the matches narrow and one is opened](website/screenshots/search.gif)

- **Four sources, one window.** Text, headings, files and open tabs. `Tab` moves between them without
  retyping.
- **See it before you go.** The pane on the right shows the match in place, drawn as Org with its headings
  and folds.
- **From the title bar or a key.** `C-\` searches text, `M-r` headings, `C-c s` files; in the Windows
  preset `Ctrl+Shift+F`, `Ctrl+T` and `Ctrl+P`.
- **It never blocks typing.** Large searches run in the background, and an old answer is dropped when you
  type on.

## Capture from anywhere

Press `Ctrl+Alt+Space` in any app and a small capture window opens on top of what you are doing. Type the
thought, press `Enter`, and it is filed in your Org folder. The main window stays where it is.

![The quick capture window on a desktop wallpaper: one line to type in (the wallpaper is drawn for the picture)](website/screenshots/quick-capture-desktop.jpg)

- **One line, or the whole form.** `Tab` opens the template's fields: target, tags, dates, TODO keyword
  and priority.
- **Filed where the template says.** Or pick any file or heading as the target first. `Alt+T` switches
  template.
- **Nothing is lost.** `Esc` hides the window and keeps your draft. A filed note can be opened or undone
  from the confirmation.

Org Mode Zero has to be running. The key is a setting; a system-wide key is not available on Wayland, where
capture stays inside the app (`C-c c`).

## Or capture without leaving the page

Inside the app, `C-c c` (`Ctrl+Shift+C` on Windows) opens a capture panel under the text you are reading.
Write the entry as Org, press `C-c C-c`, and it is filed where the template says.

![The capture panel under the editor, titled Capture: Todo with its target, holding a TODO entry](website/screenshots/capture-panel.png)

- **Templates like Org's.** A heading in a file, an outline path, a date tree, or a daily file that is made
  when it is missing. Todo and Daily come set up.
- **Change your mind.** `C-c C-w` picks another target before filing; `C-c C-k` cancels. The header has
  the same three as buttons.
- **A real Org editor.** The panel is the same editor as the page: TODO keywords, tags, dates and lists
  work while you type.
- **Careful with your files.** Capture only adds text. Into an open file it changes the buffer; a closed
  file is written only if it is unchanged on disk and not locked by Emacs.

## Refile by dragging in the sidebar

The sidebar holds the outline of every file. Drag a heading onto another heading and it is filed under
it; the text moves in the open buffer at once, cut from the old place and written at the new one.

![A short clip: the heading Paint the panels is dragged in the sidebar and dropped on Website refresh](website/screenshots/sidebar-refile.gif)

- **Three kinds of drop.** On a heading to file under it, between two headings to reorder, or on a file to
  put it at that file's top.
- **Across files, never lost.** The subtree is written to the target file before it is removed from the
  source.
- **One undo step.** A move is a single step in the buffer; a subtree keeps its fold state.
- **Refused, not guessed.** A file with an Emacs lock or an unresolved conflict is not touched. By
  keyboard, `C-c C-w` refiles the heading at point.

## Drag a tab into a side pane

Pick up a tab and move it toward a side of a pane. A shaded frame shows where it will land before you let
go; drop it and the pane splits there.

![A short clip: a tab is dragged to the right half of a pane and opens in its own pane](website/screenshots/panes-drag.gif)

- **You see it first.** The frame covers the half the tab will take. Move away and nothing changes.
- **Or drop on a tab strip.** The tab moves into that pane, at that place among its tabs.
- **One buffer, two views.** The same file in two panes follows every edit, and each pane keeps its own
  folds and narrowing.
- **In Emacs** the same move is `C-x 3`, `C-x o`, `C-x b` and a buffer name. Those keys work here too, and
  `C-x 4 f` opens a file in the other pane.

## Narrow to a heading, Tab to fold

Hover a heading and a dot appears beside it. Click it and the view narrows to that heading and its
subtree. The dot stays filled while you are inside; a click on it widens again.

![A short clip: the dot beside a heading is clicked to narrow to it, then clicked again to widen](website/screenshots/narrow.gif)

- **The same dot in the sidebar.** Every heading row there has it at its right end.
- **By key.** `C-x n s` narrows and `C-x n w` widens; in the Windows preset `Ctrl+Shift+N` and
  `Ctrl+Shift+W`.
- **Tab opens and closes a heading.** `Shift+Tab` cycles the whole file: top headings, all headings,
  everything. The `tab_fold` setting gives Org's three-step `Tab` cycle instead.
- **Remembered.** Folds are kept per file between sessions; each pane has its own folds and narrowing.

![A short clip: Shift+Tab folds the file to its top headings, Tab opens and closes one, Shift+Tab cycles on](website/screenshots/fold.gif)

## Count the words while you write

The properties panel sits at the right of the page. It shows the properties of the heading you are in and,
under them, the writing stats: words, characters and reading time for the file and for that heading.

![An essay beside the properties panel: 366 words of at least 600 for the file, 139 of at least 150 for the heading, each with a ring](website/screenshots/writing-stats.png)

- **Word goals with a ring.** Put `#+WORD_GOAL: 600` in a file, or a `WORD_GOAL` property on a heading, and
  a ring fills as you get there.
- **Counts prose, not markup.** Keywords, drawers, planning lines, comments and source blocks are left out;
  a link counts as the text you see.
- **The selection too.** Select a passage and its own count joins the list.
- **One key.** `C-c p` shows and hides the panel; `Ctrl+I` in the Windows preset, `Cmd+I` on macOS.

## Same taste: the Org you already know, checked against Emacs

Org's own behaviour is the specification. More than 600 before-and-after cases are produced by running
Emacs 30.2, and Org Mode Zero has to give the same text for each one. The commands keep Org's names and, in
the Emacs preset, Org's keys.

| What | Org command | Emacs preset | Emacs 30.2 cases |
|---|---|---|---:|
| Outline editing and refile | `org-do-promote` · `org-move-subtree-up` · `org-refile` | `M-←/→` `M-↑/↓` `C-c C-w` | 30 |
| TODO states and state-change logging | `org-todo` | `C-c C-t` | 26 |
| Repeating tasks (`+1w`, `.+1d`, `++1m`) | `org-todo` on a repeater | same keys | 54 |
| Scheduling, deadlines and timestamps | `org-schedule` · `org-deadline` · `org-timestamp` | `C-c C-s` `C-c C-d` `C-c .` | 163 |
| Lists, checkboxes and cookies | `org-ctrl-c-ctrl-c` · `org-toggle-checkbox` | `C-c C-c` | 66 |
| Tables | `org-table-create-or-convert-from-region` | `TAB` <code>C-c &#124;</code> | 143 |
| Properties and drawers | property drawers, file keywords | same keys | 53 |
| Capture templates | `org-capture` | `C-c c` | 65 |
| Agenda: day, week, month, TODO list, match | `org-agenda` · `org-todo-list` · `org-tags-view` | `C-c a` | 28 |
| Export structure | `org-export-preview` | `C-c C-e` | 16 |

Where Org Mode Zero differs from Org on purpose, the difference is listed in the test suite with its reason.
Not there yet: clock reports, sorting, column view and running source blocks. Links and blocks
never execute anything. A fuller table is [below](#compared-with-org-mode-in-emacs).

## Zero Emacs does not mean zero Emacs keys

`M-x` opens a minibuffer with every command under the name Emacs gives it, its key beside it. Type `org-`
and the list is the one you expect.

![A short clip: M-x opens the command list, org-agenda is typed and Enter opens the agenda](website/screenshots/mx.gif)

- **The keys in your fingers.** `C-x C-f` `C-x b` `C-x C-s` `C-s` `C-g`, the kill ring with `C-w` `M-w`
  `C-y` `M-y`, and windows with `C-x 2` `C-x 3` `C-x o` `C-x 0` `C-x 1`.
- **Buffers behave like buffers.** One file in two panes is one buffer with two views. Each view has its
  own point, mark, folds and narrowing; undo belongs to the buffer.
- **Keep Emacs open beside it.** Org Mode Zero respects Emacs `.#` lock files and notices edits made elsewhere
  before it saves, so both can work on the same folder.

## Refreshingly fast, and measured

Styling and inline parsing run only for the rows on screen. Every figure is a release-build median,
measured on a real 537-file Org folder and a generated 3.5 MB journal (method and machine in
[`docs/perf.md`](docs/perf.md)).

| Operation | Corpus | Measured | Budget |
|---|---|---:|---:|
| Parse an `.org` file | 1.87 MB single file | 3.7 ms | < 20 ms |
| Scroll and caret frame | 3.50 MB journal | 0.8–1.2 ms | < 16 ms |
| Global fold cycle | 3.50 MB journal | 5.4 ms | < 50 ms |
| Cold folder index | 537 files · 20 MB | 34 ms | < 2,000 ms |
| Warm folder index | 537 files · cached | 16–20 ms | < 2,000 ms |
| Text search, per query | 537 files · 18.7 MB | 2.4–21 ms | < 50 ms |

## Nothing artificial: your files stay untouched

Your `.org` files are the truth. Org Mode Zero never rewrites your text from a model of it.

- **Only what you changed.** An edit is a list of byte splices on the file's own text. Bytes you didn't
  touch stay exactly as they were: spacing, line endings (LF or CRLF), a UTF-8 BOM, odd markup.
- **No database, no import.** The folder index and the fold memory are caches in the app data folder, and
  they can be deleted at any time.
- **Nothing to convert back.** Edit the same files in Emacs, a phone app or `git`.
- **Saves cannot be half done.** A save goes to a temporary file, is flushed to disk and then renamed over
  the target. A change made elsewhere is caught by hash before the save, and an Emacs `.#` lock is
  respected.
- **No lossy saves.** A file that is not UTF-8 opens read-only and is never saved.

More in [Safety](#safety).

## Crack one open

Download a build from the [releases page](https://github.com/ezjones/org-mode-zero/releases), or build
from source as below. No deposit, no refill.

| System | File | To run it |
|---|---|---|
| **Windows 10/11** (x64) | `orgzero-<version>-windows-x64.zip` | Unzip and run `orgzero.exe`. The build isn't signed, so SmartScreen will warn: choose *More info*, then *Run anyway*. |
| **Linux** (x64) | `orgzero-<version>-linux-x64.AppImage` | `chmod +x` it and run it. Needs Vulkan, and Wayland or X11. `--cli` as the first argument runs the command-line tool. |
| **Linux** (x64), tarball | `orgzero-<version>-linux-x64.tar.gz` | Unpack and run `./orgzero`. Needs a recent distribution (glibc 2.39 or newer). |
| **macOS** (Apple silicon) | `orgzero-<version>-macos-arm64.dmg` | Open it and drag Org Mode Zero to Applications. Built on a GitHub runner and never run on a real Mac, so expect rough edges. It isn't signed with a developer identity: allow it in *System Settings › Privacy & Security*. |

`SHA256SUMS` in each release lists the checksums.

### Build from source

The toolchain is pinned in `rust-toolchain.toml` (install it with [rustup](https://rustup.rs)).

```sh
PATH=$PWD/tools/cargo-shim:$PATH cargo run --release -p en-app -- --root ~/notes
```

The shim in `tools/cargo-shim` is how the repo's own scripts build; plain `cargo build --release -p
en-app` with the pinned toolchain should also work on a machine with the GPUI system libraries. To build
the Windows app from WSL, use `tools/run-windows.sh --build`.

## First run

Start the app and open a folder with **File > Open Folder** (`Ctrl+Shift+O`), or pass it on the command
line:

```sh
orgzero --root ~/notes
```

The default folder is `org` in your home folder. The `root` setting in `settings.json` (see
[Settings](#settings-and-app-data)) changes it. The sidebar lists the folder as a tree. Open a file and press `Tab` on a heading to fold it.

Pick the key preset on the Settings page: Emacs, Windows or macOS.

## Keys

Three presets, all from one table (`crates/en-ext/src/lib.rs`). `M-x` / `Ctrl+Shift+P` / `Cmd+Shift+P`
opens the command palette, where every command is listed by its Emacs name. Help > Keyboard Shortcuts
shows the whole table for your preset. A selection of the main keys:

| Action | Emacs | Windows | macOS |
|---|---|---|---|
| Command palette | `M-x` | `Ctrl+Shift+P` | `Cmd+Shift+P` |
| Open folder | `C-x d` | `Ctrl+Shift+O` | `Cmd+Shift+O` |
| Save | `M-s`, `C-x C-s` | `Ctrl+S` | `Cmd+S` |
| Reload file | `C-c r` | `Ctrl+R` | `Cmd+R` |
| Refresh folder | `F5` | `F5` | `Cmd+Shift+R`, `F5` |
| Fold / unfold heading | `Tab` | `Tab` | `Tab` |
| Cycle the whole buffer | `Shift+Tab` | `Shift+Tab` | `Shift+Tab` |
| Narrow / widen | `C-x n s` / `C-x n w` | `Ctrl+Shift+N` / `Ctrl+Shift+W` | `C-x n s` / `C-x n w` |
| Promote / demote subtree | `M-S-Left` / `M-S-Right` | `Alt+Shift+Left` / `Right` | `Ctrl+Cmd+Left` / `Right` |
| Move subtree up / down | `M-Up` / `M-Down` | `Alt+Shift+Up` / `Down` | `Ctrl+Cmd+Up` / `Down` |
| New heading | `C-RET` | `Ctrl+Enter` | `Cmd+Enter` |
| TODO state | `C-c C-t` | `Ctrl+Shift+T` | `C-c C-t` |
| Schedule / deadline | `C-c C-s` / `C-c C-d` | `Ctrl+Alt+S` / `Ctrl+Alt+D` | `C-c C-s` / `C-c C-d` |
| Timestamp | `C-c .` | `Ctrl+Alt+.` | `C-c .` |
| Set tags | `C-c C-q` | `Ctrl+Alt+Q` | `C-c C-q` |
| Set / delete property | `C-c C-x p` / `d` | `Ctrl+Alt+Shift+P` / `D` | `C-c C-x p` / `d` |
| Refile | `C-c C-w` | `Ctrl+Shift+R` | `C-c C-w` |
| Archive subtree | `C-c C-x C-a` | `Ctrl+Alt+Shift+A` | `C-c C-x C-a` |
| Clock in / out / cancel | `C-c C-x C-i` / `C-o` / `C-q` | `Ctrl+Alt+Shift+I` / `O` / `Q` | `C-c C-x C-i` / `C-o` / `C-q` |
| Follow link | `C-c C-o` | `F12` | `C-c C-o` |
| Find in file | `C-s` | `Ctrl+F` | `Cmd+F` |
| Search all files (text) | `C-\` | `Ctrl+Shift+F` | `Cmd+Shift+F` |
| Search headings | `M-r` | `Ctrl+T` | `Cmd+T` |
| Search file names | `C-c s` | `Ctrl+P` | `Cmd+P` |
| Agenda | `C-c a` | `Ctrl+Shift+A` | `Ctrl+Cmd+A` |
| Capture | `C-c c` | `Ctrl+Shift+C` | `Ctrl+Cmd+C` |
| Export reader | `C-c C-e` | `Ctrl+Shift+E` | `Cmd+Shift+E` |
| Split below / right | `C-x 2` / `C-x 3` | `Ctrl+K 2` / `Ctrl+\` | `Cmd+K 2` / `Cmd+\` |
| Other pane | `C-x o` | `Ctrl+K o` | `Cmd+K o` |
| Close tab | `C-x k` | `Ctrl+W` | `Cmd+W` |
| Back / forward | `M-[` / `M-]` | `Alt+Left` / `Alt+Right` | `Cmd+[` / `Cmd+]` |
| Zen mode | `F11` | `F11` | `Ctrl+Cmd+F` |
| Quit | `C-x C-c` | (window close) | `Cmd+Q` |

In the agenda, single keys work: `d`, `w`, `m` change the span, `f` and `b` move, `.` goes to today, `t`
changes the TODO state, `Enter` jumps to the entry, `q` closes. In the export reader: `t` template, `f`
format, `c` contents, `o` jump to source, `+` / `-` zoom, `w` fit width, `p` fit page, `Enter` export, `q`
(Windows and macOS: `Escape`) close.

## What it does

### Outline
- Fold, cycle (global and local) and narrow, with `#+STARTUP` honoured. A fold state is remembered per
  file.
- Promote, demote and move headings and whole subtrees by key, or by dragging in the sidebar or between
  panes. Refile to any heading in any file.

- A move keeps line endings and the BOM, and never loses the subtree: when it crosses files, it is on
  disk in the target before it leaves the source.

### Org editing
- TODO states with Org's logging, including note prompts, `#+TODO` lines and fast selection.
- Priorities, planning (`SCHEDULED`, `DEADLINE`), timestamps with repeaters, plain and checkbox lists
  with statistics cookies, and tables with realignment.
- Checked against Emacs 30.2 and Org 9.7 on a set of golden cases.

### Agenda and capture
- Day, week and month agenda drawn as a dashboard (schedule, deadlines, habits, progress), a global TODO
  list and a tags/property/TODO query view.
- Capture templates with a draft that survives a crash, and refile from the capture panel.
- Quick capture from any app with `Ctrl+Alt+Space`: a small window takes one line or a whole template and
  files it. On Linux the system-wide key needs X11.

### Finding things
- Fuzzy search over headings, file names and the text of every file, an `M-x` command palette with
  history, and which-key hints for key prefixes.
- Link hover previews and a back/forward trail.

### Panes and tabs
- Split panes. A file open in two panes is one buffer: both panes follow every edit, and each keeps its
  own folds and narrowing.
- An outline pane and an agenda pane.

### Reader and export
- A live preview of the exported document, beside the source.
- Twelve built-in templates: Document, Article, Report, Novel, Story, Standard manuscript, Plain
  manuscript, Resume (classic and modern), Cover letter, Letter and Ebook, plus your own
  (`docs/user/templates.md`).
- Export to PDF (Typst, built in), Word, EPUB, HTML and Markdown. See `docs/user/export.md`.

### Look and feel
- Ten Doom themes (One, One Light, Molokai, Vibrant, Nord, Gruvbox, Dracula, Solarized Dark, Solarized
  Light, Tokyo Night), following the system dark/light setting if you want.
- Writing stats with word goals, zen mode and a properties panel.
- Motion that is paint only: it can be set to `system`, `full`, `reduced` or `off`.

### Command-line tool (`orgzero-cli`)
- Ships beside the desktop app (or via the Linux AppImage with `--cli` as the first argument).
- `check <dir>...` verifies `.org` files read-only (outline invariants and round-trip outline edits);
  `index <dir>` warms the folder index cache; `bench`, `bench-view` and `bench-search` time parsing,
  rendering and search on your own files; `gen-fixtures` creates synthetic test corpora. See
  [`docs/user/cli.md`](docs/user/cli.md).

## Compared with Org mode in Emacs

Compared against Emacs 30.2 and Org 9.7. Org Mode Zero is an editor for Org files, not a port of Org: it
doesn't run Emacs Lisp, and it doesn't aim to cover all of Org. **Yes** means it ships on `main` today;
**Partial** means some of it does; **Planned** means it exists only on an unmerged branch or in a plan.

| Area | Org Mode Zero | Notes |
|---|---|---|
| Outline and folding | Yes | Heading folds, drawer and block folds, `#+STARTUP`, remembered fold state, no depth cap |
| Cycling and narrowing | Yes | `Tab`, `Shift+Tab`, narrow to subtree, widen; a `tab_fold` setting picks toggle or Org's cycle |
| TODO and logging | Yes | Keywords and sets, `#+TODO`, state-change logging with notes, repeating tasks |
| Priorities and tags | Yes | Priorities (`C-c ,`), tag setting (`C-c C-q`) with folder completion, tag search and filtering |
| Lists and checkboxes | Yes | Items, renumbering, indent, move, checkboxes, statistics cookies |
| Tables | Partial | Create, realign, hlines; `#+TBLFM:` lines are kept in place, not calculated |
| Timestamps and repeaters | Yes | Active and inactive, ranges, `+`, `++`, `.+` repeaters, warnings, schedule and deadline |
| Agenda | Partial | Day, week, month, TODO list and tags view, filters, edit from the agenda; no custom agenda commands |
| Capture | Yes | Templates, drafts, refile from the panel; not every Org template escape |
| Refile | Yes | Within and across files, by key or drag; scope setting |
| Links | Partial | Internal, `file:`, `id:` and web links; links never run code (no `elisp:` or `shell:`) |
| Properties and drawers | Yes | Parsed, folded and shown in a panel; set (`C-c C-x p`) and delete (`C-c C-x d`) properties on any heading |
| Clocking | Partial | Clock in (`C-c C-x C-i`), clock out (`C-c C-x C-o`) and cancel (`C-c C-x C-q`) in `:LOGBOOK:` with footer indicator; no clock reports yet |
| Column view | No | |
| Babel | No | Source blocks are styled and exported, never executed or tangled |
| Export formats | Partial | PDF, Word, EPUB, HTML, Markdown with a live reader; no LaTeX, ODT or the export dispatcher's options |
| Search | Yes | Fuzzy headings, files and full text across the folder, find in file; no sparse trees |
| File index | Yes | Folder index with a cache and IDs, link following by `id:`, file move with link listing |
| Panes | Yes | Splits like Emacs windows, one buffer shared by views |
| Themes | Yes | Ten Doom themes, light and dark |
| Motion | Yes | Fold, move and pane effects; reduced and off modes |
| Startup speed and big files | Yes | Cached index; typing in a 3.5 MB file measured inside one frame (`docs/perf.md`) |
| Inline images, saved query views and boards | Planned | On unmerged branches; not in any release |
| Archiving | Yes | `C-c C-x C-a` appends releveled subtree with `:ARCHIVE_*:` metadata to `<file>_archive` before removing from source |
| Footnote editing, habits | No | |

## Settings and app data

Settings are on the Settings page (`settings` in the palette) and live in `settings.json` in the app data
folder, which you can also edit by hand. The main ones: `root` (the notes folder), `preset` (`emacs`,
`windows` or `macos`), `theme` (with `theme_dark` and `theme_light`), `text_size`, `default_fold`,
`tab_fold`, `autosave`, `motion`, capture templates and agenda files.

The app data folder is `orgzero` under your system's local data folder (on Linux
`~/.local/share/orgzero/`, on Windows `%LOCALAPPDATA%\orgzero\`). `--data-dir <folder>` overrides it.
It holds the settings, the index cache, fold memory, the minibuffer history and a capture draft. Nothing
in it is needed to read your notes; delete the cache and it is rebuilt.

## Safety

- **One write door.** A user file is written only by `org_store::save`, which writes a temp file in the
  same directory, flushes it, and renames it over the target. A symlink survives and a Unix file mode is
  kept. A build gate greps the source so no other code path writes files.
- **Conflict check.** Before every save, the file is re-read and its hash compared with what the buffer
  was loaded from. If something else changed it, you get a bar to keep yours, take theirs or see both.
- **Emacs locks.** A `.#name` lock file next to the file blocks saving until you say *Save anyway*.
  Org Mode Zero never creates or removes a lock.
- **No lossy saves.** A file that isn't valid UTF-8 opens read-only.
- **Moves and refiles** are refused rather than guessed if the file is locked, conflicted or changed
  underneath, and a cross-file move leaves the subtree in both files if the second step fails.
- **Autosave** is on by default, 2 seconds after the last edit, through the same door and checks.
- **Export** never overwrites a file without asking, and never writes over an `.org` file.

Still, it is a pre-release: keep your notes in version control or backed up.

## User guides

- [`docs/user/settings.md`](docs/user/settings.md) — `settings.json` location, every setting key and default, key presets, themes and motion.
- [`docs/user/capture.md`](docs/user/capture.md) — capture templates, supported `%` escapes, crash-safe drafts, refiling and global Quick Capture.
- [`docs/user/syncing.md`](docs/user/syncing.md) — atomic saves, conflict bar, Emacs `.#` locks, reloading and coexisting with Emacs, mobile apps, Syncthing, cloud drives and Git.
- [`docs/user/cli.md`](docs/user/cli.md) — `orgzero-cli` subcommands, AppImage `--cli`, flags, exit codes and scripting examples.
- [`docs/user/export.md`](docs/user/export.md) — writing Org documents for the built-in export templates.
- [`docs/user/templates.md`](docs/user/templates.md) — creating your own Typst export templates.

## Building and the gate

```sh
tools/gate.sh          # quick tier: toolchain check, build, tests (cargo-nextest), fs-write grep
tools/gate.sh --full   # adds perf budgets, the corpus run and the Windows build
```

Warnings are errors. Tests write only into temp folders. The repo's rules are in `CLAUDE.md`; the design
is in `docs/superpowers/specs/`, the plans in `docs/superpowers/plans/`, timings in `docs/perf.md`.

| Crate | Role |
|---|---|
| `org-core` | Lossless Org parser, outline ops, splices (no dependencies) |
| `org-index` | Folder index, IDs, cache |
| `org-store` | The only writer of user files (atomic save, move, export) |
| `org-view` | Styling and inline parsing for the view |
| `org-export` | Org to Markdown, HTML, DOCX, EPUB, PDF (Typst) |
| `en-editor` | The Org editor view |
| `en-search` | Fuzzy matching and the minibuffer |
| `en-ext` | Command, menu and key registry |
| `en-app` | The app: workspace, panes, sidebar, agenda, reader |
| `en-cli` | Index, check and fixture tool |
| `org-fixtures` | Generated test corpora |

## The name

The name and the label are a parody. Org Mode Zero is not affiliated with or endorsed by The Coca-Cola
Company, the GNU Project or the maintainers of Org mode.

## Licence

Org Mode Zero is licensed under the GNU General Public License, version 3 or (at your option) any later
version: see [`LICENSE`](LICENSE). Bundled fonts, theme colours and dependencies keep their own licences;
see [`docs/third-party-licenses.md`](docs/third-party-licenses.md) and the licence texts in
`crates/en-app/licenses/`. Each release also ships `THIRD-PARTY-LICENSES.txt`.
