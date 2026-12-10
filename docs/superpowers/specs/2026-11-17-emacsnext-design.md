# emacsnext — design (first version)

Date: 2026-11-17. Status: draft for the user's approval. `emacsnext` is a working title.

## Intent

A modern desktop editor for Emacs Org files, built in Rust on GPUI, with the look and feel of ezwrite's
native app. The user finds Emacs old and clunky and wants Org's power (outlining, folding, refile,
narrowing, properties) without it. The files stay real `.org` files: the same files must keep working in
Emacs, Orgzly and the rest, and the user must be able to go back and forth between this app and Emacs
while switching over.

The core is modular: a GUI-free Org core that ezwrite can later take features from, and that other people
can build extensions on (todo apps and the like).

## Who and what it is used on

The user's own setup, read on 2026-11-17 (`~/org` and the user's Emacs config):

- `~/org`: 1,433 `.org` files. org-roam notes in `~/org/notes`, 898 one-per-day dailies in
  `~/org/dailies`, a `tasks.org`.
- 885 `:ID:` properties and 1,469 `[[id:…]]` links; 3,422 property drawers; ~2,400 table lines; 258 source
  blocks; 488 TODO/DONE headings; few images (17 links).
- Large journal files: the biggest is 3.5 MB, ~20,700 lines, ~2,100 headings
  (year › date › entries). This is the performance yardstick.
- Emacs completion stack: icomplete + orderless + marginalia + consult, fzf, `consult-ripgrep`,
  `consult-org-heading`; org-roam + dailies + org-roam-ui; which-key, transient, doom-themes.
- Keys the user relies on: `M-r` jump to heading, `C-\` ripgrep, `C-c s` find file (fzf), `M-.` switch
  buffer, `M-k`/`M-j` move subtree up/down, `C-c j` today's daily, `C-c n l` roam backlinks.
- The app takes a root folder setting.

## Goals (first version)

1. **Org core and folder index.** Parse Org losslessly, offer outline operations, index a whole folder.
2. **The editor.** Open `.org` files; fold/unfold with Org's Tab cycling and Shift+Tab global cycling;
   narrow/widen; refile; move/promote/demote subtrees; read properties in a clean panel.
3. **Search palette.** Telescope-style, fast, with preview; files, headings across all files, full text.
   Emacs key preset matching the user's config.
4. **Export** through ezwrite's existing exporters (HTML, DOCX, EPUB, PDF).

## Non-goals (first version; most are later phases)

Agenda, capture, clocking, Babel execution, spreadsheet formulas and table editing helpers, org-roam
backlinks and dailies, inline images, syntax highlighting in code blocks, LaTeX preview, a public plugin
API, reading the user's Emacs config, mobile, sync, multiple windows (tabs and splits only).

## Anti-goals (a failure even if everything else works)

- Changing any byte of a file the user did not edit. Opening and saving an unedited file must give
  identical bytes.
- Being slower than Emacs on the big journal.
- Needing Emacs installed, or writing any sidecar/state file into the Org folder (app state lives in the
  app's data folder).
- Losing an edit made in Emacs while the file was also open here.

## Constraints

- Rust, GPUI. Builds in WSL, runs on Windows, the same way as ezwrite (`native/run-windows.sh`,
  `tools/gate.sh`, the cargo shim and a Windows-filesystem target dir). Windows is the platform that must
  work; Linux/macOS are not tested.
- The app's runtime root is `~/org` in WSL, read from Windows through `\\wsl.localhost\…\home\<user>\org`
  (user, 2026-11-17). Windows I/O on that path is slow and file-change events may not arrive: the app
  checks on focus and before every write, and keeps an index cache in app data so start-up meets its
  target. The root is a setting, and the app must work with either kind of folder: the WSL `~/org` and a
  Windows-side folder such as `C:\Users\<user>\Documents\org`, which the user also runs it on (user,
  2026-11-17). Tests and the gate may use the Linux files and the Windows files.
- Test corpus: the user's curated copy at `C:\Users\<user>\Documents\org` (`/mnt/c/Users/<user>/Documents/org`;
  537 files, 20 MB, largest 1.9 MB; the big journal is not in it). Agents may read it and anything else on
  either side, and may quote it when a test fails (user, 2026-11-17). Tests never write into it or into
  `~/org`: anything that writes works on a fresh scratch copy. Corpus content is not committed to the repo.
- Org's source (GPLv3, cloned read-only in `reference/`, gitignored) is a behaviour reference only. No
  Org code or test text is copied into this repo; tests are written fresh from `reference/worg/org-syntax.org`
  and observed behaviour. The project's own licence is the user's to choose later; this keeps it open.
- Saving to user files is high-risk (user CLAUDE.md): the save path, the file watcher and reload/conflict
  handling get one Opus review before they land.

## Approaches considered (for the editor)

The deciding finding: gpui-kit 0.9.0's editor (the one ezwrite uses) can mark fold candidates but has no
public way for code to close a fold (only `unfold_at`), and no way to hide text or place a block between
lines. Org's Tab cycling, `#+STARTUP: overview`, links shown as their titles and a properties panel all
need those.

- **A. Patch the gpui-kit editor.** Vendor its ~25k-line editor and add fold control and concealment.
  Fastest to a window; every Org feature then means editing someone else's code, and the fork drifts.
- **B. Our own Org editor element on GPUI. — chosen by the user (2026-11-17).** The Org tree drives the
  display: folds, narrowing, concealed links, property panels. Most work up front (selection, undo, IME,
  scrolling are ours; gpui-base's source is the reference). Every Org behaviour is ours to shape, and it is
  the custom editor ezwrite's own spec deferred, so ezwrite can adopt it later.
- **C. Outliner of per-heading editors (Logseq-like).** Panels are easy; editing across headings is
  awkward, byte-exact saving is harder, and it does not feel like Org.

## Design

### Crates (one Cargo workspace; names are the builder's to change)

| Crate | Job | Depends on GPUI? |
|---|---|---|
| `org-core` | Lossless parse, outline tree, Org settings in-file, pure edit ops returning byte splices | no |
| `org-index` | Folder scan, file watcher, in-memory index (files, titles, headings, IDs, tags), search | no |
| `org-export` | Org → in-memory tree → each format (Markdown is one output); ezwrite's renderers | no |
| `en-editor` | The GPUI Org editor element | yes |
| `en-app` | The shell binary: tabs, splits, sidebar, palette, keys, settings, theme | yes |
| `en-ext` | Command/plugin registry, used internally in v1 (the `ezw-ext` pattern) | no |

`org-core` and `org-index` have no GPUI and no app concepts, so ezwrite or an extension can depend on them.

### org-core: lossless by construction

- The source text is the truth. The parser produces an offset-based tree over it (ezwrite's
  `outline_ops` design: pre-order headings with byte offsets for line start, stars, keyword, priority,
  title, tags, planning line, property drawer, body end, subtree end; parent/child indices; a subtree is a
  contiguous slice). Nothing is ever re-emitted from the tree.
- Every edit op is a pure function `(text, position, args) -> Result<splices, error>`; `apply_splices`
  leaves untouched bytes exactly as they were. Ops: promote/demote (heading and subtree), move subtree
  up/down, refile (to a heading in the same or another file), insert heading, delete subtree, cycle TODO
  state, narrow range. Org has no depth cap (unlike ezwrite's 6).
- The heading scanner is behind a small trait so a Markdown `#` scanner can share the ops later (that is
  what lets ezwrite take features from it). v1 ships only the Org scanner.
- Parsed elements in v1: headlines (TODO keyword, priority `[#A]`, title, tags, COMMENT), planning lines
  (SCHEDULED, DEADLINE, CLOSED), drawers including `:PROPERTIES:` and `:LOGBOOK:`, keywords `#+…`,
  blocks (`#+begin_…`/`#+end_…`), tables (rows/cells for display only), lists (for display), links
  (`[[target][desc]]`, `[[target]]`, plain URLs), emphasis markers, timestamps. Grammar per
  `reference/worg/org-syntax.org`.
- In-file settings honoured: `#+TODO:`/`#+SEQ_TODO:`/`#+TYP_TODO:`, `#+STARTUP:` (overview, content,
  showall, show2levels…show5levels), `#+TAGS:`, `#+FILETAGS:`, `#+PROPERTY:`, `#+TITLE:`. App settings
  give the defaults (TODO keywords default `TODO | DONE`).
- Line endings (LF/CRLF), a BOM and tabs are preserved. A file that is not valid UTF-8 opens read-only
  with a notice.

### org-index

- Root folder from settings (default `~/org`). Scans `*.org` recursively at start, then keeps up to date
  through a file watcher.
- Holds per file: path, `#+TITLE`, filetags, headings (path in the outline, TODO, tags, offset), `:ID:` →
  heading location. In memory; a persisted cache is the builder's call if cold start misses the target.
- Serves: fuzzy match over files/headings, full-text search (ripgrep's library crates), refile targets,
  ID → location for following links.

### en-editor: the Org editor element

- Owns a rope of the file text, selections, undo/redo (grouped; outline ops are one undo step each), IME,
  clipboard, soft wrap, virtualised line layout and scrolling.
- The display is derived from the text plus view state (folds, narrowing, which element the cursor is
  in). View state is never written to the file. Fold state per file is remembered in app data.
- Folding: Tab on a heading cycles folded → children → subtree; Shift+Tab cycles the whole file
  overview → contents → show all. `#+STARTUP` sets the initial state. Drawers start folded, as in Org.
- Narrow/widen: show only the subtree at point; a clear marker shows the view is narrowed.
- Styling in the spirit of org-modern: headings by level, TODO/priority/tags as chips, planning lines as
  dates, `#+` keyword lines dimmed, blocks and tables in monospace with a background. Links show their
  description (or target); the raw markup appears only while the cursor is inside it (org-appear).
  Emphasis markers likewise.
- Properties: a folded `:PROPERTIES:` drawer shows as a small chip; a side panel shows the properties of
  the heading at point as a key/value list, with file-level `#+PROPERTY` values marked as such. Editing a
  property is done in the drawer text in v1.
- Links can be followed (Ctrl+click / `C-c C-o`): `file:` (with `::` search), `id:` (through the index),
  `http(s):` (system browser).
- Find in file (incremental, like isearch).

### en-app: the shell

- Copied and adapted from ezwrite's native app on branch `loop/native-windows` (worktree
  `~/gitrepos/ezwrite/.worktrees/native-windows/native`, not ezwrite's main, which is out of date): dock with
  tabs and splits, tab skin, sidebar tree model with drag resolver, fold animation, theme/look module
  (dark and light), fonts, the command registry and key contexts, settings, the headless test pattern,
  the WSL→Windows build tooling. ezwrite itself is not changed by this project.
- Sidebar: the folder's file tree, and the current file's outline (click to jump, drag to refile/move).
- Saving: explicit save and autosave; atomic writes (ezwrite's store pattern). Before writing, the app
  checks the file on disk is what it last read; if it changed (e.g. edited in Emacs), it does not
  overwrite. A clean buffer reloads silently on external change; a dirty one asks (keep mine / take
  theirs / show both).

### Search palette

- One overlay with modes: **Files** (path and `#+TITLE`), **Headings** (every heading in every file, with
  its outline path), **Text** (full-text over the folder), **Open tabs**. Words match in any order, fuzzy
  (orderless style; the `nucleo` matcher is the suggested engine). Each row is annotated
  (marginalia style: folder, tags, TODO state). A live preview pane shows the hit in context.
- The same palette serves refile: pick a target heading from the current file or the whole folder
  (setting; default current file all levels).
- Performance targets: results update within 50 ms per keystroke over all 1,433 files; the palette opens
  in under 100 ms.

### Keys

Two presets, switchable in settings:

- **Emacs** (the user's): `Tab`/`S-Tab` cycle, `M-r` headings, `C-\` text search, `C-c s` files, `M-.`
  open tabs, `M-k`/`M-j` move subtree, `M-←/→` promote/demote, `M-S-←/→` subtree, `M-RET` new heading,
  `C-c C-w` refile, `C-c C-t` cycle TODO, `C-x n s`/`C-x n w` narrow/widen, `C-c C-o` follow link,
  `C-s` find, `C-x C-s` save. Multi-stroke chords as in Emacs. Alt is Meta.
- **Modern**: `Ctrl+P` files, `Ctrl+Shift+O` headings, `Ctrl+Shift+F` text, `Ctrl+S` save, `Ctrl+F` find,
  with the same Org-specific keys where they don't clash.

A which-key style hint appears after a prefix (`C-c`, `C-x`) is pressed.

### Export

- `org-export` converts the Org text to an in-memory tree (headings, emphasis, lists, links, code/example/quote
  blocks, tables), which each format renders; Markdown is one output (plan 11, architect-1). The renderers are
  ezwrite's (`ezw-core/src/export`: `html`, `docx::build_docx`, `epub::build_epub`, `pdf` via Typst). Those modules are copied into `org-export` for v1 (ezwrite's code
  is unmerged and unpushed, so no path dependency on it). Drawers, `#+` keyword lines and COMMENT
  subtrees are dropped from output; footnotes and other Org-only features are later work.
- Export the whole file or the narrowed subtree.

### Performance targets

On the big journal (3.5 MB): open to interactive under 300 ms; typing latency under 16 ms; global cycle under
50 ms; scroll at display refresh rate. Index of the whole folder ready under 2 s after start.

Big files must stay fast with all styling on; in Emacs a big, fully coloured Org file slows the editor
down, and that is the thing to beat (user, 2026-11-17). So:

- Styling (colours, chips, concealment) is computed only for lines in or near the viewport, cached per
  line, and invalidated only for lines an edit touches. Nothing restyles the whole document per keystroke
  or per scroll.
- Layout is virtualised: only visible lines are shaped; folded subtrees cost nothing to display.
- The outline structure is cheap to keep current (a line scanner over the text, measured in the gate),
  and anything heavier runs off the UI thread.
- The performance gates are measured with all styling on, on the 3.5 MB synthetic journal and the
  largest real file in the corpus.

### Testing and the compatibility gate

- Unit tests for every parser element and op, written from the syntax spec, with expected splices.
- Round-trip gate: on a scratch copy of the test corpus (outside the repo), open and save every `.org`
  file unchanged → byte-identical. Also: for a sample of headings, refile/move/promote
  and check that bytes outside the touched range are unchanged.
- Headless GPUI tests for keys and folding (ezwrite's `#[gpui_kit::test]` pattern); visual checks on
  Windows by the user.
- The `tools/gate.sh` pattern: build and test with warnings as errors, plus a grep that file writes
  happen only in the store module.

## Phase order after v1

1. The plugin API in `en-ext`, compiled in, after ezwrite's `ezw-ext` (a manifest of commands, keys, panels
   and sidebar sections; views as plain data; a plugin never writes, it returns changes that one door applies).
   Then org-roam (`id:` links create/insert, backlinks panel, note-by-title search) and dailies (`C-c j`) as
   bundled plugins on it.
2. Inline images, syntax highlighting in code blocks.
3. Agenda (with org-ql-style saved searches), capture, clocking; as plugins where the API allows.
4. Runtime-loaded third-party plugins (undecided; to be asked).
5. Tables as an editor/spreadsheet, Babel execution, more export fidelity.

## Decided by the user

- Rust and GPUI; a GUI like ezwrite's native app (2026-11-17).
- Editor approach B (2026-11-17).
- v1 scope: open, expand/collapse, refile, narrow/widen, read properties; telescope-like search and fast
  file jumping; export via ezwrite's exporters for now. Images and code blocks are wanted but later.
- Modular core usable by ezwrite and by extensions.
- org-roam, dailies and features like them are plugins: bundled with the app, but built only on the plugin
  API a plugin would use, not wired into `en-app` (2026-11-18).
- Headings render by default (stars hidden, size and colour by level, like ezwrite's Markdown headings); a
  "Show markup" toggle shows the raw `*` stars and markup (2026-11-18).
- The sidebar follows ezwrite's: its look and fold motion, headings nested under files, a filter box with
  TODO chips and counts, back/forward and counts (2026-11-18).
- After the plan 2 visual check (2026-11-18): heading stars are always hidden (rendered) or always shown (Show
  markup), never revealed by the caret; the editor text sits in a centred column with margins (ezwrite's
  measure); a narrow icon on sidebar rows; a resizable sidebar; ezwrite's zen mode; open file / open folder.
  Dragging headings in the sidebar to reorder the file is wanted (plan with the outline commands, it writes).
- The next plan, before editing: a Telescope-style search copied from ezwrite's; an Emacs minibuffer (M-x, also
  `Esc x`) that opens at the bottom with suggestions listed upward, not a VS Code / Obsidian command palette; a
  menu bar (File, Edit, View, Go, Help) drawn in the title bar; a settings page; doom themes (several of the
  doom-themes the user runs in Emacs); key presets with Emacs as the default and Windows and macOS presets
  chosen in settings (2026-11-18).

- Plan 4 (user, 2026-11-19): the Emacs preset edits like real Emacs (`C-w` kill-region, `M-w` copy, `C-y` yank with a
  kill ring, `C-k` kill-line, `C-o` open-line); closing a tab is `C-x k`, opening a file `C-x C-f`; save on `M-s` and
  `C-x C-s`. Autosave by default 2 s after the last keystroke and on tab close, window blur and quit, always through the
  hash check, paused on conflict or an Emacs lock; a setting turns it off. #73's TODO-state writing (`C-c C-t` fast
  selection, `S-left/right`, `C-S-left/right`, Org-exact `CLOSED:`/LOGBOOK logging, editing the `#+TODO` line) is in
  plan 4; move/promote/refile and sidebar drag stay in plan 5.

- Tab on a heading (user, 2026-11-19): by default it toggles only that heading (open ↔ folded; children keep their own
  fold state), like a standard outliner; Org's folded → children → subtree cycle is a setting (`tab_fold = org`).

## My calls (the user can override)

- Code blocks shown in v1 (monospace, background); highlighting later. Running them is far later.
- TODO cycling (`C-c C-t`) and following links are in v1 because they are cheap once the core and index
  exist and the user's files are full of both.
- Windows as the target platform, matching ezwrite.
- Emacs key preset alongside a Modern one.
- Conflict handling with Emacs as described under Saving.
- Org source and tests used as reference only, to keep the licence open.
- Crate names, the nucleo matcher, ripgrep crates.

## Settled after the builder check (my calls unless marked)

- **Emacs side files.** The index, palette and round-trip gate ignore `.#*`, `#*#` and `*~`. Emacs
  creates `.#name.org` while it holds a modified buffer for that file, so when that lock exists the app
  shows a banner "being edited in Emacs" and will not save that file until it is gone or the user
  overrides. The app never writes, removes or takes such locks.
- **Conflict protocol.** On read the app records size, mtime and a content hash. Before every write
  (save, autosave, refile) it re-reads the file and compares the hash; any difference is a conflict.
  On conflict autosave pauses for that file and the user chooses keep mine (overwrite) / take theirs
  (reload) / show both (disk version opens read-only in a split). A clean buffer reloads on external
  change, keeping fold state by heading path; undo history is cleared by a reload. External changes are
  checked on window focus and before every write, and through the watcher where events arrive; the
  hash check before write is the guard that must never be skipped.
- **Refile across files.** If the target or source is open in the app, the op edits the open buffers and
  they save normally. Otherwise both files pass the check, the target is written first, then the source,
  each atomically. A failure between the two writes leaves the subtree in both files (duplicated, never
  lost) and the app says so.
- **Concealed text and folds.** Copy gives the raw bytes, never the displayed text. When the cursor enters
  a link or emphasis it is revealed and moves through the raw bytes. Edits inside folded or concealed
  ranges are allowed (replace, refile); after an undo the edited place is unfolded and shown. Undo does
  not restore fold or narrow state.
- **Reparse.** Builder's choice, within the budget: any edit is reflected in the tree within the 16 ms
  typing budget on the big journal; full reparse is fine if measured within it, otherwise reparse the edited
  heading's subtree and shift offsets.
- **Milestones, in order (the plan is built on this):**
  1. Repo, workspace, gate, synthetic fixture corpus; `org-core` parser and the round-trip gate.
  2. `org-index` (scan, IDs, headings, watcher/poll).
  3. Read-only viewer: open, styling, folding/Tab cycling, narrow/widen, concealment, properties panel.
  4. Editing: input, selection, IME, undo, clipboard, find; save with the conflict protocol (Opus review).
  5. Outline ops: move/promote/demote, refile, TODO cycling, links; sidebar outline with drag.
  6. Palette and both key presets with which-key hints.
  7. Export. Cut line: if the work runs long, export is the item that moves to the next release.
- **Performance gates** are the absolute numbers above, measured in release builds on the user's Windows
  machine. A headless benchmark on Linux (parse, index, layout of big-journal-sized synthetic text) runs in
  the gate as a proxy, so regressions show without a Windows run.
- **Fixtures.** The repo carries a generator for synthetic cases the corpus lacks: a 3.5 MB / 20k-line
  journal shaped like the big journal (the perf yardstick in the gate), CRLF and BOM files, deep nesting. The
  user checks the real big journal on Windows.
- **GPUI.** The app depends on `gpui-kit =0.9.0` (the version ezwrite is moving to; it re-exports GPUI)
  for the shell components. The Org editor element is written on GPUI's primitives and does not use
  gpui-kit's editor; the `#[gpui_kit::test]` headless pattern is kept.
- **Initial fold state.** Remembered fold state wins if the file is unchanged since it was saved;
  otherwise `#+STARTUP`, then the setting default (overview).
- **`id:` links** resolve through `:ID:` in heading property drawers and in a file-level property drawer
  before the first heading (org-roam's file nodes).
- **Refile targets** include each file's top (the subtree becomes a level-1 heading at the end of the
  file).

## Left to the builder

Internal data structures, the rope and layout implementation, crate names, whether the index is
persisted, exact styling values, how much of ezwrite's shell to copy versus rewrite.
