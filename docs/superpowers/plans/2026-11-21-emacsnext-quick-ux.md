# emacsnext quick UX: recenter (C-l) and a sidebar toggle icon

User, 2026-11-21 14:53: "add ctrl+l to center cursor on screen like in emacs" and "a shortcut and icon to hide sidebar".
Label `quick-ux`. Branch `loop/quick-ux` off `main`. Not high-risk (no writes to user files): lands on its gate and the
coordinator's diff read. Small feature: no architect (user's rule for ≤2 areas, not shared core code).

## Global Constraints

- CLAUDE.md binds, especially plan 3's rules: every command id, M-x name, description, menu place and key string lives
  only in `crates/en-ext/src/lib.rs`; key contexts exactly as listed there; each row bound once per preset; commands
  from anywhere run through `Workspace::run_command`; never `cx.clear_key_bindings`.
- Headless tests use `#[gpui_kit::test]` and assert on state (scroll position as the first visible row, sidebar
  shown/hidden), never font metrics. Linux runs set `WAYLAND_DISPLAY=`.
- Big files: recenter is O(1) in the file size (viewport math only).
- Never write into `~/org`; the Windows check uses the scratch root `~/emacsnext-scratch/check`.

## Task 1: `recenter` (C-l), Emacs's `recenter-top-bottom`

- Command `editor::recenter`, M-x `recenter`, description "Scroll so the caret's line is centred, then at the top, then
  at the bottom", menu View ▸ "Recenter" (after the sidebar item). Context `OrgEditor`.
- Keys: Emacs `ctrl-l`; Windows `ctrl-l`; macOS `ctrl-l` (Cocoa's own "centre selection" key). Check no existing row
  uses `ctrl-l` in any preset (none on main at the time of writing) and that `no_shadowing` still passes.
- Behaviour (Emacs's default `recenter-positions` = middle, top, bottom): the first press puts the caret's display row
  in the middle of the viewport; a second consecutive press puts it at the top; a third at the bottom; a fourth back to
  the middle. Any other command or keystroke in between resets the cycle to "middle". The caret and the text never
  move, only the scroll. Near the start of the file the scroll clamps at 0 (no blank space above the first row); near
  the end, Emacs allows the last line to rise to the middle, so allow scrolling past the end only as far as the editor
  already allows (do not add overscroll if there is none; say what you found).
- Works on the visible display rows (folded text skipped, wrapped lines counted as the editor counts them).
- Tests first: a 500-line doc in a viewport of N rows, caret at row 200: after one recenter the first visible row is
  200 - N/2 (as the editor rounds); after two, 200; after three, 200 - (N-1); after four, middle again; an
  intervening caret move resets; caret at row 2 clamps to first visible 0; folded rows above the caret don't count.
- Files: `crates/en-ext/src/lib.rs` (command + rows), the editor's scroll code in `crates/en-editor/src/` (find the
  existing scroll-to-row / ensure-visible API and reuse it), the app's command dispatch, tests in
  `crates/en-editor/tests/` (and an en-ext registry test if rows have one).

## Task 2: sidebar toggle icon

- The shortcut exists: `app::toggle_sidebar` (Emacs `C-c b`, Windows `Ctrl+B`, macOS `Cmd+B`, View ▸ Sidebar). Add an
  icon button that runs the same command through `Workspace::run_command` (never a handler called directly).
- Place: the left end of the title/tab bar, always visible whether the sidebar is shown or hidden (so it can bring it
  back). Use a gpui-kit / gpui-component icon if one fits (a panel-left icon); otherwise a small SVG in the app's
  assets. Its state shows: filled/active when the sidebar is open, outline when closed. Tooltip: "Hide sidebar" or
  "Show sidebar" followed by the current preset's key for `app::toggle_sidebar`, read from the registry (no key
  string spelled outside `crates/en-ext/src/lib.rs`).
- Theme colours from the active theme (works under Shine Light/Dark and the doom themes); focus ring visible on
  keyboard focus; hit target at least 24 px.
- Tests first: the button exists; clicking it toggles the sidebar state both ways; the tooltip text names the right
  key per preset; the command still works from the key and from M-x.
- Files: the title/tab bar view in `crates/en-app/src/` (where the dock/tabs are drawn), tests in `crates/en-app/tests/`.

## Task 3: gate, Windows build and the user's check

- `tools/gate.sh --full` (last task of the plan). Windows: `tools/run-windows.sh --build`, then launch on the scratch
  root. Then `tools/board.sh wait` on this issue for the user's check: C-l cycles middle/top/bottom; the icon hides and
  shows the sidebar and its tooltip names the key.
