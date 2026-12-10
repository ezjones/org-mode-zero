# orgsidian

A fast, GPU-drawn editor and organiser for Org-mode files, written in Rust on
[GPUI](https://www.gpui.rs). It works on your plain `.org` files and doesn't need Emacs. Use it with
Emacs keys or with Windows or macOS keys.

<!-- SCREENSHOT: hero, the editor with the sidebar, an outline with folds and a TODO heading -->

Video: coming soon.

> **Pre-release.** orgsidian is young. Back up your notes before you point it at them.

## Why

Your `.org` files are the truth. orgsidian never rewrites your text from a model of it.

- An edit is a list of byte splices on the file's own text. Bytes you didn't touch stay exactly as they
  were: spacing, line endings (LF or CRLF), a UTF-8 BOM, odd markup.
- There is no database and no import. The folder index and the fold memory are caches in the app data
  folder, and they can be deleted at any time.
- You can edit the same files in Emacs, a phone app or `git` and nothing needs to be converted back.

It is also meant to be quick. A folder of hundreds of files opens from a cache in well under a second,
and typing in a 3.5 MB file stays inside a 16 ms frame (see `docs/perf.md`).

## Install

Download a build from the
[releases page](https://github.com/ezjones/orgsidian/releases).

- **Windows 10/11 (x64):** unzip `orgsidian-<version>-windows-x64.zip` and run `orgsidian.exe`. The
  build isn't signed, so SmartScreen will warn: choose *More info*, then *Run anyway*.
- **Linux (x64):** unpack `orgsidian-<version>-linux-x64.tar.gz` and run `./orgsidian`. It needs a recent
  distribution (see the release notes for the glibc version), Vulkan, and Wayland or X11.
- **macOS:** no build yet. The macOS key preset exists; the app has not been built or tested there.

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
orgsidian --root ~/notes
```

The default folder is `org` in your home folder. The `root` setting in `settings.json` (see
[Settings](#settings-and-app-data)) changes it. The sidebar lists the folder as a tree, or as a library
of cards with a title, an excerpt and tags. Open a file and press `Tab` on a heading to fold it.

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
| Fold / unfold heading | `Tab` | `Tab` | `Tab` |
| Cycle the whole buffer | `Shift+Tab` | `Shift+Tab` | `Shift+Tab` |
| Narrow / widen | `C-x n s` / `C-x n w` | `Ctrl+Shift+N` / `Ctrl+Shift+W` | `C-x n s` / `C-x n w` |
| Promote / demote subtree | `M-S-Left` / `M-S-Right` | `Alt+Shift+Left` / `Right` | `Ctrl+Cmd+Left` / `Right` |
| Move subtree up / down | `M-Up` / `M-Down` | `Alt+Shift+Up` / `Down` | `Ctrl+Cmd+Up` / `Down` |
| New heading | `C-RET` | `Ctrl+Enter` | `Cmd+Enter` |
| TODO state | `C-c C-t` | `Ctrl+Shift+T` | `C-c C-t` |
| Schedule / deadline | `C-c C-s` / `C-c C-d` | `Ctrl+Alt+S` / `Ctrl+Alt+D` | `C-c C-s` / `C-c C-d` |
| Timestamp | `C-c .` | `Ctrl+Alt+.` | `C-c .` |
| Refile | `C-c C-w` | `Ctrl+Shift+R` | `C-c C-w` |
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
- Day, week and month agenda, a global TODO list and a tags/property/TODO query view.
- Capture templates with a draft that survives a crash, and refile from the capture panel.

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
- Templates: Document, Article, Novel, Standard manuscript, Plain manuscript, Report, Resume, Cover
  letter, Letter, Ebook, and your own (`docs/user/templates.md`).
- Export to PDF (Typst, built in), Word, EPUB, HTML and Markdown. See `docs/user/export.md`.

### Look and feel
- Doom themes (One, One Light, Molokai, Vibrant, Nord, Gruvbox, Dracula, Solarized, Tokyo Night) and the
  Shine theme, following the system dark/light setting if you want.
- Writing stats with word goals, zen mode and a properties panel.
- Motion that is paint only: it can be set to `system`, `full`, `reduced` or `off`.

<!-- SCREENSHOT: agenda -->
<!-- SCREENSHOT: reader beside the source with a template chosen -->
<!-- SCREENSHOT: split panes with the sidebar card view -->

## Compared with Org mode in Emacs

Compared against Emacs 30.2 and Org 9.7. orgsidian is an editor for Org files, not a port of Org: it
doesn't run Emacs Lisp, and it doesn't aim to cover all of Org. **Yes** means it ships on `main` today;
**Partial** means some of it does; **Planned** means it exists only on an unmerged branch or in a plan.

| Area | orgsidian | Notes |
|---|---|---|
| Outline and folding | Yes | Heading folds, drawer and block folds, `#+STARTUP`, remembered fold state, no depth cap |
| Cycling and narrowing | Yes | `Tab`, `Shift+Tab`, narrow to subtree, widen; a `tab_fold` setting picks toggle or Org's cycle |
| TODO and logging | Yes | Keywords and sets, `#+TODO`, state-change logging with notes, repeating tasks |
| Priorities and tags | Partial | Priorities yes; tags are shown, searched and filtered, but there is no tag-setting command |
| Lists and checkboxes | Yes | Items, renumbering, indent, move, checkboxes, statistics cookies |
| Tables | Partial | Create, realign, hlines; `#+TBLFM:` lines are kept in place, not calculated |
| Timestamps and repeaters | Yes | Active and inactive, ranges, `+`, `++`, `.+` repeaters, warnings, schedule and deadline |
| Agenda | Partial | Day, week, month, TODO list and tags view, filters, edit from the agenda; no custom agenda commands |
| Capture | Yes | Templates, drafts, refile from the panel; not every Org template escape |
| Refile | Yes | Within and across files, by key or drag; scope setting |
| Links | Partial | Internal, `file:`, `id:` and web links; links never run code (no `elisp:` or `shell:`) |
| Properties and drawers | Partial | Parsed, folded and shown in a panel; no general property editing command |
| Clocking | No | No `CLOCK` entries or clock reports |
| Column view | No | |
| Babel | No | Source blocks are styled and exported, never executed or tangled |
| Export formats | Partial | PDF, Word, EPUB, HTML, Markdown with a live reader; no LaTeX, ODT or the export dispatcher's options |
| Search | Yes | Fuzzy headings, files and full text across the folder, find in file; no sparse trees |
| File index | Yes | Folder index with a cache and IDs, link following by `id:`, file move with link listing |
| Panes | Yes | Splits like Emacs windows, one buffer shared by views |
| Themes | Yes | Doom set and Shine, light and dark |
| Motion | Yes | Fold, move and pane effects; reduced and off modes |
| Startup speed and big files | Yes | Cached index; typing in a 3.5 MB file measured inside one frame (`docs/perf.md`) |
| Inline images, saved query views and boards | Planned | On unmerged branches; not in any release |
| Archiving, footnote editing, habits | No | |

## Settings and app data

Settings are on the Settings page (`settings` in the palette) and live in `settings.json` in the app data
folder, which you can also edit by hand. The main ones: `root` (the notes folder), `preset` (`emacs`,
`windows` or `macos`), `theme` (with `theme_dark` and `theme_light`), `text_size`, `default_fold`,
`tab_fold`, `autosave`, `motion`, capture templates and agenda files.

The app data folder is `orgsidian` under your system's local data folder (on Linux
`~/.local/share/orgsidian/`, on Windows `%LOCALAPPDATA%\orgsidian\`). `--data-dir <folder>` overrides it.
It holds the settings, the index cache, fold memory, the minibuffer history and a capture draft. Nothing
in it is needed to read your notes; delete the cache and it is rebuilt.

## Safety

- **One write door.** A user file is written only by `org_store::save`, which writes a temp file in the
  same directory, flushes it, and renames it over the target. A symlink survives and a Unix file mode is
  kept. A build gate greps the source so no other code path writes files.
- **Conflict check.** Before every save, the file is re-read and its hash compared with what the buffer
  was loaded from. If something else changed it, you get a bar to keep yours, take theirs or see both.
- **Emacs locks.** A `.#name` lock file next to the file blocks saving until you say *Save anyway*.
  orgsidian never creates or removes a lock.
- **No lossy saves.** A file that isn't valid UTF-8 opens read-only.
- **Moves and refiles** are refused rather than guessed if the file is locked, conflicted or changed
  underneath, and a cross-file move leaves the subtree in both files if the second step fails.
- **Autosave** is on by default, 2 seconds after the last edit, through the same door and checks.
- **Export** never overwrites a file without asking, and never writes over an `.org` file.

Still, it is a pre-release: keep your notes in version control or backed up.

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

## Licence

orgsidian is licensed under the GNU General Public License, version 3 or (at your option) any later
version: see [`LICENSE`](LICENSE). Bundled fonts, theme colours and dependencies keep their own licences;
see [`docs/third-party-licenses.md`](docs/third-party-licenses.md) and the licence texts in
`crates/en-app/licenses/`. Each release also ships `THIRD-PARTY-LICENSES.txt`.
