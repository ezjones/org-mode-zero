# emacsnext first version — plan roadmap

Spec: `docs/superpowers/specs/2026-11-17-emacsnext-design.md` (approved by the user 2026-11-17).

The first version is six subsystems (reordered 2026-11-18: search and the shell before editing, at the user's request). Each gets its own plan that produces working, tested software,
written when the one before it lands, so it can argue from the code that exists rather than guess at
interfaces. Order follows the spec's milestones.

| Plan | Spec milestones | Delivers | Risk class (user CLAUDE.md) |
|---|---|---|---|
| 1. Org core and index — `2026-11-17-emacsnext-plan1-core-index.md` | 1, 2 | `org-core` (lossless outline parser, in-file settings, properties, outline ops), `org-index` (folder index, IDs, cache, refresh), `en-cli` (check / index / bench / gen-fixtures), the gate, Windows timing | High: parser of external bytes. One Opus review of the branch before it lands. |
| 2. Read-only viewer — `2026-11-17-emacsnext-plan2-viewer.md` + amendment 1 + follow-ups (Tasks 14-19) | 3 | `en-app` shell copied from ezwrite (dock, tabs, sidebar, theme, keys registry) at gpui-kit `=0.9.0`; `en-editor` display: virtualised layout, viewport-only styling, Tab/Shift+Tab cycling, `#+STARTUP`, narrow/widen, concealment, properties panel; display detail (blocks, links, tables, emphasis) via orgize as a read-side helper (see below) | Not high-risk by itself (no writes). Lands on its gate. |
| 3. Search, minibuffer and shell — `2026-11-18-emacsnext-plan3-navigation-shell.md`; design `docs/superpowers/specs/2026-11-18-emacsnext-navigation-shell-design.md` (user-approved 2026-11-18) | 5 (palette, keys) | `en-search` (ezwrite's text search, orderless matcher, history sorting); Telescope overlay (text, headings, files); Emacs minibuffer (vertico + orderless + marginalia + consult + embark built in), `M-x`; menu bar in the title bar; settings page; doom themes; Emacs / Windows / macOS key presets; one command registry in `en-ext` | Not high-risk (writes only app data). Lands on its gate. |
| 4. Editing and saving | 4 | Input, selection, IME, undo, clipboard, find; `org-store` (atomic write, hash check, Emacs lock banner, conflict choices, autosave pause, reload); the Edit menu's items come alive | High: writes user files. One Opus review before it lands. |
| 5. Outline commands, links, sidebar drag | 5, 6 | Move/promote/demote/refile in the editor and by dragging headings in the sidebar: within a file, under another heading, and onto another file or a heading in another file (user, 2026-11-19); dragging a file onto a folder moves it on disk (user, 2026-11-19: same-volume rename only, refuses to overwrite, index updated; offering to fix `file:` links to it is the builder's call); cross-file refile protocol; Org new-heading on C-RET, not M-RET (M-RET is zen, #112); link following; which-key hints | High for cross-file refile (two writes). One Opus review before it lands. |
| 6. Org editing basics | - | Lists and checkboxes, dates and priorities, tables: in-file edits as splices, Emacs 30.2 goldens | High: writes user files. One Opus review before it lands. |
| 7. Agenda and capture — `2026-11-21-emacsnext-plan7-agenda-capture.md` | - | Agenda tab (day, week, month, TODO list, filters, state change from a row), capture panel (templates, draft, refile), `AppData::remove`; no new file writer | High: capture inserts into user files, possibly one open with unsaved edits. One Opus review before it lands. |
| 8. Motion layer — `2026-11-21-emacsnext-plan8-motion.md` | - | Motion tokens, `MotionEvent` surfaces, reduce-motion | Lands on its gate. |
| 9. Rich views — `2026-11-21-emacsnext-plan9-views.md` | - | Property cards, kanban, saved query views | High where a view edits files. |
| 10. Panes with Emacs keys — `2026-11-22-emacsnext-plan10-panes.md` | - | One file in two panes (shared `Buffer`, one undo; caret, scroll, folds per pane), `C-x 2/3/0/1/o`, `C-x 4`, dim, animated split, drag-to-refile, outline and agenda panes | High: reworks one-editor-owns-the-file. One Opus review before it lands. |
| 11. Export and previewer (was plan 6, then 10) — `2026-11-22-emacsnext-plan11-export.md` | 7 | `org-export`: Org → in-memory tree → Markdown, HTML, DOCX, EPUB, PDF (Typst), ezwrite's exporters copied in; export door `org_store::write_export`; themed previewer (Manuscript, Academic, Blog) | High: adds a writer. One Opus review before it lands. |
| Small path (no plan) | - | Link hover previews (#263-#264), writing stats panel (#265-#267) | Read-only; land on their gate. |

Build order (user, 2026-11-22): heading-icons → hover previews → writing stats → 8 → 10 → 11 → 9.

After v1 (spec "Phase order after v1"): the plugin API in `en-ext` (compiled in, ezwrite's `ezw-ext` model),
then org-roam and dailies as bundled plugins on it (user, 2026-11-18). Plans 2-5 keep app features behind
`en-ext`'s command and key tables so that plan can move panels and sidebar sections onto the API without a
rewrite.

## Parser reuse (spike, 2026-11-17)

A throwaway spike ran orgize 0.10.0-alpha.10, org-rust-parser 0.1.8, organic 0.1.16, starsector 1.0.1 and
tree-sitter-org 1.3.3 over the 537-file corpus and two 3.4–3.7 MB files (release, median of 10):

- **orgize**: lossless on all 537 files and on CRLF and BOM files, with full byte ranges for headline
  parts, planning and property drawers. It parses in 17–50 ms, and `replace_range` falls back to a full
  reparse for a one-character edit (28–80 ms). It doesn't read `#+TODO` itself (you pass the words
  through `ParseConfig`), and a BOM hides the file-level drawer. Last release was June 2024 (alpha).
- **org-rust-parser**: lossy (no whitespace), TODO/DONE hardcoded, breaks on CRLF drawers.
- **organic**: needs nightly Rust, so it doesn't build.
- **starsector**: no usable byte offsets, needs an old `indextree`, stale.
- **tree-sitter-org**: slow (0.8–1.2 s), ERROR nodes in 48 files, no TODO/priority/property-drawer nodes.

Decision: plan 1 keeps its own line scanner for the outline structure, which runs on every keystroke
(budget 20 ms; nothing reused meets it on heading-dense text). Plan 2 uses **orgize `=0.10.0-alpha.10`
as a read-side helper** for display detail (blocks, links, tables, emphasis), run on a headline's
section or the visible range, off the keystroke path. It gets our `FileSettings` TODO words, and the
BOM is stripped before it parses. Our scanner stays the source of truth for offsets and edits.
