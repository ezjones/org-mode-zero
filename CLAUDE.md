# Org Mode Zero

> Formerly `emacsnext` — the historical prefix remains in some crate names (`en-*`), env vars (`EMACSNEXT_WRITE_GUARD`), temp suffixes (`.emacsnext-tmp`), and the default build cache path (`~/.cache/emacsnext/target`).

A GPU-UI Org-mode editor/organizer in Rust. Plan 1 builds the GUI-free core: a lossless Org parser and
outline, byte-splice edit ops, and a fast folder index with a cache (crates `org-core`, `org-index`,
`org-fixtures`, `en-cli`).

## Where things are

- Spec: `docs/superpowers/specs/2026-11-17-emacsnext-design.md`
- Roadmap: `docs/superpowers/plans/2026-11-17-emacsnext-roadmap.md`
- Plan 1: `docs/superpowers/plans/2026-11-17-emacsnext-plan1-core-index.md` (Global Constraints and Review Focus there are binding)

## Rules

- No GPUI or UI code in plan 1. `org-core` has zero (normal) dependencies.
- The source text is the truth: never re-emit text from the tree. Offsets are byte offsets into a `&str`.
  Ops return `Splice`s; untouched bytes stay exactly as they were.
- No heading depth cap. Levels are `usize` everywhere.
- Keep a file's line endings: an added newline is `"\r\n"` if the file's first line ending is CRLF, else `"\n"`.
- A UTF-8 BOM is preserved and never moved; the first line counts as starting after it.
- NEVER write into `~/org` or the Windows Documents\org folder. Reading and quoting them is fine. Corpus content is never committed.
- File writes happen only in `crates/org-index/src/cache.rs` (app data), fixture generation
  (`crates/en-cli/src/gen.rs`), `crates/en-app/src/app_data.rs` (app data) and, from plan 4, `crates/org-store/src/atomic.rs`
  (user files, only through `org_store::save`) and, from plan 5, `crates/org-store/src/rename.rs` (renames only, through
  `org_store::move_file`); export output goes only through `org_store::write_export` (`crates/org-store/src/export.rs`,
  its bytes through `atomic.rs`). Test code writing into a tempdir marks each such line `// gate: allowed`
  (also lines calling `create_dir_all`). The gate greps for this.
- `reference/` (symlink, untracked) is behaviour reference only: copy no code or test text. Grammar: `reference/worg/org-syntax.org`.
- Sibling rule (Org's): `next_sibling`/`prev_sibling` link adjacent children of the same parent only when
  they have the same parent AND the same level. In `* A\n*** deep\n** mid\n`, `deep` and `mid` are not
  siblings; moving `deep` down is `NoSibling`.
- `apply_splices` sorts by `(from, to)`; a zero-width insert at a removal's start is legal; real overlap panics.
- Public types derive `Debug, Clone, PartialEq, Eq` (plus `Copy` for `OpError`, `RefileTarget`; `Default` for `Defaults`).
- Warnings are errors (`[workspace.lints.rust] warnings = "deny"`, each crate has `[lints] workspace = true`); every crate `publish = false`; GPL-3.0-or-later; every dependency's licence must be GPL-3-compatible.
- Defaults: TODO keywords `TODO | DONE`; index root `~/org`; cache dir `dirs::data_local_dir()/orgzero/` (renamed once at start by `app_data::default_dir` from `orgsidian/`, else `emacsnext/`, only when `orgzero/` does not exist; a failed rename uses the old folder for that run).
  `IndexOptions.cache_dir: None` means no cache.
- `en-cli` refuses a `--cache-dir` or `gen-fixtures` out-dir inside `~/org`, the Windows org folder or the
  indexed root, and a non-empty `gen-fixtures` out-dir.
- Index ignores: any path component starting with `.`; names starting `.#`; `#...#`; ending `~` or
  `.emacsnext-tmp`; anything not ending `.org`.

## Gate

- `tools/gate.sh` (quick tier: build, test, fs-write grep); `tools/gate.sh --full` for a plan's last task
  (adds perf, corpus, windows-build). Logs go under `.superpowers/gate/`.
- The first gate stage `toolchain` fails when `rustc` differs from `rust-toolchain.toml`'s channel (`--full` also checks Windows `cargo.exe`); self-test `tools/test-check-toolchain.sh`.
- `CARGO_TARGET_DIR` defaults to `~/.cache/emacsnext/target`; warnings are denied by the workspace lints, not by RUSTFLAGS.
- A manual build is `PATH=$PWD/tools/cargo-shim:$PATH cargo ...`.
- Integration tests live in one binary per crate: a new test file is a module `crates/<crate>/tests/it/<name>.rs` with a `mod <name>;` line in `tests/it/main.rs`; never a new top-level `tests/*.rs` (it would link gpui into its own binary again).
- Tests run under cargo-nextest (`.config/nextest.toml`, profiles `task` for the quick gate, `nightly` for `--full`'s ignored perf tests in release); doctests run apart with `cargo test --workspace --doc`. One crate by hand: `cargo nextest run -p <crate> --profile task`.
- Scope: the quick tier builds and tests only the packages `tools/affected.sh` prints (changed packages plus their dependents,
  dev-dependencies included) and prints `gate: scope: ...`; any doubt (no/unknown base, root `Cargo.toml`/`Cargo.lock`, `tools/`,
  `.cargo/`, toolchain/nextest config, a failing git or `cargo metadata` call) means `--workspace`; docs-only means `none`
  (build and test skipped, toolchain and fs-write-grep still run). `--full` always runs the whole workspace. Self-test: `tools/test-affected.sh`.
- A passing gate (either tier) writes `.superpowers/gate/last-pass-sha`, the next quick gate's base: line 1 HEAD, line 2 the working-tree snapshot tree (`tools/gate-snapshot.sh`: temp index, `add -A`, `write-tree`). It is written only if both are unchanged since the gate started (else "base not advanced"). `tools/affected.sh` needs the HEAD as an ancestor and diffs the stored tree against the current snapshot; a missing or garbled line 2 means `--workspace`.
- Python, if ever needed: only via `uv`.

## Plan 2 (read-only viewer) rules

Plan: `docs/superpowers/plans/2026-11-17-emacsnext-plan2-viewer.md` (Global Constraints and Review Focus are binding).

- Read-only: no edit action, no save; nothing writes a user file. Writers: `crates/en-app/src/app_data.rs` (atomic: temp file, fsync, rename) and `crates/org-index/src/cache.rs`, both into the app data folder.
- App data folder is `dirs::data_local_dir()/orgzero/` (renamed once from `orgsidian/` or `emacsnext/`), overridable with `--data-dir`; `app_data.rs` refuses any path `org_index::protect::check_not_protected` refuses.
- `org-core` is unchanged; `org-core`, `org-index`, `org-view` and `en-ext` have no GPUI.
- `gpui-kit = "=0.9.0"` (default features; `test-support` in dev-dependencies); `use gpui_kit::*;`; the Org view does not use gpui-kit's editor or `Input`.
- Port from ezwrite's native app (gpui-kit 0.6.6) using rcatalog's 0.9 model: keys bound by command id from `en_ext::default_bindings()`, `Theme::update` not `global_mut`, `gpui_base::Root` via `gpui_kit::open_window`.
- Chrome (title bar, menus, sidebar, tabs, footer, settings, agenda, the kit's widgets) is set in the UI family (`ui_font` / `ui_mono_font`); the theme's text and mono families are for the document only (user, 2026-12-06).
- Fonts come from the theme (`DoomTheme.fonts`, a `fonts::FontSet`): every theme sets the document and the chrome in Geist / Geist Mono (`fonts::GEIST`; OFL, `crates/en-app/licenses/Geist-OFL.txt`; user, 2026-12-10); never name a UI family outside `en-app/src/fonts.rs`, read it from the palette (export typeset families: `org-export/src/template.rs` and `org-export/typst/`, plan 11).
- orgize (`org-view/src/inline.rs`, and from plan 11 `org-export/src/inline.rs` under the same one-config, `catch_unwind` and `Nil` rules, BOM stripped): one `ParseConfig` per document, `cfg.clone().parse(chunk)` inside `catch_unwind`; `UseSubSuperscript::Nil`; flatten `TodoSeq`; only paragraph chunks; bare and angle URLs found by hand; add the chunk's start offset.
- Big files: per-keystroke/scroll work is proportional to the viewport; styling and inline parsing only for drawn rows, cached per line; the row rebuild after a fold/narrow/cycle is the one O(lines) step; the index opens off the UI thread.
- Linux GUI runs and tests set `WAYLAND_DISPLAY=` (the gate exports it); headless tests use `#[gpui_kit::test]` and assert on rows, offsets and display text, never font metrics.
- Org cycling (Tab, Shift+Tab, narrowing, `#+STARTUP`) follows the plan's Global Constraints; the caret lifts to the heading that hides it. Setting `tab_fold` (user, 2026-11-19): `toggle` (default) makes Tab flip only the heading's own level (children keep their remembered state); `org` keeps the folded, children, subtree cycle. Shift+Tab, `#+STARTUP`, narrowing and fold memory are the same in both.
- Blocks and drawers match only when closed before the next headline or EOF; an unclosed one is plain text.
- Non-UTF-8 files open read-only from `from_utf8_lossy` with a "Not UTF-8" bar; never save a lossy tab.
- Fold-state precedence: remembered fold state (same blake3 hash), then `#+STARTUP`, then the `default_fold` setting.

## Plan 3 (navigation shell) rules

Plan: `docs/superpowers/plans/2026-11-18-emacsnext-plan3-navigation-shell.md` (Global Constraints and Review Focus are binding).

- Read-only for user files: writers are only `crates/en-app/src/app_data.rs` (settings, fold memory, minibuffer history) and `crates/org-index/src/cache.rs`, atomically, into the app data folder; test writes are marked `// gate: allowed`.
- `org-core` is unchanged; `org-core`, `org-index`, `org-view`, `en-ext` and `en-search` have no GPUI.
- `gpui-kit = "=0.9.0"`; GPUI via `use gpui_kit::*;`, components from `gpui_kit::component::...`; windows via `gpui_kit::open_window`; `component::Theme::update`, not `global_mut`.
- One registry: command ids, M-x names, descriptions, menu places and every key string live in `crates/en-ext/src/lib.rs` only; no other file spells a key string (except gpui-component's own bindings and tests).
- Key contexts (exact): `Workspace`, `OrgEditor`, `SidebarFilter > Input`, `Minibuffer > Input`, `SearchOverlay > Input` (plan 4 adds `FindBar > Input`, `TodoSelect`, `SettingsPage`; plan 7 adds `Agenda`, `CapturePanel`; #425 adds `QuickCapture > Input`; the full list is the constants at the top of `crates/en-ext/src/lib.rs`); each row is bound once per preset as `"<tag> > <context>"` (tags `preset_emacs`, `preset_windows`, `preset_macos`); never `cx.clear_key_bindings`.
- Commands from anywhere (menu, M-x, key) run through `Workspace::run_command`, never a handler called directly.
- Doom theme colours are copied from doom-themes (MIT, commit `a59202912ad5`); its licence ships in `crates/en-app/licenses/doom-themes-MIT.txt`; no elisp is copied. The Shine Light/Dark themes were removed (user, 2026-12-06); a saved `shine-*` id falls back to the default theme.
- Port from ezwrite as in plan 2 (gpui-kit 0.6.6 to 0.9.0); ezwrite itself is not changed.
- Headless tests use `#[gpui_kit::test]` and assert on state, rows and text, never font metrics; Linux runs set `WAYLAND_DISPLAY=`.
- The sidebar's library (cards) view is hidden for now (user, 2026-12-06): `settings::LIBRARY_VIEW_SHOWN` is `false`, so there is no header button, `toggle-sidebar-view` is out of M-x and a saved `cards` loads as the tree. The code and its tests stay.
- Ways in that are in sight (user, 2026-12-06): the top bar's title is a search field (`title-search`, runs `search::text`); the search window shows its four sources as tabs; the capture panel's header has Refile, Cancel and File it buttons that run the commands the keys run; the sidebar's narrow button is the editor's heading dot, with the tip "Narrow" in both places.
- Scrollbars (user, 2026-12-06): every scrolling area carries the kit's vertical scrollbar (`vertical_scrollbar`), drawn whenever there is more than fits (`ScrollbarMode::Always`, colours set in `theme::install`). Row lists (the editor, the sidebar) use `en_editor::scroll::RowScroll`: the thumb is the share of rows above the top row, O(log rows), and it never measures rows that are off screen.
- New keys in plan 3: `M-x`, `M-r`, `C-\`, `C-c s`, `C-x b`, `C-x C-f`, `M-g l`, `M-g o` (the registry stays in `crates/en-ext/src/lib.rs`).
- Part B: `en-search` depends on `nucleo-matcher =0.3.1`, `serde`, `serde_json` only and never writes; work over more than `SYNC_MAX` candidates and every text query runs on `background_spawn`, stale answers dropped by generation; history is `minibuffer-history.json` via `AppData::write`.

## Plan 4 (editing) rules

Plan: `docs/superpowers/plans/2026-11-19-emacsnext-plan4-editing.md` (Global Constraints and Review Focus are binding). User files are now written, plans 1-3 rules otherwise stand.

- Plan 4 keys: `M-s`/`C-x C-s` save, `C-w` `M-w` `C-y` `M-y` `C-k` `C-o`, `C-/` undo, `C-s` find, `C-c C-t` TODO; Windows `Ctrl+Shift+N`/`W` narrow/widen; the gate exports `EMACSNEXT_WRITE_GUARD`.

- One door: a user file is written only by `org_store::save`; bytes reach disk only in `crates/org-store/src/atomic.rs` (`write_atomic`): temp `.<name>.<pid>-<n>.emacsnext-tmp` in the same directory, fsync, rename; canonical target (symlink survives), Unix mode kept, no directory created, temp removed on failure. The gate's fs-write grep allows exactly `org-index/src/cache.rs`, `en-app/src/app_data.rs`, `org-store/src/atomic.rs` and also catches `symlink(`, `persist(`, `set_permissions`.
- The hash check is never skipped: `save` re-reads and compares the blake3 hash with the buffer's `Expect` in the same synchronous call as the write; keep mine adopts the version the conflict bar was raised for (recorded in the pause, never a fresh read); save anyway skips only the lock test.
- Never save a lossy (non-UTF-8) tab; `save` refuses `lossy: true` with `SaveError::Lossy`.
- Emacs locks block saving: `.#<name>` next to the file (`symlink_metadata`, dangling counts) gives `SaveError::Locked`; only an explicit "Save anyway" writes; the app never writes, removes or takes a lock.
- Autosave: 2,000 ms after the last edit, on tab close, window blur and quit, always through `org_store::save`; paused for a conflict, a lock, a pending deletion and while an IME composition is marked; setting `autosave` (default `true`).
- Tests never write outside a tempdir: every writing line and every `create_dir_all` line ends `// gate: allowed`. `.cargo/config.toml` sets `EMACSNEXT_WRITE_GUARD = "1"` and the gate exports it; while set, `save` refuses (`SaveError::Protected`) any path `check_not_protected(path, &[])` refuses. Read it with `std::env::var` at run time, never `env!`/`option_env!` (the Windows exe is built with the same config).
- The source text is the truth: every change is a list of `Splice`s applied by `Document::edit`; inserted newlines are the file's newline and pasted text is converted to it; the point never sits between `\r` and `\n` or before the BOM, and no edit moves the BOM.
- Per-keystroke work is bounded: a splice is a memmove, offsets shift in one pass, only the edited section is re-scanned, re-classified and re-rowed, only drawn rows are restyled; typing budgets (median under 16 ms on `journal(3_500_000, 7)`) run in `gate.sh --full`.
- Undo: each command is one step, consecutive typing groups up to 20 characters; undo does not restore fold or narrow state but shows the edited place; a reload clears undo and keeps fold state by outline path.
- Keys: every new command is in `en-ext`'s tables for all three presets; the Edit and File menus take labels from `key_label`; `no_conflicts`, `no_shadowing`, `no_prefix_clash` pass in every preset.
- Headless tests use `#[gpui_kit::test]` and assert on text, offsets, rows, file bytes and echo text, never font metrics; every conflict, lock and atomic-write test uses a tempdir.
- TODO goldens come from Emacs 30.2 (`tools/org-golden.el`); Org's state-change logging is followed exactly; note prompts are one minibuffer line (`C-g` applies the change without the entry); fast selection opens only when the file defines fast keys.

## Plan 5 (outline) rules

Plan: `docs/superpowers/plans/2026-11-19-emacsnext-plan5-outline.md` (Global Constraints and Review Focus are binding). Plans 1-4 rules stand.

- One door: user-file bytes reach disk only through `org_store::save` / `save_pair` (in `org-store/src/atomic.rs`); renames of user files only in `org_store::move_file` (`org-store/src/rename.rs`; plan 11: `atomic.rs` also publishes `write_new`'s own temp file through `rename_noreplace`, as `write_atomic` publishes its temp through `fs::rename`, which is not a user-file rename); the gate's fs-write grep allows exactly `org-index/src/cache.rs`, `en-app/src/app_data.rs`, `org-store/src/atomic.rs`, `org-store/src/rename.rs`.
- The hash check is never skipped: a closed file is loaded once and saved with `Expect::File(that load's disk)`; an open file changes only its buffer and reaches disk through `save_file`, never `org_store::save` from outside it.
- A move or refile that would write a file with an Emacs lock, a conflict or lock pause, a pending deletion or a save in flight is refused before the first write; "Save anyway" never applies to moves.
- Never lost: in a cross-file move the subtree is on disk in the target before its removal can reach disk in the source; a failure after the target write leaves it in both files and the echo says so; a buffer change is computed from the live text in the turn it is applied, after re-checking the basis.
- Every heading reference carries a `Basis`; a move whose basis no longer matches is refused; offsets are never re-found by outline path for a write.
- File moves: inside the root only, into an existing folder; no overwrite (OS no-replace rename, never check-then-rename); no crossing volumes, no copy fallback; the guard applies to both paths; index, corpus, tab, fold memory, history and sidebar follow the new path; the old path's watcher event never raises the deleted bar; a save during the rename is queued.
- Undo: each outline op in a buffer is one step; undo restores bytes, not fold or narrow state, and shows the edited place; undoing a cross-file arrival puts the subtree on the kill ring and says so.
- Org's rules: sibling = same parent AND same level; no depth cap; line endings and BOM kept (a subtree moved into a CRLF file takes CRLF); the point never sits before the BOM.
- Fold state: a move keeps each moved heading's fold state; a subtree arriving from another file arrives folded; a narrowed view refuses ops reaching outside it.
- Links never execute anything: `http(s)` goes to the browser as one argv element, no shell; non-Org files open only from the extension allow-list, otherwise they are revealed; `elisp:`, `shell:` and unknown types never run; tests use the injectable opener and spawn nothing.
- Keys: every new command is in `en-ext`'s tables for all three presets; `no_conflicts`, `no_shadowing`, `no_prefix_clash` pass in every preset; no Windows row begins with `ctrl-x` or `ctrl-c`; `alt-enter` stays zen (#112).
- Tests never write outside a tempdir: every writing, `create_dir_all` and `set_permissions` line ends `// gate: allowed`; `EMACSNEXT_WRITE_GUARD=1` is read at run time; never touch `~/org` or the Windows Documents\org folder.
- Plan 5 keys: `M-←/→`, `M-S-←/→`, `M-↑/↓`/`M-k`/`M-j`, `C-RET`, `C-c C-w`, `C-c C-o`, back `M-[` / forward `M-]` (the registry stays in `crates/en-ext/src/lib.rs`).
- Per-keystroke work is unchanged: an outline command may do the one O(lines) row rebuild a fold change does; building refile candidates over `SYNC_MAX` (2,000) items and every disk read run on `background_spawn`.
- Headless tests use `#[gpui_kit::test]` and assert on text, offsets, rows, file bytes and echo text, never font metrics; sidebar drag tests call `sidebar_hover`/`sidebar_drop` directly, never pixel drags.
- Every task: test first (see it fail), implement, `tools/gate.sh`, commit; the last task runs `tools/gate.sh --full`.

## Launch on Windows

- `tools/run-windows.sh --build`, then `tools/run-windows.sh app [--root '\\wsl.localhost\<distro>\home\<user>\org'] [--timing FILE]`.
- The default root `C:\Users\<user>\org` does not exist: pass `--root` or set `root` in `settings.json`.
- `gen-fixtures` needs a Windows path, e.g. `C:\Users\<user>\emacsnext-scratch\fx1`.
- Timings: `docs/perf.md`, "Viewer on Windows".

## Current work

Main session: read `PROGRESS.md` first. Subagents: skip it; your brief has what you need.

## Plan 6 (org editing) rules

Plan: `docs/superpowers/plans/2026-11-21-emacsnext-plan6-org-editing.md` (Global Constraints and Review Focus are binding). Plans 1-5 rules stand.

- All edits are splices: every op returns `Splice`s plus a caret over the source text; untouched bytes stay; nothing re-emits text from a tree.
- One door for user files: no new writer; edits change the buffer, bytes reach disk only through `save_file`; tests write only into tempdirs (`// gate: allowed`), never `~/org` or the Windows Documents\org folder.
- Org's rules, checked by Emacs 30.2 goldens (`tools/org-golden-{list,date,table}.el`); a product-call difference goes to the user, stays in `KNOWN_DIFFS` with a comment.
- Never lose text: ops are idempotent where Org's are, refuse with a message rather than guess; splices never touch bytes outside the line range an op names (property test per module).
- One undo step per command, cookies updated up the tree included; undo shows the edited place and restores no fold state.
- Narrowing and folds: splices reaching outside a narrowed range are dropped, never refused; an edit inside a fold reveals it.
- Line endings, BOM and depth: added newlines follow the file's first line ending, the BOM stays and the caret never sits before it, no depth cap.
- Per-keystroke work unchanged: ops scan the caret's own block and the ancestors' cookies, never the whole file (a heading cookie scans its own entry); plain typing never calls these modules.
- `org_core::context_at` is the one place that decides a line's kind (`Heading`, `ListItem`, `TableRow`, `Text`); a timestamp under the caret is `timestamp_at`, a separate query; closed blocks, drawers and comment lines are `Text`, unclosed blocks are plain text.
- Motion events are plan 8's `MotionEvent` (`crates/en-editor/src/motion.rs`), emitted only as the plan's "Motion hooks" says; no event path reads the clock.
- Keys only in `en-ext`'s tables, every new command in all three presets; no key string spelled elsewhere.
- Headless tests use `#[gpui_kit::test]` and assert on text, offsets, rows, motion events and echo text, never font metrics; Linux runs set `WAYLAND_DISPLAY=`.
- Every task: test first (see it fail), implement, `tools/gate.sh`, commit; the last task runs `tools/gate.sh --full`.

## Plan 7 (agenda and capture) rules

Plan: `docs/superpowers/plans/2026-11-21-emacsnext-plan7-agenda-capture.md` (Global Constraints and Review Focus are binding). Plans 1-6 rules stand.

- No new writer. App data (`settings.json`, `capture-draft.json`, fold memory) is written only through `AppData::write`; `AppData::remove` (`app_data.rs`) is the only new delete. The gate's fs-write grep is unchanged.
- Capture is a pure insert: `:empty-lines` pads and never deletes. It never saves a dirty buffer: into an open tab it changes the buffer only; a closed file goes through `org_store::save` after the preflight (no Emacs lock, no pause, not lossy, not saving, disk equal to what the write was computed from).
- Keys: `C-c a` agenda, `C-c c` capture (Windows `Ctrl+Shift+A`/`C`); in the capture panel `C-c C-c` files, `C-c C-k` aborts, `C-c C-w` refiles (abort rows are `capture::abort` in `CapturePanel`; the rest go through role arms and `app::save`). Registry stays in `crates/en-ext/src/lib.rs`.
- Key contexts, exact: plan 3's `Workspace`, `OrgEditor`, `SidebarFilter > Input`, `Minibuffer > Input`, `SearchOverlay > Input`; plan 4's `FindBar > Input`, `TodoSelect`, `SettingsPage`; plan 7's `Agenda` (the agenda tab's single-key rows) and `CapturePanel` (the panel root); #425's `QuickCapture > Input` (the quick window: Esc, Tab, template switch).
- Plan 7 emits plan 8's `MotionEvent` (`crates/en-editor/src/motion.rs`) and defines no event type; the stable ids are the ones the plan names. `CaptureFiled` means "filing confirmed", not "saved".
- `capture-draft.json` lives in app data and is flushed before the first write (at `Filing`); it is deleted only once the filing is confirmed.
- Golden drivers (`tools/org-golden-agenda.el`, `-capture.el`, `-repeat.el`) pin the clock through `tools/org-golden-clock.el`.

## Plan 8 (motion) rules

Plan: `docs/superpowers/plans/2026-11-21-emacsnext-plan8-motion.md` (Global Constraints and Review Focus are binding). Plans 1-7 rules stand.

- One token table: every motion duration, curve, spring and stagger constant is in `crates/en-app/src/motion/tokens.rs`; the gate's `motion-tokens-grep` stage fails on a stray one under `en-app/src` (a non-motion timer is marked `// gate: allowed`).
- Paint only: text, caret, bytes, undo and focus are final in the key's own turn; no logic reads a tween's value; a running effect is retargeted or snapped, never queued; no copy of text is kept for an effect.
- Idle means idle: a frame is requested only while `Motion` counts a running effect; no `.repeat()` except the existing spinner.
- `motion` setting: `system` (follows the OS switch) | `full` | `reduced` | `off`. `reduced`: 80 ms linear fades only, no movement, spring, flight or burst. `off`: end state at once, no effect, no frame. The sidebar's fold tween follows the same rule. `tests/it/motion_surfaces.rs` walks every surface; add a new surface or `MotionEvent` variant there.
- Unfolding shows text at once (user, 2026-12-06): Tab, Shift+Tab, narrow, widen and a drawer opening draw their rows with no fade or cascade; only the heading's chevron turns (`FoldFxHook` carries the chevron alone).
- Agenda gauges (the progress ring, the day, week and month bars, the counts) ease to their value through `fx::gauge` (`tokens::FILL`, staggered by `FILL_STEP`): from 0 when first drawn, on from where they are when the value changes; `reduced` and `off` show the value at once. The model is final before any of it moves.
- Filing a capture is quick (user, 2026-12-06): the panel is tossed to its sidebar row (`fx::toss_ghost`, `tokens::TOSS`), and the row answers with a wash, a ring and a few sparks (`fx::land`, `tokens::LAND`) while its badge pops. `reduced`: fades only; `off`: nothing.
- Week cards and overdue cells settle in when they first appear (`agenda_week::settle`, full motion only); the toolbar's Agenda badge pops only when its count changes, never for the first count.
- `M-x motion-reduce-toggle` is in `en-ext` with no key in any preset.
- Viewport only: per-row effects are made in a row's render; at most `MAX_EFFECTS` (40) run, the excess snaps.
- `MotionEvent` is defined once in `crates/en-editor/src/motion.rs` (`en-app` re-exports it), emitted after the change is applied; an unknown or stale id is ignored.
- Writer list unchanged: the setting is saved by `AppData::write`.

## Plan 10 (panes) rules

Plan: `docs/superpowers/plans/2026-11-22-emacsnext-plan10-panes.md` (Global Constraints and Review Focus are binding). Plans 1-8 rules stand.

- A file open in several panes is one `Buffer` (`crates/en-editor/src/buffer.rs`: text, lines, undo, saved point, read-only, path); each tab is a view (`OrgEditor`) of it. A second view never re-reads the file.
- `OrgEditor::apply` is the one door for an edit: every other view follows each `Change` inside that call, before anything else reads the buffer. Reload and re-parse (`reload_document`, `set_defaults`) also reach every view in the same call.
- One `FileState` per path (one `Expect`, pause, lock, `saving` flag), shared by every view; one `save_file` writes the buffer once, and the writer list is unchanged. Autosave waits while any view is composing.
- Undo is per buffer; typing groups only with the same view's previous edit; undo shows the edited place in the view that undid.
- Folds, narrowing, caret, mark, scroll and kill ring are per view; a follower's caret maps as an Emacs window-point and is clamped like any caret.
- Preflights compare buffers (`Entity<Buffer>` and its version), never editors. A capture, refile, agenda edit or heading move (pane drop included) is refused when it reaches outside any view's narrowing (`Workspace::outside_narrowing`; it reads every view, so never call it inside a view's update).
- Closing: `C-x 0` / `C-x 1` move tabs and never close a file (a tab the receiving pane already shows is closed; the outline pane just closes); closing a view that is not the file's last asks and saves nothing.
- Opening a file opens it in the focused pane (a new view if it is open elsewhere).
- Keys, all in the `Workspace` context: Emacs `C-x 2/3/0/1/o`, `C-x 4 f` (also `C-x 4 C-f`), `C-x 4 b`, `C-x ^ } { +`; Windows the same after a `Ctrl+K` prefix, macOS after `Cmd+K`, plus `Ctrl+\` / `Cmd+\` for split right (in the Emacs preset `C-\` stays text search). `^ } { +` also have `shift-` rows. `outline-pane` and `agenda-pane` have no key (View menu and M-x).
- Pane motion is paint only (plan 8): layout, focus and text are final at the key.

## Plan 11 (export) rules

Plan: `docs/superpowers/plans/2026-11-22-emacsnext-plan11-export.md` (Global Constraints and Review Focus are binding). Plans 1-10 rules stand.

- One door for export output: bytes reach disk only through `org_store::write_export` (`org-store/src/export.rs`; `atomic::write_new` for a new file, `write_atomic` only for a replace the user confirmed, hash re-checked); no file joins the fs-write allow list, and the gate's `export-door` stage keeps `write_export(` to `export.rs`, `org-store/tests/it/export.rs` and `en-app/src/export_run.rs`, `write_new(` to `atomic.rs`, `export.rs` and `org-store/src/lib.rs` (`save` with `Expect::Absent`).
- The door refuses, writing nothing: `.org`/`.org_archive` targets (spelled or canonical), the source file, non-regular files and dangling symlinks, special names and `:`, a missing folder (none is created), guarded paths; an existing target is never replaced unconfirmed.
- orgize is also used in `org-export/src/inline.rs` under plan 2's rules (one `ParseConfig` per document, `catch_unwind`, `UseSubSuperscript::Nil`, BOM stripped).
- Export typeset font families are named only in `org-export/src/template.rs` and the built-in `.typ` files under `org-export/typst/`; UI families stay in `en-app/src/fonts.rs`.
- Templates are built in or the user's (`<app data>/templates/<id>/`), written against Typst API v1 (`API_VERSION`; `api = 1` in `template.toml`). The Typst world serves only what it is handed: the generated `main.typ`, `en.typ`, the template's `template.typ` and files, and the images in `Assets`; every other file and every package is denied, and there is no date.
- Linked images are read for export only by `en-app/src/export_assets.rs` (extension and size caps); user templates are read only by `en-app/src/user_templates.rs` (never following a link out of a template's folder). Both read only, off the UI thread.
- `save` with `Expect::Absent` never replaces: it publishes through `atomic::write_new` (no-replace rename), and a file that appeared is a conflict.
- Derive exception (Rules, public types): `Template`, `Tokens`, `PageSize` and `Mark` hold `f32` and cannot be `Eq`; `pdf::Document` is not `Clone`.
- Keys: `C-c C-e` opens the reader (Windows `Ctrl+Shift+E`, macOS `Cmd+Shift+E`; `Workspace` context). In the reader (context `ExportPreview`, all presets): `t` template gallery, `f` next format, `c` contents, `o` jump to source, `+`/`=` and `-` zoom, `w` fit width, `p` fit page, `Space`/`PageDown` and `Shift+Space`/`PageUp` page, `Home`/`End` first and last page, `RET` export, `q` close (Windows and macOS: `Escape`); Emacs `C-g` cancels the replace question. The registry stays in `crates/en-ext/src/lib.rs`.
